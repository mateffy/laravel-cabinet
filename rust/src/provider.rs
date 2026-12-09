use std::sync::Arc;

use laravel::config::filesystems::Filesystems;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::db::Migrations;
use laravel::foundation::ServiceProvider;

use crate::authorize::Authorizer;
use crate::folders::{FolderSet, Folders, HasFolder};
use crate::record::Placeable;
use crate::registry::{Mount, RecordInfo, RecordType, Registry};
use crate::sources::Source;
use crate::transform::Transformer;
use crate::{CabinetConfig, FolderPath, Variants};

// `cabinet_files`, `cabinet_entries`, and `cabinet_folders`.
laravel::db::migrations!(fn package_migrations = "database/migrations");

/// Cabinet's migrations, for apps that run them elsewhere, such as in each tenant's database
/// with laravel-tenants. Then register the provider with
/// [`without_migrations`](CabinetServiceProvider::without_migrations).
pub fn migrations() -> Migrations {
    package_migrations()
}

/// Registers cabinet: its tables, its commands, its HTTP API, and what the app declares.
///
/// ```ignore
/// .with_providers(|providers| {
///     providers.add(
///         CabinetServiceProvider::new()
///             .variants::<Variant>()
///             .model::<Contact>()
///             .source(YouTube)
///             .transformer(Native::new())
///             .authorize(cabinet::authorize_with(|user: Option<User>, action, target| async move {
///                 Ok(user.is_some())
///             })),
///     );
/// })
/// ```
#[derive(Debug)]
pub struct CabinetServiceProvider {
    registry: Registry,
    migrations: bool,
    invalid_bases: Vec<String>,
}

impl CabinetServiceProvider {
    /// Cabinet with the `disk` source, and nothing declared yet.
    pub fn new() -> Self {
        Self {
            registry: Registry::with_defaults(),
            migrations: true,
            invalid_bases: Vec::new(),
        }
    }

    /// The app's image variants: one enum, defined once.
    #[must_use]
    pub fn variants<V: Variants>(mut self) -> Self {
        self.registry.variants = crate::variant::definitions::<V>();
        self
    }

    /// A model type with folders of its own, at `M::BASE/{key}`, and its fixed folders.
    #[must_use]
    pub fn model<M: HasFolder>(mut self) -> Self {
        self.check_base(M::BASE);
        self.registry.add_model::<M>();
        self
    }

    /// Fixed folders at `base`, for a part of the app rather than a model, such as `shared`.
    /// `""` puts them at the root.
    #[must_use]
    pub fn fixed<F: Folders>(mut self, base: &str) -> Self {
        self.check_base(base);
        self.registry.mounts.push(Mount {
            base: crate::folders::base_path(base),
            folders: FolderSet::of::<F>(),
            model: None,
        });
        self
    }

    /// A source of entries, such as `YouTube`. A source with the same name replaces the earlier
    /// one, so `.source(Link::new().scheme(...))` configures links.
    #[must_use]
    pub fn source<S: Source>(mut self, source: S) -> Self {
        self.registry.sources.retain(|existing| existing.name() != S::NAME);
        self.registry.sources.push(Arc::new(source));
        self
    }

    /// The transformer that makes image variants.
    #[must_use]
    pub fn transformer<T: Transformer>(mut self, transformer: T) -> Self {
        self.registry.transformer = Some(Arc::new(transformer));
        self
    }

    /// Who may use the HTTP API. Required when the API is on.
    #[must_use]
    pub fn authorize<A: Authorizer>(mut self, authorizer: A) -> Self {
        self.registry.authorizer = Some(Arc::new(authorizer));
        self
    }

    /// A model type that can be placed in folders.
    #[must_use]
    pub fn record<P: Placeable>(mut self) -> Self {
        self.registry.records.retain(|record| record.name != P::TYPE);
        self.registry.records.push(RecordType {
            name: P::TYPE,
            find: Arc::new(|key: String| {
                Box::pin(async move {
                    Ok(P::find_record(&key).await?.map(|model| RecordInfo {
                        title: model.record_title(),
                        url: model.record_url(),
                    }))
                })
            }),
        });
        self
    }

    /// Leaves cabinet's tables out of the app's migrations, for apps that run
    /// [`migrations`] elsewhere, such as in each tenant's database.
    #[must_use]
    pub fn without_migrations(mut self) -> Self {
        self.migrations = false;
        self
    }

    fn check_base(&mut self, base: &str) {
        if FolderPath::parse(base).is_err() {
            self.invalid_bases.push(base.to_owned());
        }
    }
}

impl Default for CabinetServiceProvider {
    fn default() -> Self {
        Self::new()
    }
}

impl ServiceProvider for CabinetServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        let registry = self.registry.clone();
        app.singleton(move |_| {
            let registry = registry.clone();
            async move { Ok(registry) }
        });
        if self.migrations {
            app.migrations().add(package_migrations());
        }
        let config = app.config().section::<CabinetConfig>().clone();
        if config.routes {
            crate::http::register(app, &config);
        }
        app.discover(env!("CARGO_CRATE_NAME"));
    }

    fn boot(&self, app: &Container) -> impl Future<Output = laravel::Result<()>> + Send {
        let mut problems = self.registry.problems();
        for base in &self.invalid_bases {
            problems.push(format!("`{base}` isn't a valid folder path"));
        }
        let config = app.config().section::<CabinetConfig>();
        #[cfg(not(feature = "tenants"))]
        if !app.config().section::<Filesystems>().disks.contains_key(&config.disk) {
            problems.push(format!("the disk `{}` (CABINET_DISK) is not configured", config.disk));
        }
        #[cfg(feature = "tenants")]
        let _ = app.config().section::<Filesystems>();
        if config.routes && self.registry.authorizer.is_none() {
            problems.push(
                "the HTTP API is on, but no authorizer is registered: add `.authorize(...)` to the provider, or set CABINET_ROUTES=false"
                    .to_owned(),
            );
        }
        if config.routes && (!config.prefix.starts_with('/') || config.prefix.len() < 2 || config.prefix.ends_with('/'))
        {
            problems.push(format!(
                "CABINET_PREFIX `{}` must start with `/`, have a name, and not end with `/`",
                config.prefix
            ));
        }
        std::future::ready(if problems.is_empty() {
            Ok(())
        } else {
            Err(laravel::Error::msg(format!(
                "cabinet is misconfigured:\n- {}",
                problems.join("\n- ")
            )))
        })
    }
}

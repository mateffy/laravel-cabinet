use std::future::Future;
use std::sync::Arc;

use laravel::config::filesystems::Filesystems;
use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::db::Migrations;
use laravel::foundation::ServiceProvider;
use serde_json::{Map, Value};

use crate::actions::ServerAction;
use crate::authorize::Authorizer;
use crate::connectors::{Connector, SharedConnector};
use crate::events::{Adding, Deleting, Referencing, Updating};
use crate::file::LayoutEntry;
use crate::folders::{FolderSet, Folders, HasFolder};
use crate::record::Placeable;
use crate::references::{HasReferences, References};
use crate::registry::{Hook, Mount, RecordFn, RecordInfo, RecordType, Registry, RoleDef};
use crate::sources::{SharedSource, Source};
use crate::transform::{Cloudflare, Imgproxy, Transformer};
use crate::{CabinetConfig, Entry, FolderPath, Kind, Result, Variants};

// `cabinet_meta`, `cabinet_folders`, `cabinet_entries`, `cabinet_references`, and
// `cabinet_connections`.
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
///             .references::<Listing>()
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
    /// Cabinet with the sources `disk`, `record`, `link`, `youtube`, and `vimeo`, and the built-in
    /// actions, and nothing declared yet.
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

    /// A source of entries of your own. A source with the name of a registered one replaces it in
    /// its place, so `.source(Link::new().scheme(...))` configures links.
    #[must_use]
    pub fn source<S: Source>(mut self, source: S) -> Self {
        let source: SharedSource = Arc::new(source);
        match self
            .registry
            .sources
            .iter_mut()
            .find(|existing| existing.name() == S::NAME)
        {
            Some(existing) => *existing = source,
            None => self.registry.sources.push(source),
        }
        self
    }

    /// A connector of external systems. A connector with the name of a registered one replaces it
    /// in its place, so `.connector(Graph::new())` configures Microsoft Graph.
    #[must_use]
    pub fn connector<C: Connector>(mut self, connector: C) -> Self {
        let connector: SharedConnector = Arc::new(connector);
        match self
            .registry
            .connectors
            .iter_mut()
            .find(|existing| existing.name() == C::NAME)
        {
            Some(existing) => *existing = connector,
            None => self.registry.connectors.push(connector),
        }
        self
    }

    /// The transformer that makes image variants. Without one, cabinet uses imgproxy when
    /// `CABINET_IMGPROXY_URL` is set, Cloudflare when `CABINET_CLOUDFLARE_ZONE` is set, and else
    /// the native transformer with the `native` feature.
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
        self.add_record::<P>();
        self
    }

    /// A model type with references, and its roles. The type can be placed in folders too.
    #[must_use]
    pub fn references<M: HasReferences>(mut self) -> Self {
        self.add_record::<M>();
        self.registry.roles.retain(|role| role.model_type != M::TYPE);
        for role in M::References::all() {
            self.registry.roles.push(RoleDef {
                model_type: M::TYPE,
                name: role.name(),
                role: role.role(),
            });
        }
        self
    }

    fn add_record<P: Placeable>(&mut self) {
        self.registry.records.retain(|record| record.name != P::TYPE);
        let find: RecordFn = Arc::new(|key: String| {
            Box::pin(async move {
                Ok(P::find_record(&key).await?.map(|model| RecordInfo {
                    title: model.record_title(),
                    url: model.record_url(),
                }))
            })
        });
        self.registry.records.push(RecordType { name: P::TYPE, find });
    }

    /// A server action in the browser's context menu. An action with the name of a built-in
    /// action replaces it.
    #[must_use]
    pub fn action(mut self, action: ServerAction) -> Self {
        self.registry
            .actions
            .retain(|existing| existing.name() != action.name());
        self.registry.actions.push(action);
        self
    }

    /// Removes the action named `name`, such as the built-in `delete`.
    #[must_use]
    pub fn without_action(mut self, name: &str) -> Self {
        self.registry.actions.retain(|existing| existing.name() != name);
        self
    }

    /// Runs `hook` before an upload, a link, or a record is saved. It can change the name, the
    /// folder, and the app's own metadata, or refuse with [`reject`](crate::reject).
    #[must_use]
    pub fn before_adding<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(Adding) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Adding>> + Send + 'static,
    {
        self.registry.hooks.adding.push(hook_of(hook));
        self
    }

    /// Runs `hook` before an entry is renamed, moved, or reordered. It can change the name and
    /// the folder, or refuse.
    #[must_use]
    pub fn before_updating<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(Updating) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Updating>> + Send + 'static,
    {
        self.registry.hooks.updating.push(hook_of(hook));
        self
    }

    /// Runs `hook` before an entry is deleted. It can refuse.
    #[must_use]
    pub fn before_deleting<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(Deleting) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.registry.hooks.deleting.push(hook_of(hook));
        self
    }

    /// Runs `hook` before a model gets a reference to an entry. It can refuse.
    #[must_use]
    pub fn before_referencing<F, Fut>(mut self, hook: F) -> Self
    where
        F: Fn(Referencing) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<()>> + Send + 'static,
    {
        self.registry.hooks.referencing.push(hook_of(hook));
        self
    }

    /// Another storage layout for new files: `layout` gets the entry and a file name, such as
    /// `original.pdf` or `thumb.webp`, and gives the path on the disk. With tenants, the path is
    /// inside the tenant's directory. Existing files keep their paths.
    ///
    /// ```ignore
    /// .layout(|entry, name| format!("media/{}/{}/{name}", entry.kind, entry.id))
    /// ```
    #[must_use]
    pub fn layout(mut self, layout: impl Fn(&LayoutEntry<'_>, &str) -> String + Send + Sync + 'static) -> Self {
        self.registry.layout = Some(Arc::new(layout));
        self
    }

    /// Another kind detection: `kind_of` gets the MIME type and the file name. Call
    /// [`Kind::detect`] for the default.
    #[must_use]
    pub fn kind_of(mut self, kind_of: impl Fn(&str, &str) -> Kind + Send + Sync + 'static) -> Self {
        self.registry.kind_of = Some(Arc::new(kind_of));
        self
    }

    /// Extra fields for the JSON of each entry, as `extra`, such as an approval state.
    #[must_use]
    pub fn extra(mut self, extra: impl Fn(&Entry) -> Map<String, Value> + Send + Sync + 'static) -> Self {
        self.registry.extra = Some(Arc::new(extra));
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

    /// The problems that the configuration shows without the database.
    fn problems(&self, config: &CabinetConfig, disks: &Filesystems) -> Vec<String> {
        let mut problems = self.registry.problems();
        for base in &self.invalid_bases {
            problems.push(format!("`{base}` isn't a valid folder path"));
        }
        if !cfg!(feature = "tenants") && !disks.disks.contains_key(&config.disk) {
            problems.push(format!("the disk `{}` (CABINET_DISK) is not configured", config.disk));
        }
        for disk in self.registry.folder_disks() {
            if !disks.disks.contains_key(disk) {
                problems.push(format!("the disk `{disk}` of a fixed folder is not configured"));
            }
        }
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
        if !config.imgproxy_url.is_empty()
            && let Err(error) = imgproxy(config)
        {
            problems.push(format!(
                "CABINET_IMGPROXY_KEY or CABINET_IMGPROXY_SALT isn't hex: {error}"
            ));
        }
        problems
    }
}

fn hook_of<T, R, F, Fut>(hook: F) -> Hook<T, R>
where
    F: Fn(T) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<R>> + Send + 'static,
{
    Arc::new(move |value| Box::pin(hook(value)))
}

fn imgproxy(config: &CabinetConfig) -> std::result::Result<Imgproxy, hex::FromHexError> {
    let imgproxy = Imgproxy::new(config.imgproxy_url.clone());
    if config.imgproxy_key.is_empty() {
        Ok(imgproxy)
    } else {
        imgproxy.signed(&config.imgproxy_key, &config.imgproxy_salt)
    }
}

/// The transformer from the environment, for apps that register none.
fn transformer_from_env(config: &CabinetConfig) -> Option<Arc<dyn Transformer>> {
    if !config.imgproxy_url.is_empty() {
        return imgproxy(config)
            .ok()
            .map(|imgproxy| Arc::new(imgproxy) as Arc<dyn Transformer>);
    }
    if !config.cloudflare_zone.is_empty() {
        return Some(Arc::new(Cloudflare::new(config.cloudflare_zone.clone())));
    }
    None
}

/// The transformer of apps that register none and set no keys: native, when the crate can make
/// images.
#[cfg_attr(
    feature = "native",
    expect(
        clippy::unnecessary_wraps,
        reason = "without the native feature the app has no default transformer"
    )
)]
fn default_transformer() -> Option<Arc<dyn Transformer>> {
    #[cfg(feature = "native")]
    return Some(Arc::new(crate::transform::Native::new()));
    #[cfg(not(feature = "native"))]
    None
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
        let config = app.config().section::<CabinetConfig>().clone();
        let mut registry = self.registry.clone();
        if registry.transformer.is_none() {
            registry.transformer = transformer_from_env(&config).or_else(default_transformer);
        }
        registry.finish();
        app.singleton(move |_| {
            let registry = registry.clone();
            async move { Ok(registry) }
        });
        if self.migrations {
            app.migrations().add(package_migrations());
        }
        if config.routes {
            crate::http::register(app, &config);
        }
        crate::console::schedule(app, &config);
        app.discover(env!("CARGO_CRATE_NAME"));
    }

    fn boot(&self, app: &Container) -> impl Future<Output = laravel::Result<()>> + Send {
        let config = app.config().section::<CabinetConfig>().clone();
        let problems = self.problems(&config, app.config().section::<Filesystems>());
        async move {
            if !problems.is_empty() {
                return Err(laravel::Error::msg(format!(
                    "cabinet is misconfigured:\n- {}",
                    problems.join("\n- ")
                )));
            }
            check_schema().await
        }
    }
}

/// Refuses a database that a newer cabinet migrated. A database that doesn't answer is left to
/// the first query, so commands that need no database still run.
async fn check_schema() -> laravel::Result<()> {
    match crate::tables::check_schema().await {
        Err(crate::Error::Laravel(error)) if error.downcast_ref::<laravel::db::sqlx::Error>().is_some() => {
            tracing::warn!(%error, "cabinet: couldn't read the schema version");
            Ok(())
        }
        result => result.map_err(crate::Error::into_laravel),
    }
}

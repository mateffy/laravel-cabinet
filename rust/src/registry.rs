use std::fmt;
use std::sync::Arc;

use futures::future::BoxFuture;
use serde_json::{Map, Value};

use crate::actions::ServerAction;
use crate::authorize::Authorizer;
use crate::connectors::{SharedConnector, built_in as built_in_connectors};
use crate::events::{Adding, Deleting, Referencing, Updating};
use crate::file::LayoutEntry;
use crate::folders::{FixedFolder, FolderSet, HasFolder, base_path};
use crate::references::Role;
use crate::sources::{Disk, Link, Record, SharedSource, Vimeo, YouTube};
use crate::transform::Transformer;
use crate::variant::VariantDef;
use crate::{CabinetConfig, Entry, Error, FolderPath, Kind, Result, Rules};

type LabelFn = Arc<dyn Fn(String) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync>;
type ListFn = Arc<dyn Fn() -> BoxFuture<'static, laravel::Result<Vec<(String, String)>>> + Send + Sync>;
pub(crate) type RecordFn = Arc<dyn Fn(String) -> BoxFuture<'static, laravel::Result<Option<RecordInfo>>> + Send + Sync>;
pub(crate) type Hook<T, R> = Arc<dyn Fn(T) -> BoxFuture<'static, Result<R>> + Send + Sync>;
pub(crate) type LayoutFn = Arc<dyn Fn(&LayoutEntry<'_>, &str) -> String + Send + Sync>;
pub(crate) type KindFn = Arc<dyn Fn(&str, &str) -> Kind + Send + Sync>;
pub(crate) type ExtraFn = Arc<dyn Fn(&Entry) -> Map<String, Value> + Send + Sync>;

/// Everything the app registered: variants, models, fixed folders, sources, the transformer, the
/// authorizer, record types, roles, actions, hooks, and the escape hatches. A singleton in the
/// container.
#[derive(Clone, Default)]
pub(crate) struct Registry {
    pub(crate) variants: Vec<VariantDef>,
    pub(crate) mounts: Vec<Mount>,
    pub(crate) sources: Vec<SharedSource>,
    pub(crate) connectors: Vec<SharedConnector>,
    pub(crate) transformer: Option<Arc<dyn Transformer>>,
    pub(crate) authorizer: Option<Arc<dyn Authorizer>>,
    pub(crate) records: Vec<RecordType>,
    pub(crate) roles: Vec<RoleDef>,
    pub(crate) actions: Vec<ServerAction>,
    pub(crate) hooks: Hooks,
    pub(crate) layout: Option<LayoutFn>,
    pub(crate) kind_of: Option<KindFn>,
    pub(crate) extra: Option<ExtraFn>,
}

/// The before-hooks, in the order they were registered.
#[derive(Clone, Default)]
pub(crate) struct Hooks {
    pub(crate) adding: Vec<Hook<Adding, Adding>>,
    pub(crate) updating: Vec<Hook<Updating, Updating>>,
    pub(crate) deleting: Vec<Hook<Deleting, ()>>,
    pub(crate) referencing: Vec<Hook<Referencing, ()>>,
}

impl Hooks {
    pub(crate) async fn adding(&self, mut adding: Adding) -> Result<Adding> {
        for hook in &self.adding {
            adding = hook(adding).await?;
        }
        Ok(adding)
    }

    pub(crate) async fn updating(&self, mut updating: Updating) -> Result<Updating> {
        for hook in &self.updating {
            updating = hook(updating).await?;
        }
        Ok(updating)
    }

    pub(crate) async fn deleting(&self, entry: &Entry) -> Result<()> {
        for hook in &self.deleting {
            hook(Deleting { entry: entry.clone() }).await?;
        }
        Ok(())
    }

    pub(crate) async fn referencing(&self, referencing: &Referencing) -> Result<()> {
        for hook in &self.referencing {
            hook(referencing.clone()).await?;
        }
        Ok(())
    }
}

/// Fixed folders at `base`: the folders of each model of a type, or of a part of the app.
#[derive(Clone)]
pub(crate) struct Mount {
    pub(crate) base: FolderPath,
    pub(crate) folders: FolderSet,
    /// For models: their folders are `base/{key}`, and the fixed folders are inside those.
    pub(crate) model: Option<ModelMount>,
}

#[derive(Clone)]
pub(crate) struct ModelMount {
    pub(crate) label: LabelFn,
    pub(crate) list: ListFn,
}

/// A model type whose models can be placed in folders, or that has references.
#[derive(Clone)]
pub(crate) struct RecordType {
    pub(crate) name: &'static str,
    pub(crate) find: RecordFn,
}

/// What a placed or referencing model shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordInfo {
    pub(crate) title: String,
    pub(crate) url: Option<String>,
}

/// A role of a model type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RoleDef {
    pub(crate) model_type: &'static str,
    pub(crate) name: &'static str,
    pub(crate) role: Role,
}

/// What a fixed path is: a folder from code, or part of the way to one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fixed {
    /// A folder on the way to fixed folders, such as `crm` for `crm/contacts`, or a model base.
    Structure,
    /// A model's own folder, such as `contacts/42`.
    Model { key: String },
    /// A fixed folder, with its rules.
    Folder { label: &'static str, rules: Rules },
}

/// A child folder that code declares.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DeclaredChild {
    pub(crate) path: FolderPath,
    pub(crate) label: String,
    pub(crate) fixed: Fixed,
}

impl Registry {
    /// The sources `disk`, `record`, `link` (web pages), `youtube`, and `vimeo`, the seven
    /// connectors, and the built-in actions.
    pub(crate) fn with_defaults() -> Self {
        Self {
            sources: vec![
                Arc::new(Disk),
                Arc::new(Record),
                Arc::new(Link::new()),
                Arc::new(YouTube),
                Arc::new(Vimeo),
            ],
            connectors: built_in_connectors(),
            actions: crate::actions::built_in(),
            ..Self::default()
        }
    }

    /// Completes what the app registered: the built-in `refresh` works on the entries of every
    /// registered source but `disk`, and on remote entries. The connector actions are added when
    /// the app has a connector.
    pub(crate) fn finish(&mut self) {
        let connectors: Vec<String> = self
            .connectors
            .iter()
            .map(|connector| connector.name().to_owned())
            .collect();
        let items: Vec<String> = self
            .sources
            .iter()
            .map(|source| source.name().to_owned())
            .filter(|name| name != "disk")
            .chain(connectors.iter().cloned())
            .collect();
        for action in self.actions.iter_mut().filter(|action| action.for_items) {
            action.info.sources.clone_from(&items);
        }
        if connectors.is_empty() {
            self.actions.retain(|action| !action.for_remote);
        } else {
            for action in self.actions.iter_mut().filter(|action| action.for_remote) {
                action.info.sources.clone_from(&connectors);
            }
        }
    }

    pub(crate) fn add_model<M: HasFolder>(&mut self) {
        let label: LabelFn = Arc::new(|key: String| {
            Box::pin(async move { Ok(M::find_for_folder(&key).await?.map(|model| model.folder_label())) })
        });
        let list: ListFn = Arc::new(|| {
            Box::pin(async move {
                Ok(M::list_for_folder()
                    .await?
                    .into_iter()
                    .map(|model| (model.folder_key(), model.folder_label()))
                    .collect())
            })
        });
        self.mounts.push(Mount {
            base: base_path(M::BASE),
            folders: FolderSet::of::<M::Folders>(),
            model: Some(ModelMount { label, list }),
        });
    }

    /// The registered source named `name`.
    pub(crate) fn source(&self, name: &str) -> Result<&SharedSource> {
        self.sources
            .iter()
            .find(|source| source.name() == name)
            .ok_or_else(|| Error::UnknownSource(name.to_owned()))
    }

    /// The registered connector named `name`, such as `graph`.
    pub(crate) fn connector(&self, name: &str) -> Result<&SharedConnector> {
        self.connectors
            .iter()
            .find(|connector| connector.name() == name)
            .ok_or_else(|| Error::UnknownConnector(name.to_owned()))
    }

    /// The first registered source that recognizes `url`. Specific sources, such as YouTube, come
    /// before [`Link`](crate::sources::Link), whatever the order they were registered in.
    pub(crate) fn source_for_url(&self, url: &str) -> Result<(&SharedSource, String)> {
        let specific = self.sources.iter().filter(|source| source.name() != "link");
        let links = self.sources.iter().filter(|source| source.name() == "link");
        specific
            .chain(links)
            .find_map(|source| source.parse(url).map(|id| (source, id)))
            .ok_or_else(|| Error::UnknownUrl(url.to_owned()))
    }

    pub(crate) fn variant(&self, name: &str) -> Result<&VariantDef> {
        self.variants
            .iter()
            .find(|variant| variant.name == name)
            .ok_or_else(|| Error::UnknownVariant(name.to_owned()))
    }

    pub(crate) fn record_type(&self, name: &str) -> Option<&RecordType> {
        self.records.iter().find(|record| record.name == name)
    }

    /// The title and URL of the model `key` of the type `model_type`, if the type is registered
    /// and the model exists.
    pub(crate) async fn record(&self, model_type: &str, key: &str) -> Result<Option<RecordInfo>> {
        match self.record_type(model_type) {
            Some(record) => Ok((record.find)(key.to_owned()).await?),
            None => Ok(None),
        }
    }

    pub(crate) fn role(&self, model_type: &str, name: &str) -> Option<&Role> {
        self.roles
            .iter()
            .find(|role| role.model_type == model_type && role.name == name)
            .map(|role| &role.role)
    }

    pub(crate) fn action(&self, name: &str) -> Option<&ServerAction> {
        self.actions.iter().find(|action| action.info.name == name)
    }

    /// The kind of a file, from the app's `kind_of` or from [`Kind::detect`].
    pub(crate) fn kind_of(&self, mime: &str, name: &str) -> Kind {
        match &self.kind_of {
            Some(kind_of) => kind_of(mime, name),
            None => Kind::detect(mime, name),
        }
    }

    /// The path on the disk of the file `name` of an entry, such as `original.pdf`: from the
    /// app's layout or `{CABINET_DIRECTORY}/{id}/{name}`, inside the tenant's directory `root`.
    pub(crate) fn layout(&self, root: &str, entry: &LayoutEntry<'_>, name: &str) -> String {
        let path = if let Some(layout) = &self.layout {
            layout(entry, name)
        } else {
            let directory = CabinetConfig::current().directory;
            crate::tables::join(directory.trim_matches('/'), &format!("{}/{name}", entry.id))
        };
        crate::tables::join(root, path.trim_matches('/'))
    }

    /// What `path` is, if code declares it.
    pub(crate) fn fixed(&self, path: &FolderPath) -> Option<Fixed> {
        if path.is_root() {
            return Some(Fixed::Structure);
        }
        for mount in &self.mounts {
            if mount.base.is_within(path) {
                return Some(Fixed::Structure);
            }
            match mount_child(mount, path) {
                Some(MountChild::Model(key)) => return Some(Fixed::Model { key }),
                Some(MountChild::Folder(folder)) => {
                    return Some(Fixed::Folder {
                        label: folder.label,
                        rules: folder.rules.clone(),
                    });
                }
                None => {}
            }
        }
        None
    }

    /// The nearest fixed folder at or above `path`.
    pub(crate) fn nearest_fixed(&self, path: &FolderPath) -> Option<&FixedFolder> {
        std::iter::once(path.clone())
            .chain(path.ancestors().into_iter().skip(1))
            .find_map(|candidate| {
                self.mounts
                    .iter()
                    .find_map(|mount| match mount_child(mount, &candidate) {
                        Some(MountChild::Folder(folder)) => Some(folder),
                        _ => None,
                    })
            })
    }

    /// The rules of the nearest fixed folder at or above `path`, or rules that accept anything.
    pub(crate) fn fixed_rules(&self, path: &FolderPath) -> Rules {
        self.nearest_fixed(path)
            .map_or_else(Rules::default, |folder| folder.rules.clone())
    }

    /// The folders that code declares in `path`, with their labels. Model folders come from
    /// `list_for_folder`, so this may query the app's models.
    pub(crate) async fn declared_children(&self, path: &FolderPath) -> laravel::Result<Vec<DeclaredChild>> {
        let mut children: Vec<DeclaredChild> = Vec::new();
        let mut push = |child: DeclaredChild| {
            if !children.iter().any(|existing| existing.path == child.path) {
                children.push(child);
            }
        };
        for mount in &self.mounts {
            if mount.base != *path && mount.base.is_within(path) {
                let rest = relative(&mount.base, path).unwrap_or_default();
                let segment = rest.split('/').next().unwrap_or_default();
                push(DeclaredChild {
                    path: path.child(segment),
                    label: title_case(segment),
                    fixed: Fixed::Structure,
                });
                continue;
            }
            match &mount.model {
                Some(model) if mount.base == *path => {
                    for (key, label) in (model.list)().await? {
                        push(DeclaredChild {
                            path: path.child(&key),
                            label,
                            fixed: Fixed::Model { key },
                        });
                    }
                }
                Some(_) if path.parent().as_ref() == Some(&mount.base) => {
                    push_folders(&mut push, path, &mount.folders.folders);
                }
                None if mount.base == *path => push_folders(&mut push, path, &mount.folders.folders),
                _ => {}
            }
        }
        Ok(children)
    }

    /// The label of `path`: a model's label, a fixed folder's label, or its name.
    pub(crate) async fn label(&self, path: &FolderPath) -> laravel::Result<String> {
        match self.fixed(path) {
            Some(Fixed::Folder { label, .. }) => Ok(label.to_owned()),
            Some(Fixed::Model { key }) => {
                let parent = path.parent().unwrap_or_default();
                let mount = self
                    .mounts
                    .iter()
                    .find(|mount| mount.base == parent && mount.model.is_some());
                match mount.and_then(|mount| mount.model.as_ref()) {
                    Some(model) => Ok((model.label)(key.clone()).await?.unwrap_or(key)),
                    None => Ok(key),
                }
            }
            Some(Fixed::Structure) if path.is_root() => Ok("Files".to_owned()),
            Some(Fixed::Structure) => Ok(title_case(path.name())),
            None => Ok(path.name().to_owned()),
        }
    }

    /// The problems with what was registered, for the boot check.
    pub(crate) fn problems(&self) -> Vec<String> {
        let mut problems = Vec::new();
        for mount in &self.mounts {
            if mount.base.is_reserved() {
                problems.push(format!(
                    "`{}` has a segment that starts with `@`, which is reserved for feeds",
                    mount.base
                ));
            }
            let mut seen = Vec::new();
            for folder in &mount.folders.folders {
                if crate::path::segment_problem(folder.segment).is_some()
                    || folder.segment.contains('/')
                    || folder.segment.starts_with('@')
                {
                    problems.push(format!(
                        "the fixed folder `{}` in `{}` isn't a valid name",
                        folder.segment, mount.base
                    ));
                }
                if seen.contains(&folder.segment) {
                    problems.push(format!(
                        "`{}` has two fixed folders named `{}`",
                        mount.base, folder.segment
                    ));
                }
                seen.push(folder.segment);
                for variant in &folder.rules.variants {
                    if !self.variants.iter().any(|known| known.name == variant) {
                        problems.push(format!(
                            "the fixed folder `{}/{}` uses the variant `{variant}`, which isn't registered; register your enum with `.variants::<YourVariants>()`",
                            mount.base, folder.segment
                        ));
                    }
                }
                for source in &folder.rules.sources {
                    if self.source(source).is_err() {
                        problems.push(format!(
                            "the fixed folder `{}/{}` accepts the source `{source}`, which isn't registered",
                            mount.base, folder.segment
                        ));
                    }
                }
            }
        }
        for (index, mount) in self.mounts.iter().enumerate() {
            for other in &self.mounts[index + 1..] {
                if mount.base == other.base && mount.model.is_some() && other.model.is_some() {
                    problems.push(format!("two model types share the folder `{}`", mount.base));
                }
            }
        }
        for role in &self.roles {
            for source in &role.role.rules.sources {
                if self.source(source).is_err() {
                    problems.push(format!(
                        "the role `{}` of `{}` accepts the source `{source}`, which isn't registered",
                        role.name, role.model_type
                    ));
                }
            }
        }
        for action in &self.actions {
            if action.handler.is_none() {
                problems.push(format!(
                    "the action `{}` has no handler: add `.handle(...)`",
                    action.info.name
                ));
            }
        }
        for connector in &self.connectors {
            let name = connector.name();
            if name.is_empty()
                || name.len() > 32
                || !name.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
            {
                problems.push(format!(
                    "the connector `{name}` needs a name of 1 to 32 lowercase letters, digits, or `-`"
                ));
            }
        }
        problems
    }

    /// The disks that fixed folders name, for the boot check.
    pub(crate) fn folder_disks(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.mounts
            .iter()
            .flat_map(|mount| mount.folders.folders.iter().filter_map(|folder| folder.disk))
    }
}

enum MountChild<'a> {
    Model(String),
    Folder(&'a FixedFolder),
}

/// What `path` is in `mount`: a model's folder, or a fixed folder.
fn mount_child<'a>(mount: &'a Mount, path: &FolderPath) -> Option<MountChild<'a>> {
    let rest = relative(path, &mount.base)?;
    let segments: Vec<&str> = rest.split('/').collect();
    let segment = match (&mount.model, segments.as_slice()) {
        (Some(_), [key]) => return Some(MountChild::Model((*key).to_owned())),
        (Some(_), [_, segment]) | (None, [segment]) => *segment,
        _ => return None,
    };
    mount
        .folders
        .folders
        .iter()
        .find(|folder| folder.segment == segment)
        .map(MountChild::Folder)
}

fn push_folders(push: &mut impl FnMut(DeclaredChild), path: &FolderPath, folders: &[FixedFolder]) {
    for folder in folders {
        push(DeclaredChild {
            path: path.child(folder.segment),
            label: folder.label.to_owned(),
            fixed: Fixed::Folder {
                label: folder.label,
                rules: folder.rules.clone(),
            },
        });
    }
}

/// `path` relative to `base`, if it lies strictly inside it.
fn relative(path: &FolderPath, base: &FolderPath) -> Option<String> {
    if path == base || !path.is_within(base) {
        return None;
    }
    Some(if base.is_root() {
        path.as_str().to_owned()
    } else {
        path.as_str()[base.as_str().len() + 1..].to_owned()
    })
}

/// `crm-contacts` → `Crm contacts`: a label for a folder that code declares without one.
pub(crate) fn title_case(segment: &str) -> String {
    let words = segment.replace(['-', '_'], " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl fmt::Debug for Registry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Registry")
            .field("variants", &self.variants)
            .field(
                "mounts",
                &self.mounts.iter().map(|mount| mount.base.as_str()).collect::<Vec<_>>(),
            )
            .field("sources", &self.sources)
            .field(
                "connectors",
                &self.connectors.iter().map(|c| c.name()).collect::<Vec<_>>(),
            )
            .field("transformer", &self.transformer)
            .field("authorizer", &self.authorizer.is_some())
            .field("roles", &self.roles)
            .field(
                "actions",
                &self
                    .actions
                    .iter()
                    .map(|action| action.info.name.as_str())
                    .collect::<Vec<_>>(),
            )
            .finish_non_exhaustive()
    }
}

/// The registry of the running app.
pub(crate) async fn registry() -> Result<Arc<Registry>> {
    Ok(laravel::resolve::<Registry>().await?.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::ServerAction;
    use crate::connectors::{Connect, Connector, RemoteItem, RemotePage};
    use crate::folder::Folder;
    use crate::folders::FixedFolder;
    use crate::references::Role;
    use futures::future::BoxFuture;

    fn folder(segment: &'static str) -> FixedFolder {
        FixedFolder {
            segment,
            label: "Label",
            rules: Rules::new(),
            disk: None,
            validate: None,
        }
    }

    fn mount(base: &str, model: bool, folders: Vec<FixedFolder>) -> Mount {
        Mount {
            base: FolderPath::parse(base).unwrap(),
            folders: FolderSet { folders },
            model: model.then(|| ModelMount {
                label: Arc::new(|key| Box::pin(async move { Ok(Some(format!("Model {key}"))) })),
                list: Arc::new(|| Box::pin(async { Ok(Vec::new()) })),
            }),
        }
    }

    #[derive(Debug)]
    struct BadConnector;

    impl Connector for BadConnector {
        const NAME: &'static str = "Bad Name!";
        const LABEL: &'static str = "Bad";

        fn list<'a>(
            &'a self,
            _: &'a Connect,
            _: Option<&'a str>,
            _: Option<&'a str>,
        ) -> BoxFuture<'a, Result<RemotePage>> {
            Box::pin(async { Ok(RemotePage::default()) })
        }

        fn stat<'a>(&'a self, _: &'a Connect, _: &'a str) -> BoxFuture<'a, Result<Option<RemoteItem>>> {
            Box::pin(async { Ok(None) })
        }

        fn read<'a>(&'a self, _: &'a Connect, _: &'a str) -> BoxFuture<'a, Result<Vec<u8>>> {
            Box::pin(async { Ok(Vec::new()) })
        }
    }

    #[test]
    fn the_registry_problems_name_every_problem() {
        let mut registry = Registry::default();
        let mut bad = folder("bad/name");
        bad.rules.variants = vec!["thumb".to_owned()];
        bad.rules.sources = vec!["gone".to_owned()];
        registry
            .mounts
            .push(mount("@feeds", false, vec![bad, folder("bad/name")]));
        registry.mounts.push(mount("contacts", true, Vec::new()));
        registry.mounts.push(mount("contacts", true, Vec::new()));
        registry.roles.push(RoleDef {
            model_type: "listing",
            name: "cover",
            role: Role::one().source_name("gone"),
        });
        registry.actions.push(ServerAction::new("broken", "Broken"));
        registry.connectors.push(Arc::new(BadConnector));
        let problems = registry.problems();
        for expected in [
            "reserved for feeds",
            "isn't a valid name",
            "two fixed folders named",
            "uses the variant `thumb`",
            "accepts the source `gone`",
            "two model types share the folder",
            "the action `broken` has no handler",
            "needs a name of 1 to 32",
        ] {
            assert!(
                problems.iter().any(|problem| problem.contains(expected)),
                "{expected}: {problems:?}"
            );
        }
    }

    #[test]
    fn labels_come_from_the_mount_or_the_path() {
        let registry = {
            let mut registry = Registry::default();
            registry
                .mounts
                .push(mount("crm/contacts", true, vec![folder("images")]));
            registry.mounts.push(mount("shared", false, vec![folder("brand")]));
            registry
        };
        let label = |path: &str| laravel::testing::__run(registry.label(&FolderPath::parse(path).unwrap())).unwrap();
        assert_eq!(label("crm/contacts/42"), "Model 42");
        assert_eq!(label("shared/brand"), "Label");
        assert_eq!(label(""), "Files");
        assert_eq!(label("crm"), "Crm");
        assert_eq!(label("dynamic"), "dynamic");

        let mut unlabeled = Registry::default();
        unlabeled.mounts.push(Mount {
            base: FolderPath::parse("contacts").unwrap(),
            folders: FolderSet { folders: Vec::new() },
            model: Some(ModelMount {
                label: Arc::new(|_| Box::pin(async { Ok(None) })),
                list: Arc::new(|| Box::pin(async { Ok(Vec::new()) })),
            }),
        });
        let label = laravel::testing::__run(unlabeled.label(&FolderPath::parse("contacts/42").unwrap())).unwrap();
        assert_eq!(label, "42");
    }

    #[test]
    fn records_are_found_only_when_their_type_is_registered() {
        let mut registry = Registry::default();
        registry.records.push(RecordType {
            name: "contract",
            find: Arc::new(|key| {
                Box::pin(async move {
                    Ok(Some(RecordInfo {
                        title: format!("Contract {key}"),
                        url: None,
                    }))
                })
            }),
        });
        laravel::testing::__run(async {
            assert_eq!(
                registry.record("contract", "7").await.unwrap().unwrap().title,
                "Contract 7"
            );
            assert!(registry.record("listing", "7").await.unwrap().is_none());
        });
    }

    #[test]
    fn folder_names_and_relative_paths() {
        assert_eq!(title_case("crm-contacts"), "Crm contacts");
        assert_eq!(title_case("a_b"), "A b");
        assert_eq!(title_case(""), "");
        let path = FolderPath::parse("a/b/c").unwrap();
        assert_eq!(relative(&path, &FolderPath::root()).as_deref(), Some("a/b/c"));
        assert_eq!(
            relative(&path, &FolderPath::parse("a").unwrap()).as_deref(),
            Some("b/c")
        );
        assert_eq!(relative(&path, &path), None);
        assert_eq!(relative(&FolderPath::parse("x").unwrap(), &path), None);
    }

    #[test]
    fn the_debug_output_names_what_is_registered() {
        let mut registry = Registry::default();
        registry.mounts.push(mount("contacts", true, vec![folder("images")]));
        registry.connectors.push(Arc::new(BadConnector));
        registry.actions.push(ServerAction::new("x", "X"));
        let text = format!("{registry:?}");
        assert!(text.contains("contacts") && text.contains("Bad Name!"), "{text}");
        assert!(text.contains("Registry"), "{text}");
        // The boilerplate of the test connector answers empty.
        laravel::testing::__run(async {
            let connector = BadConnector;
            let connect = Connect::for_test(&serde_json::json!({}));
            assert_eq!(connector.list(&connect, None, None).await.unwrap().items.len(), 0);
            assert!(connector.stat(&connect, "x").await.unwrap().is_none());
            assert_eq!(connector.read(&connect, "x").await.unwrap().len(), 0);
        });
        // The mount helpers agree on the declared children.
        laravel::testing::__run(async {
            let children = registry
                .declared_children(&FolderPath::parse("contacts").unwrap())
                .await
                .unwrap();
            assert_eq!(children.len(), 0);
            let _ = Folder::parse("contacts/42/images").unwrap();
        });
    }
}

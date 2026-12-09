use std::fmt;
use std::sync::Arc;

use futures::future::BoxFuture;

use crate::authorize::Authorizer;
use crate::folders::{FixedFolder, FolderSet, HasFolder, base_path};
use crate::sources::{Disk, SharedSource};
use crate::transform::Transformer;
use crate::variant::VariantDef;
use crate::{Error, FolderPath, Result, Rules};

type LabelFn = Arc<dyn Fn(String) -> BoxFuture<'static, laravel::Result<Option<String>>> + Send + Sync>;
type ListFn = Arc<dyn Fn() -> BoxFuture<'static, laravel::Result<Vec<(String, String)>>> + Send + Sync>;
type RecordFn = Arc<dyn Fn(String) -> BoxFuture<'static, laravel::Result<Option<RecordInfo>>> + Send + Sync>;

/// Everything the app registered: variants, models, fixed folders, sources, the transformer, the
/// authorizer, and record types. A singleton in the container.
#[derive(Clone, Default)]
pub(crate) struct Registry {
    pub(crate) variants: Vec<VariantDef>,
    pub(crate) mounts: Vec<Mount>,
    pub(crate) sources: Vec<SharedSource>,
    pub(crate) transformer: Option<Arc<dyn Transformer>>,
    pub(crate) authorizer: Option<Arc<dyn Authorizer>>,
    pub(crate) records: Vec<RecordType>,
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

/// A model type whose models can be placed in folders.
#[derive(Clone)]
pub(crate) struct RecordType {
    pub(crate) name: &'static str,
    pub(crate) find: RecordFn,
}

/// What a placed model shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RecordInfo {
    pub(crate) title: String,
    pub(crate) url: Option<String>,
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
    pub(crate) fn with_defaults() -> Self {
        Self {
            sources: vec![Arc::new(Disk)],
            ..Self::default()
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

    /// What `path` is, if code declares it.
    pub(crate) fn fixed(&self, path: &FolderPath) -> Option<Fixed> {
        if path.is_root() {
            return Some(Fixed::Structure);
        }
        for mount in &self.mounts {
            if mount.base.is_within(path) {
                return Some(Fixed::Structure);
            }
            let Some(rest) = relative(path, &mount.base) else {
                continue;
            };
            let segments: Vec<&str> = rest.split('/').collect();
            let folder_segment = match (&mount.model, segments.as_slice()) {
                (Some(_), [key]) => {
                    return Some(Fixed::Model { key: (*key).to_owned() });
                }
                (Some(_), [_, segment]) | (None, [segment]) => *segment,
                _ => continue,
            };
            if let Some(folder) = find(&mount.folders.folders, folder_segment) {
                return Some(Fixed::Folder {
                    label: folder.label,
                    rules: folder.rules.clone(),
                });
            }
        }
        None
    }

    /// The rules of the nearest fixed folder at or above `path`, or rules that accept anything.
    pub(crate) fn fixed_rules(&self, path: &FolderPath) -> Rules {
        for candidate in std::iter::once(path.clone()).chain(path.ancestors().into_iter().skip(1)) {
            if let Some(Fixed::Folder { rules, .. }) = self.fixed(&candidate) {
                return rules;
            }
        }
        Rules::default()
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
            let mut seen = Vec::new();
            for folder in &mount.folders.folders {
                if crate::path::segment_problem(folder.segment).is_some() || folder.segment.contains('/') {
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
        problems
    }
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

fn find<'a>(folders: &'a [FixedFolder], segment: &str) -> Option<&'a FixedFolder> {
    folders.iter().find(|folder| folder.segment == segment)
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
            .field("transformer", &self.transformer)
            .field("authorizer", &self.authorizer.is_some())
            .finish_non_exhaustive()
    }
}

/// The registry of the running app.
pub(crate) async fn registry() -> Result<Registry> {
    Ok((*laravel::resolve::<Registry>().await?).clone())
}

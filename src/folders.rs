use std::fmt::Debug;
use std::future::Future;
use std::hash::Hash;

use serde::{Deserialize, Serialize};

use crate::folder::Folder;
use crate::sources::Source;
use crate::{FolderPath, Kind, Variants};

/// The fixed folders of a model, or of a part of the app: a fieldless enum.
///
/// Fixed folders always exist, even when empty, and users can't rename or delete them. Users may
/// add dynamic folders inside them, which take the fixed folder's rules.
///
/// ```ignore
/// #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, cabinet::Folders)]
/// pub enum ContactFolder {
///     #[folder("images", accepts = [Image], variants = [Variant::Thumb, Variant::Card])]
///     Images,
///     #[folder("documents", label = "Documents", accepts = [Pdf, Document], max_megabytes = 20)]
///     Documents,
///     #[folder("avatar", accepts = [Image], single)]
///     Avatar,
/// }
/// ```
pub trait Folders: Copy + Eq + Hash + Debug + Send + Sync + 'static {
    /// Every fixed folder, in the order the browser shows them.
    fn all() -> &'static [Self];

    /// The folder's name in paths, such as `images`.
    fn segment(self) -> &'static str;

    /// The name the browser shows, such as `Images`.
    fn label(self) -> &'static str;

    /// What the folder accepts, and which variants its images get.
    fn rules(self) -> Rules;
}

/// A model, or a part of the app, without fixed folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NoFolders {}

impl Folders for NoFolders {
    fn all() -> &'static [Self] {
        &[]
    }

    fn segment(self) -> &'static str {
        match self {}
    }

    fn label(self) -> &'static str {
        match self {}
    }

    fn rules(self) -> Rules {
        match self {}
    }
}

/// What a folder accepts, and which variants its images get. The empty rules accept anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct Rules {
    /// The kinds it accepts. Empty means any kind.
    pub accepts: Vec<Kind>,
    /// The sources it accepts, by name, such as `disk` or `youtube`. Empty means any source.
    pub sources: Vec<String>,
    /// The largest file it accepts, in bytes.
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub max_bytes: Option<u64>,
    /// Whether it holds one entry at most. A new entry replaces the old one.
    pub single: bool,
    /// The variants its images get, by name.
    pub variants: Vec<String>,
}

impl Rules {
    /// Rules that accept anything.
    pub fn new() -> Self {
        Self::default()
    }

    /// Accepts only these kinds.
    #[must_use]
    pub fn accepts(mut self, kinds: impl IntoIterator<Item = Kind>) -> Self {
        self.accepts.extend(kinds);
        self
    }

    /// Accepts entries of the source `S` too. Without any, every source is accepted.
    #[must_use]
    pub fn source<S: Source>(self) -> Self {
        self.source_name(S::NAME)
    }

    /// Accepts entries of the source named `name` too.
    #[must_use]
    pub fn source_name(mut self, name: &str) -> Self {
        self.sources.push(name.to_owned());
        self
    }

    /// Accepts files of up to `megabytes`.
    #[must_use]
    pub fn max_megabytes(mut self, megabytes: u64) -> Self {
        self.max_bytes = Some(megabytes * 1024 * 1024);
        self
    }

    /// Holds one entry at most.
    #[must_use]
    pub fn single(mut self) -> Self {
        self.single = true;
        self
    }

    /// Gives its images `variant`.
    #[must_use]
    pub fn variant<V: Variants>(mut self, variant: V) -> Self {
        self.variants.push(variant.name().to_owned());
        self
    }

    /// Whether these rules accept an entry of `kind` from `source`, of `size` bytes if it's a file.
    pub fn allows(&self, kind: Kind, source: &str, size: Option<u64>) -> Result<(), String> {
        if !self.accepts.is_empty() && !self.accepts.contains(&kind) {
            let accepted: Vec<&str> = self.accepts.iter().map(|kind| kind.as_str()).collect();
            return Err(format!("this folder accepts {}, not {kind}", accepted.join(", ")));
        }
        if !self.sources.is_empty() && !self.sources.iter().any(|name| name == source) {
            return Err(format!(
                "this folder accepts entries from {}, not from {source}",
                self.sources.join(", ")
            ));
        }
        if let (Some(max), Some(size)) = (self.max_bytes, size)
            && size > max
        {
            return Err(format!(
                "this folder accepts files of up to {}, and this file has {}",
                human_size(max),
                human_size(size)
            ));
        }
        Ok(())
    }

    /// The rules that both allow: a dynamic folder may narrow its fixed folder's rules, but not
    /// widen them.
    #[must_use]
    pub fn narrow(&self, inner: &Self) -> Self {
        Self {
            accepts: intersect(&self.accepts, &inner.accepts),
            sources: intersect(&self.sources, &inner.sources),
            max_bytes: match (self.max_bytes, inner.max_bytes) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
            single: self.single || inner.single,
            variants: self.variants.clone(),
        }
    }
}

/// The items both lists allow, where an empty list allows everything. Lists without a common item
/// keep the outer list: an empty result would read as "anything".
fn intersect<T: Clone + PartialEq>(outer: &[T], inner: &[T]) -> Vec<T> {
    match (outer.is_empty(), inner.is_empty()) {
        (true, _) => inner.to_vec(),
        (_, true) => outer.to_vec(),
        _ => {
            let common: Vec<T> = outer.iter().filter(|item| inner.contains(item)).cloned().collect();
            if common.is_empty() { outer.to_vec() } else { common }
        }
    }
}

pub(crate) fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    #[expect(clippy::cast_precision_loss, reason = "a size for people to read")]
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// A model with a folder of its own, at `BASE/{key}`. Its fixed folders are inside it.
///
/// ```ignore
/// impl cabinet::HasFolder for Contact {
///     type Folders = ContactFolder;
///     const BASE: &'static str = "contacts";
///
///     fn folder_key(&self) -> String {
///         self.id.to_string()
///     }
///
///     fn folder_label(&self) -> String {
///         self.name.clone()
///     }
///
///     async fn find_for_folder(key: &str) -> laravel::Result<Option<Self>> {
///         Ok(Contact::find(key.parse::<i64>()?).await?)
///     }
/// }
/// ```
///
/// Register the model with [`CabinetServiceProvider::model`](crate::CabinetServiceProvider::model),
/// so the browser shows its folders with their labels.
pub trait HasFolder: Sized + Send + Sync + 'static {
    /// The fixed folders inside each model's folder. Use [`NoFolders`] for none.
    type Folders: Folders;

    /// The folder that holds the folders of all models of this type, such as `contacts` or
    /// `crm/contacts`.
    const BASE: &'static str;

    /// The name of this model's folder in `BASE`, usually its key.
    fn folder_key(&self) -> String;

    /// The name the browser shows for this model's folder.
    fn folder_label(&self) -> String {
        self.folder_key()
    }

    /// The model whose folder is `key`, to label it in the browser.
    fn find_for_folder(key: &str) -> impl Future<Output = laravel::Result<Option<Self>>> + Send;

    /// The models whose folders the browser lists in `BASE`. By default none: then `BASE` lists
    /// only the folders that hold something.
    fn list_for_folder() -> impl Future<Output = laravel::Result<Vec<Self>>> + Send {
        async { Ok(Vec::new()) }
    }
}

/// The folders of a model that implements [`HasFolder`].
pub trait HasFolderExt: HasFolder {
    /// This model's folder, such as `contacts/42`.
    fn folder(&self) -> Folder {
        Folder::at(model_path::<Self>(&self.folder_key()))
    }

    /// One of this model's fixed folders, such as `contacts/42/images`.
    fn files(&self, folder: Self::Folders) -> Folder {
        Folder::at(model_path::<Self>(&self.folder_key()).child(folder.segment()))
    }
}

impl<T: HasFolder> HasFolderExt for T {}

pub(crate) fn model_path<M: HasFolder>(key: &str) -> FolderPath {
    base_path(M::BASE).child(key)
}

/// `BASE` as a path. An invalid `BASE` is a bug in the app; the provider checks it at boot.
pub(crate) fn base_path(base: &str) -> FolderPath {
    FolderPath::parse(base).unwrap_or_else(|_| FolderPath::root().child(base))
}

/// The fixed folders of a [`Folders`] type, without the type.
#[derive(Debug, Clone)]
pub struct FolderSet {
    pub(crate) folders: Vec<FixedFolder>,
}

impl FolderSet {
    /// The fixed folders of `F`.
    pub fn of<F: Folders>() -> Self {
        Self {
            folders: F::all()
                .iter()
                .map(|folder| FixedFolder {
                    segment: folder.segment(),
                    label: folder.label(),
                    rules: folder.rules(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct FixedFolder {
    pub(crate) segment: &'static str,
    pub(crate) label: &'static str,
    pub(crate) rules: Rules,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_check_kind_source_and_size() {
        let rules = Rules::new().accepts([Kind::Image]).source_name("disk").max_megabytes(1);
        assert!(rules.allows(Kind::Image, "disk", Some(10)).is_ok());
        assert!(rules.allows(Kind::Pdf, "disk", Some(10)).is_err());
        assert!(rules.allows(Kind::Image, "youtube", None).is_err());
        assert!(rules.allows(Kind::Image, "disk", Some(2 * 1024 * 1024)).is_err());
        assert!(Rules::new().allows(Kind::Other, "anything", Some(u64::MAX)).is_ok());
    }

    #[test]
    fn narrowing_never_widens() {
        let fixed = Rules::new().accepts([Kind::Image, Kind::Video]).max_megabytes(10);
        let inner = Rules::new().accepts([Kind::Video, Kind::Pdf]).max_megabytes(20);
        let narrowed = fixed.narrow(&inner);
        assert_eq!(narrowed.accepts, [Kind::Video]);
        assert_eq!(narrowed.max_bytes, Some(10 * 1024 * 1024));
        assert_eq!(fixed.narrow(&Rules::new()), fixed);
    }

    #[test]
    fn sizes_read_well() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(5 * 1024 * 1024), "5.0 MB");
    }
}

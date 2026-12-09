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
/// add user folders inside them, which take the fixed folder's rules.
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
///     #[folder("contracts", disk = "private", validate = crate::rules::signed_pdf)]
///     Contracts,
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

    /// The disk for new files in this folder and in the user folders inside it. `None` means
    /// `CABINET_DISK`.
    fn disk(self) -> Option<&'static str> {
        None
    }

    /// A check of your own, after the rules, for this folder and the user folders inside it.
    fn validate(self) -> Option<Validator> {
        None
    }
}

/// A check of your own for a folder: `Err` with a message refuses the entry with a 422.
///
/// ```ignore
/// fn signed_pdf(candidate: &cabinet::Candidate<'_>) -> Result<(), String> {
///     if candidate.name.ends_with(".signed.pdf") {
///         Ok(())
///     } else {
///         Err("this folder accepts signed PDFs only".to_owned())
///     }
/// }
/// ```
pub type Validator = fn(&Candidate<'_>) -> Result<(), String>;

/// An entry that is about to go into a folder, for a [`Validator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Candidate<'a> {
    /// The folder it goes into.
    pub folder: &'a FolderPath,
    /// Its name.
    pub name: &'a str,
    /// Its kind.
    pub kind: Kind,
    /// Its source, such as `disk` or `youtube`.
    pub source: &'a str,
    /// Its size in bytes, for a file.
    pub size: Option<u64>,
    /// Its MIME type, for a file.
    pub mime: Option<&'a str>,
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
#[serde(default)]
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
        self.max_bytes = Some(megabytes * MEGABYTE);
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

    /// Whether these rules accept an entry of `kind` from `source`, of `size` bytes if it's a
    /// file. The checks run in the order of the specification: kind, source, size.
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
                "this folder accepts files of up to {} MB, and this file has {} MB",
                megabytes(max),
                megabytes(size)
            ));
        }
        Ok(())
    }

    /// The rules that both allow: a user folder may narrow its fixed folder's rules, but not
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

const MEGABYTE: u64 = 1024 * 1024;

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

/// Bytes in megabytes with one decimal place, rounded half up. Integer arithmetic, so the PHP
/// package gives the same text.
pub(crate) fn megabytes(bytes: u64) -> String {
    let tenths = (u128::from(bytes) * 10 + u128::from(MEGABYTE / 2)) / u128::from(MEGABYTE);
    format!("{}.{}", tenths / 10, tenths % 10)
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
                    disk: folder.disk(),
                    validate: folder.validate(),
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
    pub(crate) disk: Option<&'static str>,
    pub(crate) validate: Option<Validator>,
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
    fn megabytes_round_half_up() {
        assert_eq!(megabytes(0), "0.0");
        assert_eq!(megabytes(262_144), "0.3");
        assert_eq!(megabytes(5 * 1024 * 1024), "5.0");
        assert_eq!(megabytes(1_572_864), "1.5");
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
    enum Plain {
        Files,
    }

    impl Folders for Plain {
        fn all() -> &'static [Self] {
            &[Self::Files]
        }

        fn segment(self) -> &'static str {
            "files"
        }

        fn label(self) -> &'static str {
            "Files"
        }

        fn rules(self) -> Rules {
            Rules::new()
        }
    }

    struct Thing;

    impl HasFolder for Thing {
        type Folders = Plain;
        const BASE: &'static str = "things";

        fn folder_key(&self) -> String {
            "1".to_owned()
        }

        #[allow(clippy::unused_async_trait_impl, reason = "the trait's method is async")]
        async fn find_for_folder(_: &str) -> laravel::Result<Option<Self>> {
            Ok(None)
        }
    }

    #[test]
    fn a_folder_type_keeps_the_defaults() {
        let set = FolderSet::of::<Plain>();
        assert_eq!(set.folders[0].segment, "files");
        assert_eq!(set.folders[0].disk, None);
        assert!(set.folders[0].validate.is_none());
        assert_eq!(<NoFolders as Folders>::all().len(), 0);
        assert_eq!(Thing.folder_label(), "1");
        assert!(laravel::testing::__run(Thing::list_for_folder()).unwrap().is_empty());
    }
}

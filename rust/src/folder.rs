//! Folders: listing them, adding to them, and creating, renaming, moving, and deleting them.

use laravel::db::{col, values};
use laravel::http::UploadedFile;
use serde_json::{Value, json};

use crate::entry::{self, Entry};
use crate::file::{Added, Contents, NewFile, StoredFile};
use crate::registry::{Fixed, registry};
use crate::sources::Source;
use crate::tables::{ENTRIES, FOLDERS, table};
use crate::{Error, FolderPath, HasFolder, Kind, Listing, Result, Rules, Timestamp, Variants};

/// A folder, by path. Making one is free: nothing is stored until something is added to it, or
/// it is [created](Folder::create) as an empty dynamic folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Folder {
    path: FolderPath,
}

/// A model's fixed folder, such as `contact.files(ContactFolder::Images)`. The same as a
/// [`Folder`].
pub type Collection = Folder;

impl Folder {
    /// The folder at `path`.
    pub fn at(path: FolderPath) -> Self {
        Self { path }
    }

    /// The folder at `path`, parsed.
    pub fn parse(path: &str) -> Result<Self> {
        Ok(Self::at(FolderPath::parse(path)?))
    }

    /// The root folder.
    pub fn root() -> Self {
        Self::at(FolderPath::root())
    }

    /// Its path.
    pub fn path(&self) -> &FolderPath {
        &self.path
    }

    /// The folder `name` inside this one. Nothing is stored.
    #[must_use]
    pub fn folder(&self, name: impl std::fmt::Display) -> Self {
        Self::at(self.path.child(name))
    }

    /// What the folder holds: its folders and entries, with labels and URLs, as the browser
    /// shows it.
    pub async fn list(&self) -> Result<Listing> {
        crate::listing::list(&self.path, None).await
    }

    /// The entries in this folder, in order.
    pub async fn entries(&self) -> Result<Vec<Entry>> {
        Entry::in_folder(&self.path).await
    }

    /// The first entry, such as the one image of a `single` folder.
    pub async fn first(&self) -> Result<Option<Entry>> {
        Ok(self.entries().await?.into_iter().next())
    }

    /// The URL of `variant` of the first entry's image.
    pub async fn first_url<V: Variants>(&self, variant: V) -> Result<Option<String>> {
        match self.first().await? {
            Some(entry) => entry.url(variant).await,
            None => Ok(None),
        }
    }

    /// The rules of this folder: those of the nearest fixed folder at or above it, narrowed by
    /// the rules of the dynamic folders in between.
    pub async fn rules(&self) -> Result<Rules> {
        let registry = registry().await?;
        let mut rules = registry.fixed_rules(&self.path);
        let ancestors: Vec<String> = self
            .path
            .ancestors()
            .iter()
            .map(|path| path.as_str().to_owned())
            .collect();
        if ancestors.is_empty() {
            return Ok(rules);
        }
        let mut rows: Vec<(String, Option<Value>)> = table(FOLDERS)
            .select(["path", "rules"])
            .filter(col("path").is_in(&ancestors))
            .get()
            .await?;
        rows.sort_by_key(|(path, _)| path.len());
        for (_, own) in rows {
            if let Some(own) = own.and_then(|value| serde_json::from_value::<Rules>(value).ok()) {
                rules = rules.narrow(&own);
            }
        }
        Ok(rules)
    }

    /// Whether this folder accepts an entry of `kind` from `source`, of `size` bytes if a file.
    pub async fn check(&self, kind: Kind, source: &str, size: Option<u64>) -> Result<()> {
        self.rules().await?.allows(kind, source, size).map_err(Error::Rejected)
    }

    /// Whether code declares this folder, so users can't rename, move, or delete it.
    pub async fn is_fixed(&self) -> Result<bool> {
        Ok(registry().await?.fixed(&self.path).is_some())
    }

    /// Creates the empty dynamic folder `name` inside this one, and returns it.
    pub async fn create(&self, name: &str) -> Result<Self> {
        self.create_with(name, None).await
    }

    /// Creates the dynamic folder `name` with rules of its own, which narrow the rules it
    /// inherits.
    pub async fn create_with(&self, name: &str, rules: Option<Rules>) -> Result<Self> {
        let name = crate::path::check_name(name)?;
        let path = self.path.join(&name)?;
        let registry = registry().await?;
        if registry.fixed(&path).is_some() || exists(&path).await? {
            return Err(Error::Conflict(format!("a folder `{path}` already exists")));
        }
        index(&self.path).await?;
        let rules = rules.map(serde_json::to_value).transpose()?;
        table(FOLDERS)
            .insert(values! {
                path: path.as_str(),
                parent: self.path.as_str(),
                name: &name,
                rules: rules,
                created_at: Timestamp::now(),
            })
            .await?;
        Ok(Self::at(path))
    }

    /// Renames this dynamic folder. Everything inside moves with it.
    pub async fn rename(&mut self, name: &str) -> Result<()> {
        let name = crate::path::check_name(name)?;
        let parent = self.path.parent().unwrap_or_default();
        let target = parent.join(&name)?;
        self.relocate(target).await
    }

    /// Moves this dynamic folder into `parent`. Everything inside moves with it.
    pub async fn move_to(&mut self, parent: &FolderPath) -> Result<()> {
        let target = parent.join(self.path.name())?;
        self.relocate(target).await
    }

    async fn relocate(&mut self, target: FolderPath) -> Result<()> {
        if target == self.path {
            return Ok(());
        }
        let registry = registry().await?;
        if registry.fixed(&self.path).is_some() {
            return Err(Error::FixedFolder(self.path.to_string()));
        }
        if !exists(&self.path).await? {
            return Err(Error::FolderNotFound(self.path.to_string()));
        }
        if target.is_within(&self.path) {
            return Err(Error::Conflict("a folder can't move into itself".to_owned()));
        }
        if registry.fixed(&target).is_some() || exists(&target).await? {
            return Err(Error::Conflict(format!("a folder `{target}` already exists")));
        }
        let parent = target.parent().unwrap_or_default();
        Folder::at(parent.clone()).check_moving_contents(&self.path).await?;
        index(&parent).await?;

        let from = self.path.clone();
        let folders: Vec<String> = table(FOLDERS)
            .filter(col("path").eq(from.as_str()) | col("path").starts_with(format!("{from}/")))
            .pluck("path")
            .await?;
        let entries: Vec<(String, String)> = table(ENTRIES)
            .select(["id", "folder"])
            .filter(col("folder").eq(from.as_str()) | col("folder").starts_with(format!("{from}/")))
            .get()
            .await?;
        let mut moves = Vec::new();
        for path in &folders {
            let old = FolderPath::parse(path)?;
            moves.push((path.clone(), old.rebase(&from, &target)?));
        }
        let mut entry_moves = Vec::new();
        for (id, folder) in &entries {
            let old = FolderPath::parse(folder)?;
            entry_moves.push((id.clone(), old.rebase(&from, &target)?));
        }

        crate::tables::transaction(async || {
            for (old, new) in &moves {
                table(FOLDERS)
                    .filter(col("path").eq(old.as_str()))
                    .update(values! {
                        path: new.as_str(),
                        parent: new.parent().unwrap_or_default().as_str(),
                        name: new.name(),
                    })
                    .await?;
            }
            for (id, folder) in &entry_moves {
                table(ENTRIES)
                    .filter(col("id").eq(id.as_str()))
                    .update(values! { folder: folder.as_str(), updated_at: Timestamp::now() })
                    .await?;
            }
            Ok(())
        })
        .await?;
        self.path = target;
        Ok(())
    }

    /// Moving `source` here would put its entries under this folder's rules: check them.
    async fn check_moving_contents(&self, source: &FolderPath) -> Result<()> {
        let rules = self.rules().await?;
        if rules == Rules::default() {
            return Ok(());
        }
        let inside =
            entry::query(col("folder").eq(source.as_str()) | col("folder").starts_with(format!("{source}/"))).await?;
        for entry in inside {
            rules
                .allows(entry.kind, &entry.source, entry.size())
                .map_err(|reason| Error::Rejected(format!("`{}`: {reason}", entry.name)))?;
        }
        Ok(())
    }

    /// Deletes this dynamic folder and everything inside it. For a fixed folder or a model's
    /// folder, use [`clear`](Self::clear).
    pub async fn delete(self) -> Result<()> {
        if registry().await?.fixed(&self.path).is_some() {
            return Err(Error::FixedFolder(self.path.to_string()));
        }
        self.clear_recursive().await?;
        table(FOLDERS)
            .filter(col("path").eq(self.path.as_str()) | col("path").starts_with(format!("{}/", self.path)))
            .delete()
            .await?;
        Ok(())
    }

    /// Deletes the entries in this folder, but not its folders.
    pub async fn clear(&self) -> Result<()> {
        for entry in self.entries().await? {
            entry.delete().await?;
        }
        Ok(())
    }

    /// Deletes every entry in this folder and inside it, and its dynamic folders, such as when the
    /// model it belongs to is deleted.
    pub async fn clear_recursive(&self) -> Result<()> {
        let prefix = format!("{}/", self.path);
        let inside = if self.path.is_root() {
            entry::query(laravel::db::all(Vec::<laravel::db::Condition>::new())).await?
        } else {
            entry::query(col("folder").eq(self.path.as_str()) | col("folder").starts_with(prefix.as_str())).await?
        };
        for entry in inside {
            entry.delete().await?;
        }
        if !self.path.is_root() {
            table(FOLDERS)
                .filter(col("path").starts_with(prefix.as_str()))
                .delete()
                .await?;
        }
        Ok(())
    }

    /// Adds `contents` at the end of the folder, if its rules accept it.
    pub async fn add(&self, contents: Contents<'_>) -> Result<Added> {
        let registry = registry().await?;
        let rules = self.rules().await?;
        let (new, replaced) = match contents {
            Contents::Upload(upload) => {
                let file = NewFile::of_upload(upload);
                rules
                    .allows(file.kind, "disk", Some(file.size))
                    .map_err(Error::Rejected)?;
                let stored = StoredFile::store_upload(upload, &file).await?;
                (self.file_entry(stored).await?, rules.single)
            }
            Contents::Bytes { name, bytes } => {
                let file = NewFile::of_bytes(&name, &bytes);
                rules
                    .allows(file.kind, "disk", Some(file.size))
                    .map_err(Error::Rejected)?;
                let stored = StoredFile::store_bytes(bytes, &file).await?;
                (self.file_entry(stored).await?, rules.single)
            }
            Contents::Url { url, name } => {
                let (source, id) = registry.source_for_url(&url)?;
                let source = source.clone();
                rules
                    .allows(source.kind(&id), source.name(), None)
                    .map_err(Error::Rejected)?;
                (self.external_entry(&*source, id, name).await?, rules.single)
            }
            Contents::External { source, id, name } => {
                let source = registry.source(&source)?.clone();
                if !source.is_valid_id(&id) {
                    return Err(Error::Rejected(format!("`{id}` isn't an ID of {}", source.name())));
                }
                rules
                    .allows(source.kind(&id), source.name(), None)
                    .map_err(Error::Rejected)?;
                (self.external_entry(&*source, id, name).await?, rules.single)
            }
            Contents::Record { kind, key } => {
                rules.allows(Kind::Record, "record", None).map_err(Error::Rejected)?;
                let record = registry
                    .record_type(&kind)
                    .ok_or_else(|| Error::UnknownSource(format!("record:{kind}")))?;
                let info = (record.find)(key.clone())
                    .await?
                    .ok_or_else(|| Error::Rejected(format!("no {kind} `{key}`")))?;
                let metadata = json!({ "info": { "title": info.title, "url": info.url } });
                let entry = insert_entry(NewEntry {
                    folder: self.path.clone(),
                    name: crate::file::title_name(&info.title),
                    kind: Kind::Record,
                    source: "record".to_owned(),
                    file_id: None,
                    external_id: None,
                    record_type: Some(kind),
                    record_key: Some(key),
                    metadata,
                })
                .await?;
                (entry, rules.single)
            }
        };
        let replaced = if replaced {
            self.drop_others(&new.id).await?
        } else {
            Vec::new()
        };
        Ok(Added { entry: new, replaced })
    }

    /// Adds an upload.
    pub async fn add_upload(&self, upload: &UploadedFile) -> Result<Entry> {
        Ok(self.add(Contents::Upload(upload)).await?.entry)
    }

    /// Adds `bytes` as the file `name`.
    pub async fn add_bytes(&self, name: &str, bytes: impl Into<Vec<u8>>) -> Result<Entry> {
        Ok(self
            .add(Contents::Bytes {
                name: name.to_owned(),
                bytes: bytes.into(),
            })
            .await?
            .entry)
    }

    /// Adds a URL or URI that a registered source recognizes, such as a YouTube link or a
    /// `spotify:` URI.
    pub async fn add_url(&self, url: &str) -> Result<Entry> {
        Ok(self
            .add(Contents::Url {
                url: url.to_owned(),
                name: None,
            })
            .await?
            .entry)
    }

    /// Adds the item `id` of the source `S`, such as `add_external::<YouTube>("dQw4w9WgXcQ")`.
    pub async fn add_external<S: Source>(&self, id: &str) -> Result<Entry> {
        Ok(self
            .add(Contents::External {
                source: S::NAME.to_owned(),
                id: id.to_owned(),
                name: None,
            })
            .await?
            .entry)
    }

    /// Places `model` in this folder. Register its type with
    /// [`CabinetServiceProvider::record`](crate::CabinetServiceProvider::record).
    pub async fn add_record<M: crate::Placeable>(&self, model: &M) -> Result<Entry> {
        Ok(self
            .add(Contents::Record {
                kind: M::TYPE.to_owned(),
                key: model.record_key(),
            })
            .await?
            .entry)
    }

    async fn file_entry(&self, mut stored: StoredFile) -> Result<Entry> {
        if stored.kind == Kind::Image
            && let Some(metadata) = image_metadata(&stored).await
        {
            stored.set_metadata(metadata).await?;
        }
        let name = stored.name.clone();
        let kind = stored.kind;
        let result = insert_entry(NewEntry {
            folder: self.path.clone(),
            name,
            kind,
            source: "disk".to_owned(),
            file_id: Some(stored.id.clone()),
            external_id: None,
            record_type: None,
            record_key: None,
            metadata: json!({}),
        })
        .await;
        match result {
            Ok(mut entry) => {
                entry.file = Some(stored);
                Ok(entry)
            }
            Err(error) => {
                stored.delete().await?;
                Err(error)
            }
        }
    }

    async fn external_entry(
        &self,
        source: &dyn crate::sources::DynSource,
        id: String,
        name: Option<String>,
    ) -> Result<Entry> {
        let info = match source.resolve(&id).await {
            Ok(info) => info,
            Err(error) => {
                tracing::warn!(source = source.name(), %id, error = %error, "cabinet: couldn't resolve an item");
                crate::sources::ExternalInfo::default()
            }
        };
        let name = name
            .or_else(|| info.title.clone())
            .map_or_else(|| id.clone(), |name| crate::file::title_name(&name));
        insert_entry(NewEntry {
            folder: self.path.clone(),
            name,
            kind: source.kind(&id),
            source: source.name().to_owned(),
            file_id: None,
            external_id: Some(id),
            record_type: None,
            record_key: None,
            metadata: json!({ "info": info }),
        })
        .await
    }

    async fn drop_others(&self, keep: &str) -> Result<Vec<String>> {
        let mut dropped = Vec::new();
        for entry in self.entries().await? {
            if entry.id != keep {
                dropped.push(entry.id.clone());
                entry.delete().await?;
            }
        }
        Ok(dropped)
    }
}

/// The folder of the model `M` whose key is `key`, such as a contact's.
pub fn of<M: HasFolder>(key: &str) -> Folder {
    Folder::at(crate::folders::model_path::<M>(key))
}

pub(crate) struct NewEntry {
    pub(crate) folder: FolderPath,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) source: String,
    pub(crate) file_id: Option<String>,
    pub(crate) external_id: Option<String>,
    pub(crate) record_type: Option<String>,
    pub(crate) record_key: Option<String>,
    pub(crate) metadata: Value,
}

pub(crate) async fn insert_entry(new: NewEntry) -> Result<Entry> {
    let name = if crate::path::check_name(&new.name).is_ok() {
        new.name.trim().to_owned()
    } else {
        crate::file::clean_file_name(&new.name)
    };
    index(&new.folder).await?;
    let id = laravel::str::ulid().to_string().to_ascii_lowercase();
    let position = next_position(&new.folder).await?;
    let now = Timestamp::now();
    table(ENTRIES)
        .insert(values! {
            id: &id,
            folder: new.folder.as_str(),
            name: &name,
            kind: new.kind.as_str(),
            source: &new.source,
            file_id: new.file_id.as_deref(),
            external_id: new.external_id.as_deref(),
            record_type: new.record_type.as_deref(),
            record_key: new.record_key.as_deref(),
            metadata: &new.metadata,
            position: position,
            created_at: now,
            updated_at: now,
        })
        .await?;
    let target = match (new.file_id, new.external_id, new.record_type, new.record_key) {
        (Some(file), _, _, _) => entry_target_file(file),
        (_, _, Some(kind), Some(key)) => crate::EntryTarget::Record { kind, key },
        (_, external, _, _) => crate::EntryTarget::External(external.unwrap_or_default()),
    };
    Ok(Entry {
        id,
        folder: new.folder,
        name,
        kind: new.kind,
        source: new.source,
        target,
        metadata: new.metadata,
        position,
        created_at: now,
        file: None,
    })
}

fn entry_target_file(id: String) -> crate::EntryTarget {
    crate::EntryTarget::File(id)
}

pub(crate) async fn next_position(folder: &FolderPath) -> Result<i64> {
    let max: Option<i64> = table(ENTRIES)
        .filter(col("folder").eq(folder.as_str()))
        .max("position")
        .await?;
    Ok(max.map_or(0, |max| max + 1))
}

/// Whether a dynamic folder is stored at `path`.
pub(crate) async fn exists(path: &FolderPath) -> Result<bool> {
    Ok(table(FOLDERS).filter(col("path").eq(path.as_str())).exists().await?)
}

/// Stores `path` and the folders above it that code doesn't declare, so the browser lists them.
pub(crate) async fn index(path: &FolderPath) -> Result<()> {
    let registry = registry().await?;
    let rows: Vec<_> = path
        .ancestors()
        .into_iter()
        .filter(|ancestor| registry.fixed(ancestor).is_none())
        .map(|ancestor| {
            values! {
                path: ancestor.as_str(),
                parent: ancestor.parent().unwrap_or_default().as_str(),
                name: ancestor.name(),
                created_at: Timestamp::now(),
            }
        })
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    table(FOLDERS).insert_or_ignore(rows).await?;
    Ok(())
}

/// The size of an image, when the app can read it.
#[cfg_attr(
    not(feature = "native"),
    expect(clippy::unused_async, reason = "reads the image with `native`")
)]
async fn image_metadata(file: &StoredFile) -> Option<Value> {
    #[cfg(feature = "native")]
    {
        let bytes = file.bytes(64 * 1024 * 1024).await.ok()?;
        let (width, height) = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?;
        Some(json!({ "width": width, "height": height }))
    }
    #[cfg(not(feature = "native"))]
    {
        let _ = file;
        None
    }
}

impl Fixed {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Structure => "structure",
            Self::Model { .. } => "model",
            Self::Folder { .. } => "fixed",
        }
    }
}

//! Folders: listing them, adding to them, and creating, renaming, moving, and deleting them.

use laravel::db::{col, values};
use laravel::http::UploadedFile;
use serde_json::{Value, json};

use crate::connection::Connection;
use crate::entry::{self, Entry, RecordRef};
use crate::events::{self, Added, Adding, FolderCreated, FolderDeleted, FolderUpdated};
use crate::file::{Added as AddedEntry, Contents, LayoutEntry, NewFile, StoredFile};
use crate::registry::{Registry, registry};
use crate::sources::{DynSource, ExternalInfo, Source};
use crate::tables::{ENTRIES, FOLDERS, now, path_starts_with, table, timestamp};
use crate::{Candidate, Error, FolderPath, HasFolder, Kind, Listing, Result, Rules, Variants};

/// A folder, by path. Making one is free: nothing is stored until something is added to it, or
/// it is [created](Folder::create) as an empty user folder.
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
        crate::listing::list(&self.path, None, None).await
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
    /// the rules of the user folders in between.
    pub async fn rules(&self) -> Result<Rules> {
        let registry = registry().await?;
        self.rules_with(&registry).await
    }

    pub(crate) async fn rules_with(&self, registry: &Registry) -> Result<Rules> {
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

    /// Refuses a path inside a connection's mount: mounts are read-only in this version.
    async fn refuse(path: &FolderPath) -> Result<()> {
        if Connection::of_mount(path).await?.is_some() {
            return Err(Error::Rejected("mounts are read-only".to_owned()));
        }
        Ok(())
    }

    /// Whether this folder's rules accept an entry of `kind` from `source`, of `size` bytes if a
    /// file. The folder's own validator, if any, runs only when something is added.
    pub async fn check(&self, kind: Kind, source: &str, size: Option<u64>) -> Result<()> {
        self.rules().await?.allows(kind, source, size).map_err(Error::Rejected)
    }

    /// Checks the rules and the validator of the nearest fixed folder for `candidate`, and
    /// returns the rules.
    pub(crate) async fn accept(&self, registry: &Registry, candidate: &Candidate<'_>) -> Result<Rules> {
        self.path.writable()?;
        let rules = self.rules_with(registry).await?;
        rules
            .allows(candidate.kind, candidate.source, candidate.size)
            .map_err(Error::Rejected)?;
        if let Some(validate) = registry.nearest_fixed(&self.path).and_then(|folder| folder.validate) {
            validate(candidate).map_err(Error::Rejected)?;
        }
        Ok(rules)
    }

    /// Whether code declares this folder, so users can't rename, move, or delete it.
    pub async fn is_fixed(&self) -> Result<bool> {
        Ok(registry().await?.fixed(&self.path).is_some())
    }

    /// Creates the empty user folder `name` inside this one, and returns it.
    pub async fn create(&self, name: &str) -> Result<Self> {
        self.create_with(name, None).await
    }

    /// Creates the user folder `name` with rules of its own, which narrow the rules it inherits.
    pub async fn create_with(&self, name: &str, rules: Option<Rules>) -> Result<Self> {
        let name = crate::path::check_folder_name(name)?;
        self.path.writable()?;
        let path = self.path.join(&name)?;
        Folder::refuse(&path).await?;
        let registry = registry().await?;
        if registry.fixed(&path).is_some() || exists(&path).await? {
            return Err(Error::Conflict(format!("a folder `{path}` already exists")));
        }
        index(&registry, &self.path).await?;
        let rules = rules.map(serde_json::to_value).transpose()?;
        let now = now();
        table(FOLDERS)
            .insert(values! {
                path: path.as_str(),
                parent: self.path.as_str(),
                name: &name,
                rules: rules,
                created_at: now,
                updated_at: now,
            })
            .await?;
        events::dispatch(FolderCreated { path: path.clone() }).await;
        Ok(Self::at(path))
    }

    /// Renames this user folder. Everything inside moves with it.
    pub async fn rename(&mut self, name: &str) -> Result<()> {
        let name = crate::path::check_folder_name(name)?;
        let parent = self.path.parent().unwrap_or_default();
        let target = parent.join(&name)?;
        self.relocate(target).await
    }

    /// Moves this user folder into `parent`. Everything inside moves with it.
    pub async fn move_to(&mut self, parent: &FolderPath) -> Result<()> {
        let target = parent.join(self.path.name())?;
        self.relocate(target).await
    }

    async fn relocate(&mut self, target: FolderPath) -> Result<()> {
        if target == self.path {
            return Ok(());
        }
        target.writable()?;
        Folder::refuse(&target).await?;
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
        Folder::at(parent.clone())
            .check_moving_contents(&registry, &self.path)
            .await?;
        index(&registry, &parent).await?;

        let from = self.path.clone();
        let folders: Vec<String> = table(FOLDERS)
            .filter(col("path").eq(from.as_str()) | path_starts_with(&format!("{from}/")))
            .pluck("path")
            .await?;
        let entries: Vec<(String, String)> = table(ENTRIES)
            .select(["id", "folder"])
            .filter(entry::inside(&from))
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

        let now = now();
        crate::tables::transaction(async || {
            for (old, new) in &moves {
                table(FOLDERS)
                    .filter(col("path").eq(old.as_str()))
                    .update(values! {
                        path: new.as_str(),
                        parent: new.parent().unwrap_or_default().as_str(),
                        name: new.name(),
                        updated_at: now,
                    })
                    .await?;
            }
            for (id, folder) in &entry_moves {
                table(ENTRIES)
                    .filter(col("id").eq(id.as_str()))
                    .update(values! { folder: folder.as_str(), updated_at: now })
                    .await?;
            }
            Ok(())
        })
        .await?;
        self.path = target;
        events::dispatch(FolderUpdated {
            from,
            path: self.path.clone(),
        })
        .await;
        Ok(())
    }

    /// Moving `source` here would put its entries under this folder's rules: check them.
    async fn check_moving_contents(&self, registry: &Registry, source: &FolderPath) -> Result<()> {
        let validates = registry
            .nearest_fixed(&self.path)
            .is_some_and(|folder| folder.validate.is_some());
        if self.rules_with(registry).await? == Rules::default() && !validates {
            return Ok(());
        }
        for entry in entry::query(entry::inside(source)).await? {
            self.accept(registry, &entry.candidate(&self.path, &entry.name))
                .await
                .map_err(|error| match error {
                    Error::Rejected(reason) => Error::Rejected(format!("`{}`: {reason}", entry.name)),
                    other => other,
                })?;
        }
        Ok(())
    }

    /// Deletes this user folder and everything inside it. For a fixed folder or a model's
    /// folder, use [`clear`](Self::clear).
    pub async fn delete(self) -> Result<()> {
        if registry().await?.fixed(&self.path).is_some() {
            return Err(Error::FixedFolder(self.path.to_string()));
        }
        Folder::refuse(&self.path).await?;
        self.clear_recursive().await?;
        table(FOLDERS)
            .filter(col("path").eq(self.path.as_str()) | path_starts_with(&format!("{}/", self.path)))
            .delete()
            .await?;
        events::dispatch(FolderDeleted { path: self.path }).await;
        Ok(())
    }

    /// Deletes the entries in this folder, but not its folders.
    pub async fn clear(&self) -> Result<()> {
        delete_all(self.entries().await?).await
    }

    /// Deletes every entry in this folder and inside it, and its user folders, such as when the
    /// model it belongs to is deleted. Nothing is deleted when one of the entries is used in a
    /// role that restricts deletion.
    pub async fn clear_recursive(&self) -> Result<()> {
        delete_all(entry::query(entry::inside(&self.path)).await?).await?;
        if !self.path.is_root() {
            table(FOLDERS)
                .filter(path_starts_with(&format!("{}/", self.path)))
                .delete()
                .await?;
        }
        Ok(())
    }

    /// Adds `contents` at the end of the folder, after the `before_adding` hooks, if the folder's
    /// rules accept it.
    pub async fn add(&self, contents: Contents<'_>) -> Result<AddedEntry> {
        let registry = registry().await?;
        self.path.writable()?;
        Folder::refuse(&self.path).await?;
        let prepared = Prepared::of(&registry, contents).await?;
        let adding = registry
            .hooks
            .adding(Adding {
                folder: self.path.clone(),
                name: prepared.name.clone(),
                kind: prepared.kind,
                source: prepared.source.clone(),
                size: prepared.file.as_ref().map(|file| file.new.size),
                mime: prepared.file.as_ref().map(|file| file.new.mime.clone()),
                app: None,
            })
            .await?;
        let target = Folder::at(adding.folder.clone());
        let name = entry_name(&adding.name);
        let candidate = Candidate {
            folder: &adding.folder,
            name: &name,
            kind: prepared.kind,
            source: &prepared.source,
            size: adding.size,
            mime: adding.mime.as_deref(),
        };
        let rules = target.accept(&registry, &candidate).await?;
        let others = if rules.single {
            let others = target.entries().await?;
            crate::references::check_restrict(&registry, &others).await?;
            others
        } else {
            Vec::new()
        };

        let id = crate::tables::new_id();
        let mut metadata = prepared.metadata;
        if let (Some(app), Some(object)) = (adding.app, metadata.as_object_mut()) {
            object.insert("app".to_owned(), app);
        }
        let file = match prepared.file {
            Some(pending) => {
                let layout = LayoutEntry {
                    id: &id,
                    folder: &adding.folder,
                    name: &name,
                    kind: prepared.kind,
                };
                let stored = pending.store(&registry, &target, &layout).await?;
                if prepared.kind == Kind::Image
                    && let Some(size) = image_size(&stored).await
                    && let Some(object) = metadata.as_object_mut()
                {
                    object.extend(size);
                }
                Some(stored)
            }
            None => None,
        };
        let result = insert_entry(
            &registry,
            NewEntry {
                id: Some(id.clone()),
                folder: adding.folder.clone(),
                name,
                kind: prepared.kind,
                source: prepared.source,
                file: file.clone(),
                external_id: prepared.external_id,
                record: prepared.record,
                metadata,
            },
        )
        .await;
        let entry = match result {
            Ok(entry) => entry,
            Err(error) => {
                if let Some(file) = &file {
                    file.delete(&id).await.ok();
                }
                return Err(error);
            }
        };
        let mut replaced = Vec::new();
        for other in others {
            replaced.push(other.id.clone());
            other.delete_now().await?;
        }
        events::dispatch(Added { entry: entry.clone() }).await;
        Ok(AddedEntry { entry, replaced })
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

    /// Uses the remote file `item` of `connection` as an entry in this folder: section 9.4.
    /// An entry that already exists for the item is used as it is, and the copy of its bytes is
    /// queued.
    pub async fn use_remote(&self, connection: &Connection, item: &str) -> Result<Entry> {
        crate::remote::use_remote(self, connection, item).await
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
}

/// What to add, before the hooks and the rules.
struct Prepared<'a> {
    name: String,
    kind: Kind,
    source: String,
    file: Option<PendingFile<'a>>,
    external_id: Option<String>,
    record: Option<RecordRef>,
    metadata: Value,
}

/// A file to store once the rules accept it.
struct PendingFile<'a> {
    new: NewFile,
    bytes: PendingBytes<'a>,
}

enum PendingBytes<'a> {
    Upload(&'a UploadedFile),
    Bytes(Vec<u8>),
}

impl<'a> Prepared<'a> {
    async fn of(registry: &Registry, contents: Contents<'a>) -> Result<Self> {
        match contents {
            Contents::Upload(upload) => {
                let new = NewFile::of_upload(registry, upload).await?;
                Ok(Self::file(new, PendingBytes::Upload(upload)))
            }
            Contents::Bytes { name, bytes } => {
                let new = NewFile::of_bytes(registry, &name, &bytes);
                Ok(Self::file(new, PendingBytes::Bytes(bytes)))
            }
            Contents::Url { url, name } => {
                let (source, id) = registry.source_for_url(&url)?;
                Ok(Self::external(&**source, id, name).await)
            }
            Contents::External { source, id, name } => {
                let source = registry.source(&source)?;
                if !source.is_valid_id(&id) {
                    return Err(Error::Rejected(format!("`{id}` isn't an ID of {}", source.name())));
                }
                Ok(Self::external(&**source, id, name).await)
            }
            Contents::Record { kind, key } => {
                if registry.record_type(&kind).is_none() {
                    return Err(Error::UnknownSource(format!("record:{kind}")));
                }
                let info = registry
                    .record(&kind, &key)
                    .await?
                    .ok_or_else(|| Error::Rejected(format!("no {kind} `{key}`")))?;
                Ok(Self {
                    name: crate::file::title_name(&info.title),
                    kind: Kind::Record,
                    source: "record".to_owned(),
                    file: None,
                    external_id: None,
                    record: Some(RecordRef { record_type: kind, key }),
                    metadata: json!({ "info": { "title": info.title, "url": info.url } }),
                })
            }
        }
    }

    fn file(new: NewFile, bytes: PendingBytes<'a>) -> Self {
        Self {
            name: new.name.clone(),
            kind: new.kind,
            source: "disk".to_owned(),
            file: Some(PendingFile { new, bytes }),
            external_id: None,
            record: None,
            metadata: json!({}),
        }
    }

    async fn external(source: &dyn DynSource, id: String, name: Option<String>) -> Self {
        let info = match source.resolve(&id).await {
            Ok(info) => info,
            Err(error) => {
                tracing::warn!(source = source.name(), %id, error = %error, "cabinet: couldn't resolve an item");
                ExternalInfo::default()
            }
        };
        let name = name
            .or_else(|| info.title.clone())
            .map_or_else(|| id.clone(), |name| crate::file::title_name(&name));
        Self {
            name,
            kind: source.kind(&id),
            source: source.name().to_owned(),
            file: None,
            external_id: Some(id),
            record: None,
            metadata: json!({ "info": info }),
        }
    }
}

impl PendingFile<'_> {
    async fn store(self, registry: &Registry, folder: &Folder, layout: &LayoutEntry<'_>) -> Result<StoredFile> {
        let disk = registry.nearest_fixed(&folder.path).and_then(|fixed| fixed.disk);
        let location = crate::tables::location(disk)?;
        match self.bytes {
            PendingBytes::Upload(upload) => {
                StoredFile::store_upload(registry, &location, layout, upload, &self.new).await
            }
            PendingBytes::Bytes(bytes) => StoredFile::store_bytes(registry, &location, layout, bytes, &self.new).await,
        }
    }
}

/// Deletes entries, after checking that no role restricts it for any of them.
pub(crate) async fn delete_all(entries: Vec<Entry>) -> Result<()> {
    let registry = registry().await?;
    crate::references::check_restrict(&registry, &entries).await?;
    for entry in &entries {
        registry.hooks.deleting(entry).await?;
    }
    for entry in entries {
        entry.delete_now().await?;
    }
    Ok(())
}

/// The folder of the model `M` whose key is `key`, such as a contact's.
pub fn of<M: HasFolder>(key: &str) -> Folder {
    Folder::at(crate::folders::model_path::<M>(key))
}

pub(crate) struct NewEntry {
    pub(crate) id: Option<String>,
    pub(crate) folder: FolderPath,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) source: String,
    pub(crate) file: Option<StoredFile>,
    pub(crate) external_id: Option<String>,
    pub(crate) record: Option<RecordRef>,
    pub(crate) metadata: Value,
}

/// A valid entry name for `name`: as given when it is valid, else cleaned like a file name.
pub(crate) fn entry_name(name: &str) -> String {
    if crate::path::check_name(name).is_ok() {
        name.trim().to_owned()
    } else {
        crate::file::clean_file_name(name)
    }
}

pub(crate) async fn insert_entry(registry: &Registry, new: NewEntry) -> Result<Entry> {
    let name = entry_name(&new.name);
    index(registry, &new.folder).await?;
    let id = new.id.unwrap_or_else(crate::tables::new_id);
    let position = next_position(&new.folder).await?;
    let now = now();
    let file = new.file.as_ref();
    let variants = match file {
        Some(file) if !file.variants.is_empty() => Some(serde_json::to_value(&file.variants)?),
        _ => None,
    };
    table(ENTRIES)
        .insert(values! {
            id: &id,
            folder: new.folder.as_str(),
            name: &name,
            kind: new.kind.as_str(),
            source: &new.source,
            position: position,
            disk: file.map(|file| file.disk.as_str()),
            path: file.map(|file| file.path.as_str()),
            mime: file.map(|file| file.mime.as_str()),
            size: file.map(|file| i64::try_from(file.size).unwrap_or(i64::MAX)),
            checksum: file.map(|file| file.checksum.as_str()),
            variants: variants,
            external_id: new.external_id.as_deref(),
            record_type: new.record.as_ref().map(|record| record.record_type.as_str()),
            record_key: new.record.as_ref().map(|record| record.key.as_str()),
            metadata: &new.metadata,
            created_at: now,
            updated_at: now,
        })
        .await?;
    Ok(Entry {
        id,
        folder: new.folder,
        name,
        kind: new.kind,
        source: new.source,
        position,
        file: new.file,
        external_id: new.external_id,
        record: new.record,
        remote: None,
        metadata: new.metadata,
        created_at: timestamp(now),
        updated_at: timestamp(now),
    })
}

pub(crate) async fn next_position(folder: &FolderPath) -> Result<i64> {
    let max: Option<i64> = table(ENTRIES)
        .filter(col("folder").eq(folder.as_str()))
        .max("position")
        .await?;
    Ok(max.map_or(0, |max| max + 1))
}

/// Whether a user folder is stored at `path`.
pub(crate) async fn exists(path: &FolderPath) -> Result<bool> {
    Ok(table(FOLDERS).filter(col("path").eq(path.as_str())).exists().await?)
}

/// Stores `path` and the folders above it that code doesn't declare, so the browser lists them.
pub(crate) async fn index(registry: &Registry, path: &FolderPath) -> Result<()> {
    let now = now();
    let rows: Vec<_> = path
        .ancestors()
        .into_iter()
        .filter(|ancestor| registry.fixed(ancestor).is_none())
        .map(|ancestor| {
            values! {
                path: ancestor.as_str(),
                parent: ancestor.parent().unwrap_or_default().as_str(),
                name: ancestor.name(),
                created_at: now,
                updated_at: now,
            }
        })
        .collect();
    if rows.is_empty() {
        return Ok(());
    }
    table(FOLDERS).insert_or_ignore(rows).await?;
    Ok(())
}

/// The width and height of an image, when the app can read it.
#[cfg_attr(
    not(feature = "native"),
    expect(clippy::unused_async, reason = "reads the image with `native`")
)]
async fn image_size(file: &StoredFile) -> Option<serde_json::Map<String, Value>> {
    #[cfg(feature = "native")]
    {
        let bytes = file.bytes(64 * 1024 * 1024).await.ok()?;
        let (width, height) = image::ImageReader::new(std::io::Cursor::new(bytes))
            .with_guessed_format()
            .ok()?
            .into_dimensions()
            .ok()?;
        let mut size = serde_json::Map::new();
        size.insert("width".to_owned(), width.into());
        size.insert("height".to_owned(), height.into());
        Some(size)
    }
    #[cfg(not(feature = "native"))]
    {
        let _ = file;
        None
    }
}

impl crate::registry::Fixed {
    pub(crate) fn kind(&self) -> &'static str {
        match self {
            Self::Structure => "structure",
            Self::Model { .. } => "model",
            Self::Folder { .. } => "fixed",
        }
    }
}

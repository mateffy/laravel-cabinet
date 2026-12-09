use std::collections::BTreeMap;

use laravel::db::{self, Condition, col, values};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::events::{self, Deleted, Duplicated, Updated, Updating};
use crate::file::{LayoutEntry, StoredFile};
use crate::folder::{Folder, NewEntry};
use crate::references::{self, Reference};
use crate::registry::{Registry, registry};
use crate::sources::ExternalInfo;
use crate::tables::{ENTRIES, now, table, timestamp};
use crate::transform::Original;
use crate::{CabinetConfig, Candidate, Error, FolderPath, Kind, Result, Timestamp, Variants};

/// One item in one folder: a stored file, an item of a source, a remote file, or a model of the
/// app. An entry has exactly one home folder, and owns its bytes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// Its ID, a ULID in lowercase.
    pub id: String,
    /// Its home folder.
    pub folder: FolderPath,
    /// The name the browser shows.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// Its source: `disk`, `record`, a source name such as `youtube`, or a connector name.
    pub source: String,
    /// Its place in the folder's order.
    pub position: i64,
    /// Its bytes, for an entry that has them.
    pub file: Option<StoredFile>,
    /// The item's ID in its source, or the remote item's ID.
    pub external_id: Option<String>,
    /// The model, for a record.
    pub record: Option<RecordRef>,
    /// The sync state, for a remote entry.
    pub remote: Option<Remote>,
    /// What its source found (`info`), an image's `width` and `height`, and the app's own `app`.
    pub metadata: Value,
    /// When it was added.
    pub created_at: Timestamp,
    /// When it last changed.
    pub updated_at: Timestamp,
}

/// The model of a record entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordRef {
    /// The record type, as registered, such as `contract`.
    pub record_type: String,
    /// The model's key.
    pub key: String,
}

/// The sync state of a remote entry: a file of a connection.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Remote {
    /// The connection's ID.
    pub connection_id: String,
    /// The remote version, such as an etag.
    pub version: Option<String>,
    /// `pending`, `ready`, `missing`, or `failed`.
    pub state: Option<String>,
    /// When cabinet last copied the bytes.
    pub synced_at: Option<Timestamp>,
    /// The entry's own sync policy, or `None` for the connection's.
    pub policy: Option<Value>,
}

/// How to show an entry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(export, tag = "type", rename_all = "snake_case")
)]
pub enum Preview {
    /// An image.
    Image {
        /// Its URL.
        url: String,
    },
    /// A video file.
    Video {
        /// Its URL.
        url: String,
        /// Its MIME type.
        mime: String,
    },
    /// An audio file.
    Audio {
        /// Its URL.
        url: String,
        /// Its MIME type.
        mime: String,
    },
    /// A PDF.
    Pdf {
        /// Its URL.
        url: String,
    },
    /// An embed from the entry's source, such as a YouTube player. Always an `https` URL from the
    /// source's own template.
    Embed {
        /// The embed's URL.
        url: String,
        /// Width divided by height, if known.
        aspect: Option<f64>,
    },
    /// A link to open.
    Link {
        /// The URL or URI.
        url: String,
    },
    /// Nothing to show but the entry's icon.
    None,
}

#[derive(db::FromRow)]
pub(crate) struct EntryRow {
    id: String,
    folder: String,
    name: String,
    kind: String,
    source: String,
    position: i64,
    disk: Option<String>,
    path: Option<String>,
    mime: Option<String>,
    size: Option<i64>,
    checksum: Option<String>,
    variants: Option<Value>,
    external_id: Option<String>,
    connection_id: Option<String>,
    version: Option<String>,
    sync_state: Option<String>,
    synced_at: Option<i64>,
    policy: Option<Value>,
    record_type: Option<String>,
    record_key: Option<String>,
    metadata: Value,
    created_at: i64,
    updated_at: i64,
}

pub(crate) const COLUMNS: [&str; 23] = [
    "id",
    "folder",
    "name",
    "kind",
    "source",
    "position",
    "disk",
    "path",
    "mime",
    "size",
    "checksum",
    "variants",
    "external_id",
    "connection_id",
    "version",
    "sync_state",
    "synced_at",
    "policy",
    "record_type",
    "record_key",
    "metadata",
    "created_at",
    "updated_at",
];

impl From<EntryRow> for Entry {
    fn from(row: EntryRow) -> Self {
        let file = match (row.disk, row.path) {
            (Some(disk), Some(path)) => Some(StoredFile {
                disk,
                path,
                mime: row.mime.unwrap_or_else(|| "application/octet-stream".to_owned()),
                size: row.size.and_then(|size| u64::try_from(size).ok()).unwrap_or(0),
                checksum: row.checksum.unwrap_or_default(),
                variants: row
                    .variants
                    .and_then(|variants| serde_json::from_value(variants).ok())
                    .unwrap_or_default(),
            }),
            _ => None,
        };
        let record = match (row.record_type, row.record_key) {
            (Some(record_type), Some(key)) => Some(RecordRef { record_type, key }),
            _ => None,
        };
        let remote = row.connection_id.map(|connection_id| Remote {
            connection_id,
            version: row.version,
            state: row.sync_state,
            synced_at: row.synced_at.map(timestamp),
            policy: row.policy,
        });
        Self {
            id: row.id,
            folder: FolderPath::parse(&row.folder).unwrap_or_default(),
            name: row.name,
            kind: row.kind.parse().unwrap_or(Kind::Other),
            source: row.source,
            position: row.position,
            file,
            external_id: row.external_id,
            record,
            remote,
            metadata: if row.metadata.is_object() {
                row.metadata
            } else {
                Value::Object(Map::new())
            },
            created_at: timestamp(row.created_at),
            updated_at: timestamp(row.updated_at),
        }
    }
}

pub(crate) async fn query(condition: Condition) -> Result<Vec<Entry>> {
    let rows: Vec<EntryRow> = table(ENTRIES)
        .select(COLUMNS)
        .filter(condition)
        .order_by("position")
        .order_by("name")
        .order_by("id")
        .get()
        .await?;
    Ok(rows.into_iter().map(Entry::from).collect())
}

/// The condition for the entries in `folder` and in every folder inside it.
pub(crate) fn inside(folder: &FolderPath) -> Condition {
    if folder.is_root() {
        return db::all(Vec::<Condition>::new());
    }
    col("folder").eq(folder.as_str()) | crate::tables::folder_starts_with(&format!("{folder}/"))
}

impl Entry {
    /// The entry with this ID.
    pub async fn find(id: &str) -> Result<Option<Self>> {
        Ok(query(col("id").eq(id)).await?.into_iter().next())
    }

    /// The entry with this ID, or [`Error::EntryNotFound`].
    pub async fn find_or_fail(id: &str) -> Result<Self> {
        Self::find(id).await?.ok_or_else(|| Error::EntryNotFound(id.to_owned()))
    }

    /// The entries with these IDs, in the order of `ids`. Unknown IDs are
    /// [`Error::EntryNotFound`].
    pub async fn find_many(ids: &[String]) -> Result<Vec<Self>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let found = query(col("id").is_in(ids)).await?;
        ids.iter()
            .map(|id| {
                found
                    .iter()
                    .find(|entry| &entry.id == id)
                    .cloned()
                    .ok_or_else(|| Error::EntryNotFound(id.clone()))
            })
            .collect()
    }

    /// The entries with these IDs that exist, in the order of `ids`.
    pub(crate) async fn find_existing(ids: &[String]) -> Result<Vec<Self>> {
        let found = query(col("id").is_in(ids)).await?;
        Ok(ids
            .iter()
            .filter_map(|id| found.iter().find(|entry| &entry.id == id).cloned())
            .collect())
    }

    /// The entries in `folder`, in order.
    pub async fn in_folder(folder: &FolderPath) -> Result<Vec<Self>> {
        query(col("folder").eq(folder.as_str())).await
    }

    /// Where the entry is used: the references of models to it.
    pub async fn references(&self) -> Result<Vec<Reference>> {
        references::of_entry(&self.id).await
    }

    /// What the entry's source found, such as a video's title and thumbnail.
    pub fn info(&self) -> ExternalInfo {
        serde_json::from_value(self.metadata.get("info").cloned().unwrap_or(Value::Null)).unwrap_or_default()
    }

    /// The size in bytes, for an entry with bytes.
    pub fn size(&self) -> Option<u64> {
        self.file.as_ref().map(|file| file.size)
    }

    /// The MIME type, for an entry with bytes.
    pub fn mime(&self) -> Option<&str> {
        self.file.as_ref().map(|file| file.mime.as_str())
    }

    /// The URL of the entry's contents: the file, the item's page, or the model's page.
    pub async fn url_original(&self) -> Result<Option<String>> {
        match &self.file {
            Some(file) => Ok(Some(file_url(self, file, Disposition::Inline).await?)),
            None => Ok(self.info().url),
        }
    }

    /// The URL of `variant` of the entry's image: its own for a file, of the thumbnail for an item
    /// with one. `None` for entries without an image.
    pub async fn url<V: Variants>(&self, variant: V) -> Result<Option<String>> {
        let registry = registry().await?;
        variant_url(&registry, self, variant.name()).await
    }

    /// A URL that downloads the file, for an entry with bytes.
    pub async fn download_url(&self) -> Result<Option<String>> {
        match &self.file {
            Some(file) => Ok(Some(file_url(self, file, Disposition::Download).await?)),
            None => Ok(None),
        }
    }

    /// How the browser shows the entry.
    pub async fn preview(&self) -> Result<Preview> {
        let registry = registry().await?;
        preview(&registry, self).await
    }

    /// The entry as the HTTP API returns it, with its URLs.
    pub async fn data(&self) -> Result<EntryData> {
        let registry = registry().await?;
        entry_data(&registry, self).await
    }

    /// Asks the entry's source again about the item, or updates the title and URL of a record.
    /// Returns whether anything was asked: files have nothing to refresh.
    pub async fn refresh(&mut self) -> Result<bool> {
        let registry = registry().await?;
        let info = match (&self.record, &self.external_id) {
            (Some(record), _) => match registry.record(&record.record_type, &record.key).await? {
                Some(found) => serde_json::json!({ "title": found.title, "url": found.url }),
                None => return Ok(false),
            },
            (None, Some(id)) if self.remote.is_none() => match registry.source(&self.source) {
                Ok(source) => serde_json::to_value(source.resolve(id).await?)?,
                Err(_) => return Ok(false),
            },
            _ => return Ok(false),
        };
        if let Some(metadata) = self.metadata.as_object_mut() {
            metadata.insert("info".to_owned(), info);
        }
        table(ENTRIES)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { metadata: &self.metadata, updated_at: now() })
            .await?;
        self.updated_at = timestamp(now());
        Ok(true)
    }

    /// Renames the entry. The name is one segment, without slashes.
    pub async fn rename(&mut self, name: &str) -> Result<()> {
        self.change(Some(name), None, None).await
    }

    /// Moves the entry to the end of `folder`, if that folder's rules accept it.
    pub async fn move_to(&mut self, folder: &FolderPath) -> Result<()> {
        self.change(None, Some(folder), None).await
    }

    /// Moves the entry to `position` in its folder, and shifts the others.
    pub async fn reposition(&mut self, position: i64) -> Result<()> {
        self.change(None, None, Some(position)).await
    }

    /// Renames, moves, and reorders the entry in one change, after the `before_updating` hooks:
    /// it moves first, then it takes the new name, then the new position.
    pub async fn change(
        &mut self,
        name: Option<&str>,
        folder: Option<&FolderPath>,
        position: Option<i64>,
    ) -> Result<()> {
        let name = match name {
            Some(name) => crate::path::check_name(name)?,
            None => self.name.clone(),
        };
        let registry = registry().await?;
        let updating = registry
            .hooks
            .updating(Updating {
                entry: self.clone(),
                name,
                folder: folder.unwrap_or(&self.folder).clone(),
                position,
            })
            .await?;
        let name = crate::path::check_name(&updating.name)?;
        if updating.folder != self.folder {
            let target = Folder::at(updating.folder.clone());
            target
                .accept(&registry, &self.candidate(&updating.folder, &name))
                .await?;
            let position = crate::folder::next_position(&updating.folder).await?;
            crate::folder::index(&registry, &updating.folder).await?;
            table(ENTRIES)
                .filter(col("id").eq(self.id.as_str()))
                .update(values! { folder: updating.folder.as_str(), position: position, updated_at: now() })
                .await?;
            self.folder = updating.folder;
            self.position = position;
        }
        if name != self.name {
            table(ENTRIES)
                .filter(col("id").eq(self.id.as_str()))
                .update(values! { name: &name, updated_at: now() })
                .await?;
            self.name = name;
        }
        if let Some(position) = updating.position {
            self.place_at(position).await?;
        }
        self.updated_at = timestamp(now());
        events::dispatch(Updated { entry: self.clone() }).await;
        Ok(())
    }

    async fn place_at(&mut self, position: i64) -> Result<()> {
        let mut entries = Self::in_folder(&self.folder).await?;
        entries.retain(|entry| entry.id != self.id);
        let index = usize::try_from(position.max(0)).unwrap_or(0).min(entries.len());
        entries.insert(index, self.clone());
        crate::tables::transaction(async || {
            for (index, entry) in entries.iter().enumerate() {
                table(ENTRIES)
                    .filter(col("id").eq(entry.id.as_str()))
                    .update(values! { position: i64::try_from(index).unwrap_or(i64::MAX) })
                    .await?;
            }
            Ok(())
        })
        .await?;
        self.position = i64::try_from(index).unwrap_or(i64::MAX);
        Ok(())
    }

    /// The entry as a candidate for `folder`, for its rules.
    pub(crate) fn candidate<'a>(&'a self, folder: &'a FolderPath, name: &'a str) -> Candidate<'a> {
        Candidate {
            folder,
            name,
            kind: self.kind,
            source: &self.source,
            size: self.size(),
            mime: self.mime(),
        }
    }

    /// Makes a new entry in `folder` with a copy of the bytes and of the variants. A duplicate of
    /// a source item or a record copies the row only; a duplicate of a remote entry is a local
    /// entry.
    pub async fn duplicate_to(&self, folder: &FolderPath) -> Result<Self> {
        let registry = registry().await?;
        folder.writable()?;
        let target = Folder::at(folder.clone());
        target.accept(&registry, &self.candidate(folder, &self.name)).await?;
        if self.remote.is_some() && self.file.is_none() {
            return Err(Error::Conflict("this remote file has no copy yet".to_owned()));
        }
        let id = crate::tables::new_id();
        let file = match &self.file {
            Some(file) => {
                let layout = LayoutEntry {
                    id: &id,
                    folder,
                    name: &self.name,
                    kind: self.kind,
                };
                Some(file.copy_for(&registry, &layout).await?)
            }
            None => None,
        };
        let remote = self.remote.is_some();
        let source = if remote { "disk".to_owned() } else { self.source.clone() };
        let mut metadata = self.metadata.clone();
        if let Some(metadata) = metadata.as_object_mut() {
            metadata.remove("error");
        }
        let result = crate::folder::insert_entry(
            &registry,
            NewEntry {
                id: Some(id.clone()),
                folder: folder.clone(),
                name: self.name.clone(),
                kind: self.kind,
                source,
                file: file.clone(),
                external_id: if remote { None } else { self.external_id.clone() },
                record: self.record.clone(),
                metadata,
            },
        )
        .await;
        let duplicate = match result {
            Ok(duplicate) => duplicate,
            Err(error) => {
                if let Some(file) = &file {
                    file.delete(&id).await.ok();
                }
                return Err(error);
            }
        };
        events::dispatch(Duplicated {
            original: self.clone(),
            duplicate: duplicate.clone(),
        })
        .await;
        Ok(duplicate)
    }

    /// Deletes the entry with its files, and removes its references. Refused with
    /// [`Error::Conflict`] when a model uses it in a role that restricts deletion.
    pub async fn delete(self) -> Result<()> {
        let registry = registry().await?;
        references::check_restrict(&registry, std::slice::from_ref(&self)).await?;
        registry.hooks.deleting(&self).await?;
        self.delete_now().await
    }

    /// Deletes the entry after the checks.
    pub(crate) async fn delete_now(self) -> Result<()> {
        let removed = references::of_entry(&self.id).await?;
        crate::tables::transaction(async || {
            references::delete_of_entry(&self.id).await?;
            table(ENTRIES).filter(col("id").eq(self.id.as_str())).delete().await?;
            Ok(())
        })
        .await?;
        if let Some(file) = &self.file {
            file.delete(&self.id).await?;
        }
        for reference in removed {
            events::dispatch(events::Unreferenced { reference }).await;
        }
        events::dispatch(Deleted { entry: self }).await;
        Ok(())
    }

    /// Stores the variant `name` of this entry's image.
    pub(crate) async fn set_variant(&mut self, name: &str, variant: crate::MadeVariant) -> Result<()> {
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        file.variants.insert(name.to_owned(), variant.clone());
        let variants = serde_json::to_value(&file.variants)?;
        table(ENTRIES)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { variants: &variants, updated_at: now() })
            .await?;
        events::dispatch(events::VariantMade {
            entry_id: self.id.clone(),
            variant: name.to_owned(),
            path: variant.path,
        })
        .await;
        Ok(())
    }

    /// Forgets the stored variants, and deletes their files.
    pub(crate) async fn clear_variants(&mut self) -> Result<()> {
        let Some(file) = self.file.as_mut() else {
            return Ok(());
        };
        let disk = file.disk()?;
        for variant in file.variants.values() {
            disk.delete(&variant.path).await?;
        }
        file.variants.clear();
        table(ENTRIES)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { variants: Option::<Value>::None, updated_at: now() })
            .await?;
        Ok(())
    }
}

/// An entry as the HTTP API and the React components see it.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct EntryData {
    /// Its ID.
    pub id: String,
    /// The folder it is in.
    #[cfg_attr(feature = "typescript", ts(type = "string"))]
    pub folder: FolderPath,
    /// Its name.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// Its source, such as `disk` or `youtube`.
    pub source: String,
    /// The size in bytes of a file.
    #[cfg_attr(feature = "typescript", ts(type = "number | null"))]
    pub size: Option<u64>,
    /// The MIME type of a file.
    pub mime: Option<String>,
    /// The URL of the contents, or of the item's page.
    pub url: Option<String>,
    /// The URL that downloads a file.
    pub download_url: Option<String>,
    /// The URL of each variant, by name, for entries with an image.
    #[cfg_attr(feature = "typescript", ts(type = "Record<string, string>"))]
    pub variants: BTreeMap<String, String>,
    /// How to show it.
    pub preview: Preview,
    /// What its source found.
    pub info: ExternalInfo,
    /// Its place in the folder's order.
    pub position: i64,
    /// When it was added, in ISO 8601, UTC.
    pub created_at: String,
    /// The sync state of a remote entry, or `null`.
    pub sync: Option<SyncData>,
    /// The app's own fields, from [`CabinetServiceProvider::extra`](crate::CabinetServiceProvider::extra).
    #[cfg_attr(feature = "typescript", ts(type = "Record<string, unknown>"))]
    pub extra: Map<String, Value>,
}

/// The sync state of a remote entry, in [`EntryData`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export))]
pub struct SyncData {
    /// `pending`, `ready`, `missing`, or `failed`.
    pub state: Option<String>,
    /// The connection's ID.
    pub connection: String,
    /// When cabinet last copied the bytes, in ISO 8601, UTC.
    pub synced_at: Option<String>,
    /// The remote version.
    pub version: Option<String>,
    /// Why the last copy failed, from `metadata.error.message`.
    pub error: Option<String>,
}

pub(crate) async fn entry_data(registry: &Registry, entry: &Entry) -> Result<EntryData> {
    let mut variants = BTreeMap::new();
    let has_image = entry.kind == Kind::Image || entry.info().thumbnail.is_some();
    if has_image {
        for variant in &registry.variants {
            if let Some(url) = variant_url(registry, entry, variant.name).await? {
                variants.insert(variant.name.to_owned(), url);
            }
        }
    }
    Ok(EntryData {
        id: entry.id.clone(),
        folder: entry.folder.clone(),
        name: entry.name.clone(),
        kind: entry.kind,
        source: entry.source.clone(),
        size: entry.size(),
        mime: entry.mime().map(str::to_owned),
        url: entry.url_original().await?,
        download_url: entry.download_url().await?,
        variants,
        preview: preview(registry, entry).await?,
        info: entry.info(),
        position: entry.position,
        created_at: entry.created_at.to_string(),
        sync: entry.remote.as_ref().map(|remote| SyncData {
            state: remote.state.clone(),
            connection: remote.connection_id.clone(),
            synced_at: remote.synced_at.map(|at| at.to_string()),
            version: remote.version.clone(),
            error: entry
                .metadata
                .pointer("/error/message")
                .and_then(Value::as_str)
                .map(str::to_owned),
        }),
        extra: registry.extra.as_ref().map_or_else(Map::default, |extra| extra(entry)),
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Disposition {
    Inline,
    Download,
}

/// The URL of a stored file: the HTTP API's when it's on, else a temporary URL on the disk.
async fn file_url(entry: &Entry, file: &StoredFile, disposition: Disposition) -> Result<String> {
    let config = CabinetConfig::current();
    if config.routes {
        let action = match disposition {
            Disposition::Inline => "content",
            Disposition::Download => "download",
        };
        return Ok(api_url(&config, &format!("entries/{}/{action}", entry.id)));
    }
    let ttl = (i64::try_from(config.url_minutes).unwrap_or(60)).minutes();
    Ok(file.disk()?.temporary_url(&file.path, ttl).await?)
}

pub(crate) fn api_url(config: &CabinetConfig, rest: &str) -> String {
    format!("{}/{rest}", config.prefix.trim_end_matches('/'))
}

/// The URL of a variant of an entry's image.
pub(crate) async fn variant_url(registry: &Registry, entry: &Entry, name: &str) -> Result<Option<String>> {
    let variant = registry.variant(name)?;
    let config = CabinetConfig::current();
    let transformer = registry.transformer.as_ref();
    match (&entry.file, entry.kind) {
        (Some(file), Kind::Image) => {
            if let Some(transformer) = transformer
                && !transformer.makes_files()
            {
                let original = original_for_service(file).await?;
                let format = crate::Format::of_mime(&file.mime);
                if let Some(url) = transformer.url(Original { url: &original, format }, &variant.spec) {
                    return Ok(Some(url));
                }
            }
            if transformer.is_some_and(|transformer| transformer.makes_files()) && config.routes {
                return Ok(Some(api_url(&config, &format!("entries/{}/variants/{name}", entry.id))));
            }
            if let Some(made) = file.variants.get(name) {
                let ttl = (i64::try_from(config.url_minutes).unwrap_or(60)).minutes();
                return Ok(Some(file.disk()?.temporary_url(&made.path, ttl).await?));
            }
            Ok(Some(file_url(entry, file, Disposition::Inline).await?))
        }
        (None, _) => {
            let Some(thumbnail) = entry.info().thumbnail else {
                return Ok(None);
            };
            match transformer {
                Some(transformer) if !transformer.makes_files() => Ok(transformer
                    .url(
                        Original {
                            url: &thumbnail,
                            format: None,
                        },
                        &variant.spec,
                    )
                    .or(Some(thumbnail))),
                _ => Ok(Some(thumbnail)),
            }
        }
        _ => Ok(None),
    }
}

/// A URL that an image service can fetch the original from.
async fn original_for_service(file: &StoredFile) -> Result<String> {
    let config = CabinetConfig::current();
    let disk = file.disk()?;
    if let Ok(url) = disk.url(&file.path).await {
        return Ok(laravel::url::to(&url));
    }
    let ttl = (i64::try_from(config.url_minutes).unwrap_or(60)).minutes();
    Ok(laravel::url::to(&disk.temporary_url(&file.path, ttl).await?))
}

async fn preview(registry: &Registry, entry: &Entry) -> Result<Preview> {
    if let Some(file) = &entry.file {
        let url = file_url(entry, file, Disposition::Inline).await?;
        let svg = file.mime.starts_with("image/svg");
        return Ok(match entry.kind {
            Kind::Image if !svg => Preview::Image { url },
            Kind::Video => Preview::Video {
                url,
                mime: file.mime.clone(),
            },
            Kind::Audio => Preview::Audio {
                url,
                mime: file.mime.clone(),
            },
            Kind::Pdf => Preview::Pdf { url },
            _ => Preview::None,
        });
    }
    if entry.record.is_some() {
        return Ok(entry.info().url.map_or(Preview::None, |url| Preview::Link { url }));
    }
    match &entry.external_id {
        Some(id) => match registry.source(&entry.source) {
            Ok(source) => Ok(source.preview(id, &entry.info())),
            // A remote entry without its copy yet: the connector thumbnail is the preview.
            Err(_) => Ok(entry
                .info()
                .thumbnail
                .map_or(Preview::None, |thumbnail| Preview::Image { url: thumbnail })),
        },
        None => Ok(Preview::None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Format;
    use crate::variant::VariantDef;
    use laravel::db::{col, values};
    use serde_json::json;

    const PNG: &[u8] = &[
        0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52, 0x00, 0x00,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53, 0xde, 0x00, 0x00, 0x00,
        0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00, 0x00, 0x03, 0x01, 0x01, 0x00, 0xc9,
        0xfe, 0x92, 0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82,
    ];

    #[test]
    fn entries_without_files_preview_their_kind() {
        crate::test_support::in_app(async || {
            let _disk = laravel::storage::fake("local").unwrap();
            let folder = Folder::parse("entry-tests").unwrap();
            let pdf = folder.add_bytes("a.pdf", b"%PDF-1.4\n%%EOF\n").await.unwrap();
            assert_eq!(
                pdf.preview().await.unwrap(),
                Preview::Pdf {
                    url: pdf.url_original().await.unwrap().unwrap()
                }
            );
            let video = folder.add_bytes("a.mp4", b"video").await.unwrap();
            assert!(matches!(video.preview().await.unwrap(), Preview::Video { .. }));
            let audio = folder.add_bytes("a.mp3", b"audio").await.unwrap();
            assert!(matches!(audio.preview().await.unwrap(), Preview::Audio { .. }));
            let image = folder.add_bytes("a.png", PNG).await.unwrap();
            assert!(matches!(image.preview().await.unwrap(), Preview::Image { .. }));
            let svg = folder
                .add_bytes("a.svg", "<svg xmlns='http://www.w3.org/2000/svg'></svg>")
                .await
                .unwrap();
            assert_eq!(svg.preview().await.unwrap(), Preview::None);

            // Without the HTTP API, a file's URL is a temporary URL on its disk.
            assert!(
                image
                    .url_original()
                    .await
                    .unwrap()
                    .unwrap()
                    .contains("/storage/private/local/"),
                "{}",
                image.url_original().await.unwrap().unwrap()
            );
            assert_eq!(Entry::find_many(&[]).await.unwrap().len(), 0);
        });
    }

    #[test]
    fn variants_are_stored_and_cleared() {
        crate::test_support::in_app(async || {
            let _disk = laravel::storage::fake("local").unwrap();
            let folder = Folder::parse("variant-entry-tests").unwrap();
            let image = folder.add_bytes("a.png", PNG).await.unwrap();
            let mut entry = Entry::find_or_fail(&image.id).await.unwrap();
            let registry = registry().await.unwrap();
            let transformer = registry.transformer.clone().unwrap();
            let definition = VariantDef {
                name: "thumb",
                spec: crate::Spec::cover(10, 10).format(Format::Webp),
            };
            assert!(
                crate::transform::ensure(&registry, &mut entry, &definition, &transformer)
                    .await
                    .unwrap()
                    .is_some()
            );
            let made = entry.file.as_ref().unwrap().variants["thumb"].clone();
            entry.clear_variants().await.unwrap();
            assert_eq!(entry.file.as_ref().unwrap().variants.len(), 0);
            assert!(
                !entry
                    .file
                    .as_ref()
                    .unwrap()
                    .disk()
                    .unwrap()
                    .exists(&made.path)
                    .await
                    .unwrap()
            );

            // A link has no bytes, so it has no variants to store or clear.
            let link = folder.add_url("https://example.com/page").await.unwrap();
            let mut link = Entry::find_or_fail(&link.id).await.unwrap();
            link.set_variant("thumb", made.clone()).await.unwrap();
            link.clear_variants().await.unwrap();
        });
    }

    #[test]
    fn a_duplicate_clears_the_error_and_refuses_an_empty_remote_copy() {
        crate::test_support::in_app(async || {
            let _disk = laravel::storage::fake("local").unwrap();
            let folder = Folder::parse("duplicate-entry-tests").unwrap();
            let image = folder.add_bytes("a.png", PNG).await.unwrap();
            table(ENTRIES)
                .filter(col("id").eq(image.id.as_str()))
                .update(values! { metadata: json!({ "error": { "message": "x" } }) })
                .await
                .unwrap();
            let entry = Entry::find_or_fail(&image.id).await.unwrap();
            let duplicate = entry.duplicate_to(&folder.path().clone()).await.unwrap();
            assert!(duplicate.metadata.get("error").is_none());

            table(ENTRIES)
                .filter(col("id").eq(duplicate.id.as_str()))
                .delete()
                .await
                .unwrap();
            let link = folder.add_url("https://example.com/page").await.unwrap();
            table(ENTRIES)
                .filter(col("id").eq(link.id.as_str()))
                .update(values! { connection_id: "c", external_id: "i", sync_state: "pending" })
                .await
                .unwrap();
            let remote = Entry::find_or_fail(&link.id).await.unwrap();
            assert!(matches!(
                remote.duplicate_to(&folder.path().clone()).await,
                Err(Error::Conflict(_))
            ));
        });
    }

    #[test]
    fn deleting_an_entry_removes_its_variants() {
        crate::test_support::in_app(async || {
            let _disk = laravel::storage::fake("local").unwrap();
            let folder = Folder::parse("delete-variant-tests").unwrap();
            let image = folder.add_bytes("a.png", PNG).await.unwrap();
            let mut entry = Entry::find_or_fail(&image.id).await.unwrap();
            let registry = registry().await.unwrap();
            let transformer = registry.transformer.clone().unwrap();
            let definition = VariantDef {
                name: "thumb",
                spec: crate::Spec::cover(10, 10).format(Format::Webp),
            };
            crate::transform::ensure(&registry, &mut entry, &definition, &transformer)
                .await
                .unwrap();
            let made = entry.file.as_ref().unwrap().variants["thumb"].clone();
            let disk = entry.file.as_ref().unwrap().disk().unwrap();
            assert!(disk.exists(&made.path).await.unwrap());
            entry.delete().await.unwrap();
            assert!(!disk.exists(&made.path).await.unwrap());
        });
    }

    #[test]
    fn metadata_that_is_not_an_object_is_empty() {
        crate::test_support::in_app(async || {
            let _disk = laravel::storage::fake("local").unwrap();
            let folder = Folder::parse("metadata-entry-tests").unwrap();
            let image = folder.add_bytes("a.png", PNG).await.unwrap();
            table(ENTRIES)
                .filter(col("id").eq(image.id.as_str()))
                .update(values! { metadata: json!(1) })
                .await
                .unwrap();
            let entry = Entry::find_or_fail(&image.id).await.unwrap();
            assert_eq!(entry.metadata, Value::Object(Map::new()));
        });
    }
}

use laravel::db::{self, Condition, col, values};
use laravel::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::file::StoredFile;
use crate::registry::{Registry, registry};
use crate::sources::ExternalInfo;
use crate::tables::{ENTRIES, table};
use crate::transform::Original;
use crate::{CabinetConfig, Error, FolderPath, Kind, Result, Timestamp, Variants};

/// Something in a folder: a stored file, an item of a source, or a model of the app.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// Its ID, a ULID.
    pub id: String,
    /// The folder it is in.
    pub folder: FolderPath,
    /// The name the browser shows.
    pub name: String,
    /// Its kind.
    pub kind: Kind,
    /// Its source, such as `disk`, `youtube`, or `record`.
    pub source: String,
    /// What it points to.
    pub target: EntryTarget,
    /// What its source found, such as a title and a thumbnail, and your own fields.
    pub metadata: Value,
    /// Its place in the folder's order.
    pub position: i64,
    /// When it was added.
    pub created_at: Timestamp,
    /// The stored file of a file entry, loaded with the entry.
    pub file: Option<StoredFile>,
}

/// What an entry points to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryTarget {
    /// A stored file, by ID.
    File(String),
    /// An item of a source, by its ID in the source.
    External(String),
    /// A model of the app: its record type and key.
    Record {
        /// The record type, as registered.
        kind: String,
        /// The model's key.
        key: String,
    },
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
    file_id: Option<String>,
    external_id: Option<String>,
    record_type: Option<String>,
    record_key: Option<String>,
    metadata: Value,
    position: i64,
    created_at: Timestamp,
}

pub(crate) const COLUMNS: [&str; 12] = [
    "id",
    "folder",
    "name",
    "kind",
    "source",
    "file_id",
    "external_id",
    "record_type",
    "record_key",
    "metadata",
    "position",
    "created_at",
];

impl EntryRow {
    fn into_entry(self) -> Entry {
        let target = match (self.file_id, self.external_id, self.record_type, self.record_key) {
            (Some(file), _, _, _) => EntryTarget::File(file),
            (_, _, Some(kind), Some(key)) => EntryTarget::Record { kind, key },
            (_, external, _, _) => EntryTarget::External(external.unwrap_or_default()),
        };
        Entry {
            id: self.id,
            folder: FolderPath::parse(&self.folder).unwrap_or_default(),
            name: self.name,
            kind: self.kind.parse().unwrap_or(Kind::Other),
            source: self.source,
            target,
            metadata: self.metadata,
            position: self.position,
            created_at: self.created_at,
            file: None,
        }
    }
}

/// Entries for rows, with their stored files, in the rows' order.
pub(crate) async fn hydrate(rows: Vec<EntryRow>) -> Result<Vec<Entry>> {
    let mut entries: Vec<Entry> = rows.into_iter().map(EntryRow::into_entry).collect();
    let ids: Vec<String> = entries
        .iter()
        .filter_map(|entry| match &entry.target {
            EntryTarget::File(id) => Some(id.clone()),
            _ => None,
        })
        .collect();
    let files = StoredFile::find_many(&ids).await?;
    for entry in &mut entries {
        if let EntryTarget::File(id) = &entry.target {
            entry.file = files.iter().find(|file| &file.id == id).cloned();
        }
    }
    Ok(entries)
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
    hydrate(rows).await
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

    /// The entries in `folder`, in order.
    pub async fn in_folder(folder: &FolderPath) -> Result<Vec<Self>> {
        query(col("folder").eq(folder.as_str())).await
    }

    /// The other entries with the same file, item, or model, in any folder: where it is used.
    pub async fn usages(&self) -> Result<Vec<Self>> {
        let same = match &self.target {
            EntryTarget::File(file) => col("file_id").eq(file.as_str()),
            EntryTarget::External(id) => col("source").eq(self.source.as_str()) & col("external_id").eq(id.as_str()),
            EntryTarget::Record { kind, key } => {
                col("record_type").eq(kind.as_str()) & col("record_key").eq(key.as_str())
            }
        };
        query(same & col("id").ne(self.id.as_str())).await
    }

    /// What the entry's source found, such as a video's title and thumbnail.
    pub fn info(&self) -> ExternalInfo {
        serde_json::from_value(self.metadata.get("info").cloned().unwrap_or(Value::Null)).unwrap_or_default()
    }

    /// The URL of the entry's contents: the file, the item's page, or the model's page.
    pub async fn url_original(&self) -> Result<Option<String>> {
        match (&self.target, &self.file) {
            (EntryTarget::File(_), Some(file)) => Ok(Some(file_url(self, file, Disposition::Inline).await?)),
            _ => Ok(self.info().url),
        }
    }

    /// The URL of `variant` of the entry's image: its own for a file, of the thumbnail for an item
    /// with one. `None` for entries without an image.
    pub async fn url<V: Variants>(&self, variant: V) -> Result<Option<String>> {
        let registry = registry().await?;
        variant_url(&registry, self, variant.name()).await
    }

    /// A URL that downloads the file, for file entries.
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

    /// Renames the entry. The name is one segment, without slashes.
    pub async fn rename(&mut self, name: &str) -> Result<()> {
        let name = crate::path::check_name(name)?;
        table(ENTRIES)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { name: &name, updated_at: Timestamp::now() })
            .await?;
        self.name = name;
        Ok(())
    }

    /// Moves the entry to the end of `folder`, if that folder's rules accept it.
    pub async fn move_to(&mut self, folder: &FolderPath) -> Result<()> {
        if *folder == self.folder {
            return Ok(());
        }
        crate::folder::Folder::at(folder.clone())
            .check(self.kind, &self.source, self.size())
            .await?;
        let position = crate::folder::next_position(folder).await?;
        crate::folder::index(folder).await?;
        table(ENTRIES)
            .filter(col("id").eq(self.id.as_str()))
            .update(values! { folder: folder.as_str(), position: position, updated_at: Timestamp::now() })
            .await?;
        self.folder = folder.clone();
        self.position = position;
        Ok(())
    }

    /// Puts the same file, item, or model in `folder` too. The copy shares the stored file.
    pub async fn copy_to(&self, folder: &FolderPath) -> Result<Self> {
        crate::folder::Folder::at(folder.clone())
            .check(self.kind, &self.source, self.size())
            .await?;
        let (file_id, external_id, record_type, record_key) = self.target_columns();
        crate::folder::insert_entry(crate::folder::NewEntry {
            folder: folder.clone(),
            name: self.name.clone(),
            kind: self.kind,
            source: self.source.clone(),
            file_id,
            external_id,
            record_type,
            record_key,
            metadata: self.metadata.clone(),
        })
        .await
        .map(|mut entry| {
            entry.file.clone_from(&self.file);
            entry
        })
    }

    /// Moves the entry to `position` in its folder, and shifts the others.
    pub async fn reposition(&mut self, position: i64) -> Result<()> {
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

    /// Deletes the entry. Its stored file goes too when no other entry has it, unless
    /// `CABINET_DELETE_ORPHANS` is off.
    pub async fn delete(self) -> Result<()> {
        table(ENTRIES).filter(col("id").eq(self.id.as_str())).delete().await?;
        if let (EntryTarget::File(file_id), true) = (&self.target, CabinetConfig::current().delete_orphans) {
            let others = table(ENTRIES)
                .filter(col("file_id").eq(file_id.as_str()))
                .count()
                .await?;
            if others == 0
                && let Some(file) = StoredFile::find(file_id).await?
            {
                file.delete().await?;
            }
        }
        Ok(())
    }

    /// The size in bytes of a file entry.
    pub fn size(&self) -> Option<u64> {
        self.file.as_ref().map(|file| file.size)
    }

    fn target_columns(&self) -> (Option<String>, Option<String>, Option<String>, Option<String>) {
        match &self.target {
            EntryTarget::File(id) => (Some(id.clone()), None, None, None),
            EntryTarget::External(id) => (None, Some(id.clone()), None, None),
            EntryTarget::Record { kind, key } => (None, None, Some(kind.clone()), Some(key.clone())),
        }
    }

    /// The entry as the HTTP API returns it, with its URLs.
    pub async fn data(&self) -> Result<EntryData> {
        let registry = registry().await?;
        entry_data(&registry, self).await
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
    pub variants: std::collections::BTreeMap<String, String>,
    /// How to show it.
    pub preview: Preview,
    /// What its source found.
    pub info: ExternalInfo,
    /// Its place in the folder's order.
    pub position: i64,
    /// When it was added, as RFC 3339.
    pub created_at: String,
}

pub(crate) async fn entry_data(registry: &Registry, entry: &Entry) -> Result<EntryData> {
    let mut variants = std::collections::BTreeMap::new();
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
        mime: entry.file.as_ref().map(|file| file.mime.clone()),
        url: entry.url_original().await?,
        download_url: entry.download_url().await?,
        variants,
        preview: preview(registry, entry).await?,
        info: entry.info(),
        position: entry.position,
        created_at: entry.created_at.to_string(),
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
    match &entry.target {
        EntryTarget::External(id) => Ok(registry
            .source(&entry.source)
            .map_or(Preview::None, |source| source.preview(id, &entry.info()))),
        EntryTarget::Record { .. } => Ok(entry.info().url.map_or(Preview::None, |url| Preview::Link { url })),
        EntryTarget::File(_) => Ok(Preview::None),
    }
}

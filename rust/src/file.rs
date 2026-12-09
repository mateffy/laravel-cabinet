use std::collections::BTreeMap;

use laravel::db::{self, col, values};
use laravel::http::UploadedFile;
use laravel::storage::Disk;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::tables::{self, FILES, table};
use crate::{Kind, Result, Timestamp};

/// A file stored on a disk. One file can be in several folders: each place is an
/// [`Entry`](crate::Entry), and the file is deleted with its last entry.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StoredFile {
    /// Its ID, a ULID.
    pub id: String,
    /// The disk it is on.
    pub disk: String,
    /// Its path on the disk.
    pub path: String,
    /// The file name it was added with, such as `contract.pdf`.
    pub name: String,
    /// Its MIME type, from its contents where they say.
    pub mime: String,
    /// Its size in bytes.
    pub size: u64,
    /// Its SHA-256 checksum, in hex.
    pub checksum: String,
    /// Its kind.
    pub kind: Kind,
    /// What is known about it, such as `width` and `height` for images.
    pub metadata: Value,
    /// The variants made in the app, by name.
    pub variants: BTreeMap<String, MadeVariant>,
    /// When it was stored.
    pub created_at: Timestamp,
}

/// A variant that the app made and stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MadeVariant {
    /// Its path on the file's disk.
    pub path: String,
    /// Its MIME type.
    pub mime: String,
    /// Its width in pixels.
    pub width: u32,
    /// Its height in pixels.
    pub height: u32,
    /// Its size in bytes.
    pub size: u64,
}

#[derive(db::FromRow)]
struct FileRow {
    id: String,
    disk: String,
    path: String,
    name: String,
    mime: String,
    size: i64,
    checksum: String,
    kind: String,
    metadata: Value,
    variants: Value,
    created_at: Timestamp,
}

const COLUMNS: [&str; 11] = [
    "id",
    "disk",
    "path",
    "name",
    "mime",
    "size",
    "checksum",
    "kind",
    "metadata",
    "variants",
    "created_at",
];

impl From<FileRow> for StoredFile {
    fn from(row: FileRow) -> Self {
        Self {
            id: row.id,
            disk: row.disk,
            path: row.path,
            name: row.name,
            mime: row.mime,
            size: u64::try_from(row.size).unwrap_or(0),
            checksum: row.checksum,
            kind: row.kind.parse().unwrap_or(Kind::Other),
            metadata: row.metadata,
            variants: serde_json::from_value(row.variants).unwrap_or_default(),
            created_at: row.created_at,
        }
    }
}

/// What to add to a folder.
#[derive(Debug)]
pub enum Contents<'a> {
    /// An upload from a request.
    Upload(&'a UploadedFile),
    /// Bytes, with a file name such as `report.csv`.
    Bytes {
        /// The file name; its extension gives the type when the bytes don't.
        name: String,
        /// The contents.
        bytes: Vec<u8>,
    },
    /// An item of a source, by its ID, such as a YouTube video's.
    External {
        /// The source's name, such as `youtube`.
        source: String,
        /// The item's ID in the source.
        id: String,
        /// A name to show, instead of what the source finds.
        name: Option<String>,
    },
    /// A URL or URI that a registered source recognizes: a YouTube link, a web page, a
    /// `spotify:` URI.
    Url {
        /// The URL or URI.
        url: String,
        /// A name to show, instead of what the source finds.
        name: Option<String>,
    },
    /// A model of the app, placed in the folder.
    Record {
        /// The record type, as registered.
        kind: String,
        /// The model's key.
        key: String,
    },
}

/// What [`Folder::add`](crate::Folder::add) made: the entry, and the entries it replaced in a
/// folder that holds one entry at most.
#[derive(Debug, Clone)]
pub struct Added {
    /// The new entry.
    pub entry: crate::Entry,
    /// The IDs of the entries that a `single` folder dropped for it.
    pub replaced: Vec<String>,
}

pub(crate) struct NewFile {
    pub(crate) name: String,
    pub(crate) mime: String,
    pub(crate) kind: Kind,
    pub(crate) size: u64,
}

impl NewFile {
    pub(crate) fn of_upload(upload: &UploadedFile) -> Self {
        let name = clean_file_name(upload.client_name());
        let mime = upload
            .content_type()
            .map(str::to_owned)
            .or_else(|| mime_of_name(&name).map(str::to_owned))
            .unwrap_or_else(|| "application/octet-stream".to_owned());
        Self::new(name, mime, upload.size())
    }

    pub(crate) fn of_bytes(name: &str, bytes: &[u8]) -> Self {
        let name = clean_file_name(name);
        let mime = sniff(bytes)
            .or_else(|| mime_of_name(&name))
            .unwrap_or("application/octet-stream")
            .to_owned();
        Self::new(name, mime, bytes.len() as u64)
    }

    fn new(name: String, mime: String, size: u64) -> Self {
        let mut kind = Kind::of_mime(&mime);
        if kind == Kind::Other
            && let Some((_, extension)) = name.rsplit_once('.')
        {
            kind = Kind::of_extension(extension);
        }
        Self { name, mime, kind, size }
    }

    fn extension(&self) -> Option<String> {
        let (_, extension) = self.name.rsplit_once('.')?;
        let extension = extension.to_ascii_lowercase();
        (!extension.is_empty() && extension.len() <= 10 && extension.chars().all(|c| c.is_ascii_alphanumeric()))
            .then_some(extension)
    }
}

impl StoredFile {
    /// The file with this ID.
    pub async fn find(id: &str) -> Result<Option<Self>> {
        let row: Option<FileRow> = table(FILES).select(COLUMNS).filter(col("id").eq(id)).first().await?;
        Ok(row.map(Self::from))
    }

    pub(crate) async fn find_many(ids: &[String]) -> Result<Vec<Self>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let rows: Vec<FileRow> = table(FILES).select(COLUMNS).filter(col("id").is_in(ids)).get().await?;
        Ok(rows.into_iter().map(Self::from).collect())
    }

    /// The disk this file is on.
    pub fn disk(&self) -> Result<Disk> {
        Ok(laravel::storage::disk(&self.disk)?)
    }

    /// The contents, up to `limit` bytes.
    pub async fn bytes(&self, limit: u64) -> Result<Vec<u8>> {
        Ok(self.disk()?.get_with_limit(&self.path, limit).await?.to_vec())
    }

    /// Stores an upload.
    pub(crate) async fn store_upload(upload: &UploadedFile, new: &NewFile) -> Result<Self> {
        let checksum = checksum_of_path(upload.path()).await?;
        let (disk, disk_name, directory, id) = Self::location()?;
        let name = new
            .extension()
            .map_or_else(|| "original".to_owned(), |ext| format!("original.{ext}"));
        let path = disk.put_file_as(&tables::join(&directory, &id), upload, &name).await?;
        Self::insert(id, disk_name, path, new, checksum).await
    }

    /// Stores bytes.
    pub(crate) async fn store_bytes(bytes: Vec<u8>, new: &NewFile) -> Result<Self> {
        let checksum = hex::encode(Sha256::digest(&bytes));
        let (disk, disk_name, directory, id) = Self::location()?;
        let name = new
            .extension()
            .map_or_else(|| "original".to_owned(), |ext| format!("original.{ext}"));
        let path = format!("{}/{name}", tables::join(&directory, &id));
        disk.put(&path, bytes).await?;
        Self::insert(id, disk_name, path, new, checksum).await
    }

    fn location() -> Result<(Disk, String, String, String)> {
        let (disk, directory) = tables::disk()?;
        let disk_name = disk_name();
        let id = laravel::str::ulid().to_string().to_ascii_lowercase();
        Ok((disk, disk_name, tables::join(&directory, "files"), id))
    }

    async fn insert(id: String, disk: String, path: String, new: &NewFile, checksum: String) -> Result<Self> {
        let now = Timestamp::now();
        let metadata = serde_json::json!({});
        table(FILES)
            .insert(values! {
                id: &id,
                disk: &disk,
                path: &path,
                name: &new.name,
                mime: &new.mime,
                size: i64::try_from(new.size).unwrap_or(i64::MAX),
                checksum: &checksum,
                kind: new.kind.as_str(),
                metadata: &metadata,
                variants: serde_json::json!({}),
                created_at: now,
                updated_at: now,
            })
            .await?;
        Ok(Self {
            id,
            disk,
            path,
            name: new.name.clone(),
            mime: new.mime.clone(),
            size: new.size,
            checksum,
            kind: new.kind,
            metadata,
            variants: BTreeMap::new(),
            created_at: now,
        })
    }

    /// Records metadata, such as an image's size.
    pub(crate) async fn set_metadata(&mut self, metadata: Value) -> Result<()> {
        table(FILES)
            .filter(col("id").eq(&self.id))
            .update(values! { metadata: &metadata, updated_at: Timestamp::now() })
            .await?;
        self.metadata = metadata;
        Ok(())
    }

    /// Records a made variant.
    pub(crate) async fn set_variant(&mut self, name: &str, variant: MadeVariant) -> Result<()> {
        self.variants.insert(name.to_owned(), variant);
        let variants = serde_json::to_value(&self.variants)?;
        table(FILES)
            .filter(col("id").eq(&self.id))
            .update(values! { variants: &variants, updated_at: Timestamp::now() })
            .await?;
        Ok(())
    }

    /// Forgets the made variants, and deletes their files.
    pub(crate) async fn clear_variants(&mut self) -> Result<()> {
        let disk = self.disk()?;
        for variant in self.variants.values() {
            disk.delete(&variant.path).await?;
        }
        self.variants.clear();
        table(FILES)
            .filter(col("id").eq(&self.id))
            .update(values! { variants: serde_json::json!({}), updated_at: Timestamp::now() })
            .await?;
        Ok(())
    }

    /// Deletes the file, its variants, and its row.
    pub(crate) async fn delete(&self) -> Result<()> {
        let disk = self.disk()?;
        disk.delete(&self.path).await?;
        for variant in self.variants.values() {
            disk.delete(&variant.path).await?;
        }
        if let Some((directory, _)) = self.path.rsplit_once('/')
            && directory.ends_with(&self.id)
        {
            disk.delete_directory(directory).await?;
        }
        table(FILES).filter(col("id").eq(&self.id)).delete().await?;
        Ok(())
    }
}

fn disk_name() -> String {
    #[cfg(feature = "tenants")]
    if let Ok(Some(tenant)) = crate::tenants::active() {
        return tenant.disk_name;
    }
    crate::CabinetConfig::current().disk
}

async fn checksum_of_path(path: &std::path::Path) -> Result<String> {
    use tokio::io::AsyncReadExt;

    let mut file = tokio::fs::File::open(path).await?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).await?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hex::encode(hasher.finalize()))
}

/// A file name to show and store: no path, no control characters, at most 255 bytes.
pub(crate) fn clean_file_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let cleaned: String = base.chars().filter(|c| !c.is_control()).collect();
    let cleaned = cleaned.trim().trim_start_matches('.').to_owned();
    if cleaned.is_empty() {
        return "file".to_owned();
    }
    if cleaned.len() <= crate::path::MAX_NAME {
        return cleaned;
    }
    let mut end = crate::path::MAX_NAME;
    while !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    cleaned[..end].to_owned()
}

/// A name to show from a title, such as a video's: slashes become `∕`, which reads the same but
/// isn't a path separator.
pub(crate) fn title_name(title: &str) -> String {
    clean_file_name(&title.replace(['/', '\\'], "\u{2215}"))
}

/// The MIME type of the first bytes of common formats.
fn sniff(bytes: &[u8]) -> Option<&'static str> {
    const SIGNATURES: [(&[u8], &str); 9] = [
        (b"\x89PNG\r\n\x1a\n", "image/png"),
        (b"\xff\xd8\xff", "image/jpeg"),
        (b"GIF87a", "image/gif"),
        (b"GIF89a", "image/gif"),
        (b"%PDF-", "application/pdf"),
        (b"PK\x03\x04", "application/zip"),
        (b"\x1a\x45\xdf\xa3", "video/webm"),
        (b"ID3", "audio/mpeg"),
        (b"OggS", "audio/ogg"),
    ];
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 12 && &bytes[4..8] == b"ftyp" {
        return Some(if &bytes[8..12] == b"avif" {
            "image/avif"
        } else {
            "video/mp4"
        });
    }
    SIGNATURES
        .iter()
        .find(|(signature, _)| bytes.starts_with(signature))
        .map(|(_, mime)| *mime)
}

/// The MIME type of a file name's extension, for files whose contents don't say.
pub(crate) fn mime_of_name(name: &str) -> Option<&'static str> {
    let (_, extension) = name.rsplit_once('.')?;
    Some(match extension.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "pdf" => "application/pdf",
        "txt" | "log" => "text/plain",
        "md" | "markdown" => "text/markdown",
        "csv" => "text/csv",
        "json" => "application/json",
        "mp4" => "video/mp4",
        "webm" => "video/webm",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "zip" => "application/zip",
        "doc" => "application/msword",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xls" => "application/vnd.ms-excel",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "ppt" => "application/vnd.ms-powerpoint",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_names_are_cleaned() {
        assert_eq!(clean_file_name("../../etc/passwd"), "passwd");
        assert_eq!(clean_file_name("C:\\Users\\me\\report.pdf"), "report.pdf");
        assert_eq!(clean_file_name(".env"), "env");
        assert_eq!(clean_file_name("  \u{0} "), "file");
    }

    #[test]
    fn types_from_bytes_and_names() {
        assert_eq!(sniff(b"\x89PNG\r\n\x1a\n...."), Some("image/png"));
        assert_eq!(sniff(b"RIFF....WEBPVP8 "), Some("image/webp"));
        assert_eq!(sniff(b"hello"), None);
        let new = NewFile::of_bytes("contacts.csv", b"name,email\n");
        assert_eq!(new.mime, "text/csv");
        assert_eq!(new.kind, Kind::Spreadsheet);
        assert_eq!(new.extension().as_deref(), Some("csv"));
    }
}

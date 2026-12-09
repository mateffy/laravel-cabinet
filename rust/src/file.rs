use std::collections::BTreeMap;

use laravel::http::UploadedFile;
use laravel::storage::Disk;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::registry::Registry;
use crate::tables::{self, Location};
use crate::{FolderPath, Kind, Result};

/// The bytes of an entry on a disk: the original and the variants made from it. Each entry owns
/// its bytes: no two entries have the same file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredFile {
    /// The disk it is on.
    pub disk: String,
    /// The path of the original on the disk.
    pub path: String,
    /// Its MIME type, from its first bytes where they say.
    pub mime: String,
    /// Its size in bytes.
    pub size: u64,
    /// The SHA-256 checksum of the original, in lowercase hex.
    pub checksum: String,
    /// The variants made in the app and stored, by name.
    pub variants: BTreeMap<String, MadeVariant>,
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

/// What the storage layout knows about a new entry, to place its files.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutEntry<'a> {
    /// The entry's ID.
    pub id: &'a str,
    /// The folder it goes into.
    pub folder: &'a FolderPath,
    /// Its name.
    pub name: &'a str,
    /// Its kind.
    pub kind: Kind,
}

/// A file before it is stored: its name, type, and size.
pub(crate) struct NewFile {
    pub(crate) name: String,
    pub(crate) mime: String,
    pub(crate) kind: Kind,
    pub(crate) size: u64,
}

impl NewFile {
    pub(crate) async fn of_upload(registry: &Registry, upload: &UploadedFile) -> Result<Self> {
        use tokio::io::AsyncReadExt;

        let mut head = Vec::with_capacity(SNIFF_BYTES);
        tokio::fs::File::open(upload.path())
            .await?
            .take(SNIFF_BYTES as u64)
            .read_to_end(&mut head)
            .await?;
        Ok(Self::new(registry, upload.client_name(), &head, upload.size()))
    }

    pub(crate) fn of_bytes(registry: &Registry, name: &str, bytes: &[u8]) -> Self {
        Self::new(registry, name, bytes, bytes.len() as u64)
    }

    fn new(registry: &Registry, name: &str, head: &[u8], size: u64) -> Self {
        let name = clean_file_name(name);
        let mime = mime_of(head, &name).to_owned();
        let kind = registry.kind_of(&mime, &name);
        Self { name, mime, kind, size }
    }

    /// The name of the original in the entry's directory, such as `original.pdf`.
    pub(crate) fn original_name(&self) -> String {
        format!("original.{}", storage_extension(&self.name, &self.mime))
    }
}

/// How many first bytes [`sniff`] reads.
pub(crate) const SNIFF_BYTES: usize = 16;

/// The MIME type of a file: from its first bytes, and from its name when the bytes don't say, or
/// when they say it is a ZIP file, which many formats are, such as DOCX.
pub(crate) fn mime_of(head: &[u8], name: &str) -> &'static str {
    match (sniff(head), mime_of_name(name)) {
        (Some("application/zip") | None, Some(by_name)) => by_name,
        (Some(sniffed), _) => sniffed,
        (None, None) => "application/octet-stream",
    }
}

impl StoredFile {
    /// The disk this file is on.
    pub fn disk(&self) -> Result<Disk> {
        Ok(laravel::storage::disk(&self.disk)?)
    }

    /// The contents, up to `limit` bytes.
    pub async fn bytes(&self, limit: u64) -> Result<Vec<u8>> {
        Ok(self.disk()?.get_with_limit(&self.path, limit).await?.to_vec())
    }

    /// Stores an upload as the original of the entry `entry`.
    pub(crate) async fn store_upload(
        registry: &Registry,
        location: &Location,
        entry: &LayoutEntry<'_>,
        upload: &UploadedFile,
        new: &NewFile,
    ) -> Result<Self> {
        let checksum = checksum_of_path(upload.path()).await?;
        let path = registry.layout(&location.root, entry, &new.original_name());
        let (directory, name) = path.rsplit_once('/').unwrap_or(("", path.as_str()));
        let path = location.disk.put_file_as(directory, upload, name).await?;
        Ok(Self::new(location, path, new, checksum))
    }

    /// Stores bytes as the original of the entry `entry`.
    pub(crate) async fn store_bytes(
        registry: &Registry,
        location: &Location,
        entry: &LayoutEntry<'_>,
        bytes: Vec<u8>,
        new: &NewFile,
    ) -> Result<Self> {
        let checksum = hex::encode(Sha256::digest(&bytes));
        let path = registry.layout(&location.root, entry, &new.original_name());
        location.disk.put(&path, bytes).await?;
        Ok(Self::new(location, path, new, checksum))
    }

    fn new(location: &Location, path: String, new: &NewFile, checksum: String) -> Self {
        Self {
            disk: location.disk_name.clone(),
            path,
            mime: new.mime.clone(),
            size: new.size,
            checksum,
            variants: BTreeMap::new(),
        }
    }

    /// A copy of the original and the stored variants, for the entry `entry`, on the same disk.
    pub(crate) async fn copy_for(&self, registry: &Registry, entry: &LayoutEntry<'_>) -> Result<Self> {
        let disk = self.disk()?;
        let root = tables::root()?;
        let name = self.path.rsplit('/').next().unwrap_or_default();
        let original = format!("original.{}", storage_extension(name, &self.mime));
        let path = registry.layout(&root, entry, &original);
        disk.copy(&self.path, &path).await?;
        let mut variants = BTreeMap::new();
        for (variant, made) in &self.variants {
            let extension = crate::Format::of_mime(&made.mime).map_or("bin", crate::Format::extension);
            let target = registry.layout(&root, entry, &format!("{variant}.{extension}"));
            if disk.exists(&made.path).await? {
                disk.copy(&made.path, &target).await?;
                variants.insert(
                    variant.clone(),
                    MadeVariant {
                        path: target,
                        ..made.clone()
                    },
                );
            }
        }
        Ok(Self {
            path,
            variants,
            ..self.clone()
        })
    }

    /// Deletes the original and the variants. The entry's directory goes too when it is the
    /// entry's own, as in the default layout.
    pub(crate) async fn delete(&self, entry_id: &str) -> Result<()> {
        let disk = self.disk()?;
        disk.delete(&self.path).await?;
        for variant in self.variants.values() {
            disk.delete(&variant.path).await?;
        }
        if let Some((directory, _)) = self.path.rsplit_once('/')
            && directory.rsplit('/').next() == Some(entry_id)
        {
            disk.delete_directory(directory).await?;
        }
        Ok(())
    }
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

/// The extension of a stored original: the name's, in lowercase, when it is 1 to 10 characters of
/// `[a-z0-9]`, else the MIME type's, else `bin`.
pub(crate) fn storage_extension(name: &str, mime: &str) -> String {
    let from_name = name
        .rsplit_once('.')
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match from_name {
        Some(extension)
            if (1..=10).contains(&extension.len())
                && extension
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()) =>
        {
            extension
        }
        _ => extension_of_mime(mime).unwrap_or("bin").to_owned(),
    }
}

/// The MIME type of the first bytes of common formats.
pub(crate) fn sniff(bytes: &[u8]) -> Option<&'static str> {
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

/// The extensions that [`mime_of_name`] knows, and their MIME types. The first extension of a
/// MIME type is the one [`extension_of_mime`] gives.
const MIME_TYPES: [(&str, &str); 31] = [
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("gif", "image/gif"),
    ("webp", "image/webp"),
    ("avif", "image/avif"),
    ("svg", "image/svg+xml"),
    ("pdf", "application/pdf"),
    ("txt", "text/plain"),
    ("log", "text/plain"),
    ("md", "text/markdown"),
    ("markdown", "text/markdown"),
    ("csv", "text/csv"),
    ("json", "application/json"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("ogg", "audio/ogg"),
    ("zip", "application/zip"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("xls", "application/vnd.ms-excel"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odp", "application/vnd.oasis.opendocument.presentation"),
    ("epub", "application/epub+zip"),
];

/// The MIME type of a file name's extension, for files whose contents don't say.
pub(crate) fn mime_of_name(name: &str) -> Option<&'static str> {
    let (_, extension) = name.rsplit_once('.')?;
    let extension = extension.to_ascii_lowercase();
    MIME_TYPES
        .iter()
        .find(|(known, _)| *known == extension)
        .map(|(_, mime)| *mime)
}

/// The extension of a MIME type, for files whose names have none.
pub(crate) fn extension_of_mime(mime: &str) -> Option<&'static str> {
    let mime = mime.split(';').next().unwrap_or(mime).trim().to_ascii_lowercase();
    MIME_TYPES
        .iter()
        .find(|(_, known)| *known == mime)
        .map(|(extension, _)| *extension)
}

/// The MIME types that [`extension_of_mime`] knows, for the conformance tables.
#[cfg(test)]
pub(crate) fn known_mime_types() -> impl Iterator<Item = (&'static str, &'static str)> {
    MIME_TYPES.iter().copied()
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
        assert_eq!(mime_of(b"name,email\n", "contacts.csv"), "text/csv");
        assert_eq!(
            mime_of(b"PK\x03\x04....", "offer.docx"),
            "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
        );
        assert_eq!(mime_of(b"PK\x03\x04....", "archive"), "application/zip");
        assert_eq!(storage_extension("contacts.CSV", "text/csv"), "csv");
        assert_eq!(storage_extension("README", "text/markdown"), "md");
        assert_eq!(storage_extension("photo.jpeg?x", "image/jpeg"), "jpg");
        assert_eq!(storage_extension("blob", "application/x-unknown"), "bin");
    }
}

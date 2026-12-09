use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

/// What an entry is, whatever its source: an uploaded MP4 and a YouTube video are both `Video`.
/// Folder rules accept kinds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS), ts(export, rename_all = "snake_case"))]
pub enum Kind {
    /// A raster or vector image.
    Image,
    /// A video file, or a video on YouTube or Vimeo.
    Video,
    /// An audio file, or a track on a music service.
    Audio,
    /// A PDF.
    Pdf,
    /// A text document, such as a Word or OpenDocument file.
    Document,
    /// A spreadsheet, such as an Excel or CSV file.
    Spreadsheet,
    /// A presentation.
    Presentation,
    /// An archive, such as a ZIP file.
    Archive,
    /// Plain text, Markdown, or code.
    Text,
    /// A link to a web page or to an ID in another app.
    Link,
    /// A model of the app, placed in a folder.
    Record,
    /// Anything else.
    #[default]
    Other,
}

impl Kind {
    /// Every kind.
    pub const ALL: [Self; 12] = [
        Self::Image,
        Self::Video,
        Self::Audio,
        Self::Pdf,
        Self::Document,
        Self::Spreadsheet,
        Self::Presentation,
        Self::Archive,
        Self::Text,
        Self::Link,
        Self::Record,
        Self::Other,
    ];

    /// The kind of a file with this MIME type.
    pub fn of_mime(mime: &str) -> Self {
        let mime = mime.split(';').next().unwrap_or(mime).trim().to_ascii_lowercase();
        let (top, sub) = mime.split_once('/').unwrap_or((mime.as_str(), ""));
        match (top, sub) {
            ("image", _) => Self::Image,
            ("video", _) => Self::Video,
            ("audio", _) => Self::Audio,
            (_, "pdf") => Self::Pdf,
            (_, "zip" | "x-zip-compressed" | "x-tar" | "gzip" | "x-7z-compressed" | "x-rar-compressed" | "vnd.rar") => {
                Self::Archive
            }
            (_, "csv") => Self::Spreadsheet,
            (_, sub) if sub.contains("spreadsheet") || sub.contains("ms-excel") => Self::Spreadsheet,
            (_, sub) if sub.contains("presentation") || sub.contains("ms-powerpoint") => Self::Presentation,
            (_, sub) if sub.contains("wordprocessing") || sub == "msword" || sub == "rtf" => Self::Document,
            ("text", _) | (_, "json" | "xml" | "javascript" | "markdown") => Self::Text,
            _ => Self::Other,
        }
    }

    /// The kind of a file with this extension, for files whose contents give no type, such as CSV.
    pub fn of_extension(extension: &str) -> Self {
        match extension.to_ascii_lowercase().as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "svg" | "bmp" | "heic" | "tif" | "tiff" => Self::Image,
            "mp4" | "mov" | "webm" | "mkv" | "avi" | "m4v" => Self::Video,
            "mp3" | "wav" | "ogg" | "flac" | "m4a" | "aac" | "opus" => Self::Audio,
            "pdf" => Self::Pdf,
            "doc" | "docx" | "odt" | "rtf" | "pages" => Self::Document,
            "xls" | "xlsx" | "ods" | "csv" | "tsv" | "numbers" => Self::Spreadsheet,
            "ppt" | "pptx" | "odp" | "key" => Self::Presentation,
            "zip" | "tar" | "gz" | "tgz" | "7z" | "rar" => Self::Archive,
            "txt" | "md" | "markdown" | "json" | "xml" | "yaml" | "yml" | "toml" | "log" => Self::Text,
            _ => Self::Other,
        }
    }

    /// The kind of a file: from its MIME type, and from the extension of `name` when the MIME
    /// type gives [`Other`](Self::Other). Apps can replace this with
    /// [`CabinetServiceProvider::kind_of`](crate::CabinetServiceProvider::kind_of).
    pub fn detect(mime: &str, name: &str) -> Self {
        match (Self::of_mime(mime), name.rsplit_once('.')) {
            (Self::Other, Some((_, extension))) => Self::of_extension(extension),
            (kind, _) => kind,
        }
    }

    /// The name in JSON and in the database, such as `"image"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::Pdf => "pdf",
            Self::Document => "document",
            Self::Spreadsheet => "spreadsheet",
            Self::Presentation => "presentation",
            Self::Archive => "archive",
            Self::Text => "text",
            Self::Link => "link",
            Self::Record => "record",
            Self::Other => "other",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Kind {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, ()> {
        Self::ALL.into_iter().find(|kind| kind.as_str() == text).ok_or(())
    }
}

#[cfg(test)]
mod tests {
    use super::Kind;

    #[test]
    fn kinds_from_mime_types() {
        assert_eq!(Kind::of_mime("image/png"), Kind::Image);
        assert_eq!(Kind::of_mime("video/mp4; codecs=avc1"), Kind::Video);
        assert_eq!(Kind::of_mime("application/pdf"), Kind::Pdf);
        assert_eq!(Kind::of_mime("application/zip"), Kind::Archive);
        assert_eq!(
            Kind::of_mime("application/vnd.openxmlformats-officedocument.spreadsheetml.sheet"),
            Kind::Spreadsheet
        );
        assert_eq!(
            Kind::of_mime("application/vnd.openxmlformats-officedocument.wordprocessingml.document"),
            Kind::Document
        );
        assert_eq!(Kind::of_mime("text/plain"), Kind::Text);
        assert_eq!(Kind::of_mime("application/octet-stream"), Kind::Other);
    }

    #[test]
    fn kinds_round_trip_as_text() {
        for kind in Kind::ALL {
            assert_eq!(kind.as_str().parse::<Kind>(), Ok(kind));
        }
    }
}

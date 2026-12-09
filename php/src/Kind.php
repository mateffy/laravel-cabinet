<?php

namespace Cabinet;

/**
 * What an entry is, whatever its source: an uploaded MP4 and a YouTube video are both `Video`.
 */
enum Kind: string
{
    case Image = 'image';
    case Video = 'video';
    case Audio = 'audio';
    case Pdf = 'pdf';
    case Document = 'document';
    case Spreadsheet = 'spreadsheet';
    case Presentation = 'presentation';
    case Archive = 'archive';
    case Text = 'text';
    case Link = 'link';
    case Record = 'record';
    case Other = 'other';

    /** The kind of a file with this MIME type. As the Rust reference `Kind::of_mime`. */
    public static function ofMime(string $mime): self
    {
        $mime = strtolower(trim(explode(';', $mime, 2)[0]));
        [$top, $sub] = str_contains($mime, '/') ? explode('/', $mime, 2) : [$mime, ''];

        return match (true) {
            $top === 'image' => self::Image,
            $top === 'video' => self::Video,
            $top === 'audio' => self::Audio,
            $sub === 'pdf' => self::Pdf,
            in_array($sub, ['zip', 'x-zip-compressed', 'x-tar', 'gzip', 'x-7z-compressed', 'x-rar-compressed', 'vnd.rar'], true) => self::Archive,
            $sub === 'csv' => self::Spreadsheet,
            str_contains($sub, 'spreadsheet') || str_contains($sub, 'ms-excel') => self::Spreadsheet,
            str_contains($sub, 'presentation') || str_contains($sub, 'ms-powerpoint') => self::Presentation,
            str_contains($sub, 'wordprocessing') || $sub === 'msword' || $sub === 'rtf' => self::Document,
            $top === 'text' || in_array($sub, ['json', 'xml', 'javascript', 'markdown'], true) => self::Text,
            default => self::Other,
        };
    }

    /** The kind of a file with this extension. As the Rust reference `Kind::of_extension`. */
    public static function ofExtension(string $extension): self
    {
        return match (strtolower($extension)) {
            'png', 'jpg', 'jpeg', 'gif', 'webp', 'avif', 'svg', 'bmp', 'heic', 'tif', 'tiff' => self::Image,
            'mp4', 'mov', 'webm', 'mkv', 'avi', 'm4v' => self::Video,
            'mp3', 'wav', 'ogg', 'flac', 'm4a', 'aac', 'opus' => self::Audio,
            'pdf' => self::Pdf,
            'doc', 'docx', 'odt', 'rtf', 'pages' => self::Document,
            'xls', 'xlsx', 'ods', 'csv', 'tsv', 'numbers' => self::Spreadsheet,
            'ppt', 'pptx', 'odp', 'key' => self::Presentation,
            'zip', 'tar', 'gz', 'tgz', '7z', 'rar' => self::Archive,
            'txt', 'md', 'markdown', 'json', 'xml', 'yaml', 'yml', 'toml', 'log' => self::Text,
            default => self::Other,
        };
    }

    /** The kind of a file: from its MIME type, and from the extension of its name when the type gives `other`. */
    public static function ofFile(string $mime, string $name): self
    {
        $kind = self::ofMime($mime);
        if ($kind === self::Other && str_contains($name, '.')) {
            $kind = self::ofExtension(substr($name, strrpos($name, '.') + 1));
        }

        return $kind;
    }
}

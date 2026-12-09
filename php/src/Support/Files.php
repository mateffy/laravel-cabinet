<?php

namespace Cabinet\Support;

use Cabinet\FolderPath;

/**
 * File names and types. As the Rust reference `clean_file_name`, `title_name`, `sniff` and
 * `mime_of_name` in `src/file.rs`.
 */
final class Files
{
    /** A file name to show and store: no path, no control characters, at most 255 bytes. */
    public static function cleanName(string $name): string
    {
        $parts = preg_split('/[\/\\\\]/', $name) ?: [$name];
        $base = (string) end($parts);
        $cleaned = preg_replace('/\p{Cc}/u', '', $base) ?? '';
        $cleaned = ltrim(FolderPath::trimUnicode($cleaned), '.');
        if ($cleaned === '') {
            return 'file';
        }

        return strlen($cleaned) <= FolderPath::MAX_NAME ? $cleaned : mb_strcut($cleaned, 0, FolderPath::MAX_NAME, 'UTF-8');
    }

    /** A name to show from a title: slashes become `∕`, which reads the same. */
    public static function titleName(string $title): string
    {
        return self::cleanName(str_replace(['/', '\\'], "\u{2215}", $title));
    }

    /** The lowercase extension of `name` when it has 1 to 10 characters of `[a-z0-9]`. */
    public static function extension(string $name): ?string
    {
        $dot = strrpos($name, '.');
        if ($dot === false) {
            return null;
        }
        $extension = strtolower(substr($name, $dot + 1));

        return preg_match('/^[a-z0-9]{1,10}$/', $extension) === 1 ? $extension : null;
    }

    /** The extension of the file that stores an original of `name` with `mime`. */
    public static function storedExtension(string $name, string $mime): string
    {
        return self::extension($name) ?? self::extensionOfMime($mime) ?? 'bin';
    }

    /** The MIME type of the first bytes of common formats. */
    public static function sniff(string $bytes): ?string
    {
        if (strlen($bytes) >= 12 && str_starts_with($bytes, 'RIFF') && substr($bytes, 8, 4) === 'WEBP') {
            return 'image/webp';
        }
        if (strlen($bytes) >= 12 && substr($bytes, 4, 4) === 'ftyp') {
            return substr($bytes, 8, 4) === 'avif' ? 'image/avif' : 'video/mp4';
        }
        $signatures = [
            "\x89PNG\r\n\x1a\n" => 'image/png',
            "\xff\xd8\xff" => 'image/jpeg',
            'GIF87a' => 'image/gif',
            'GIF89a' => 'image/gif',
            '%PDF-' => 'application/pdf',
            "PK\x03\x04" => 'application/zip',
            "\x1a\x45\xdf\xa3" => 'video/webm',
            'ID3' => 'audio/mpeg',
            'OggS' => 'audio/ogg',
        ];
        foreach ($signatures as $signature => $mime) {
            if (str_starts_with($bytes, (string) $signature)) {
                return $mime;
            }
        }

        return null;
    }

    /** The MIME type of a file name's extension, for files whose contents do not say. */
    public static function mimeOfName(string $name): ?string
    {
        $dot = strrpos($name, '.');
        if ($dot === false) {
            return null;
        }

        return self::NAMES[strtolower(substr($name, $dot + 1))] ?? null;
    }

    /**
     * The MIME type of a file: from its first bytes, and from its name when the bytes do not
     * say, or when they say that it is a ZIP file, which many formats are, such as DOCX. As the
     * Rust reference `mime_of`.
     */
    public static function mimeOf(string $head, string $name): string
    {
        $sniffed = self::sniff($head);
        $named = self::mimeOfName($name);
        if ($named !== null && ($sniffed === null || $sniffed === 'application/zip')) {
            return $named;
        }

        return $sniffed ?? 'application/octet-stream';
    }

    /** The first extension of a MIME type in the table of `mimeOfName`. */
    public static function extensionOfMime(string $mime): ?string
    {
        $extension = array_search(strtolower(trim(explode(';', $mime, 2)[0])), self::NAMES, true);

        return $extension === false ? null : $extension;
    }

    /** The extensions that `mimeOfName` knows, and their MIME types. As the Rust reference `MIME_TYPES`. */
    private const NAMES = [
        'png' => 'image/png',
        'jpg' => 'image/jpeg',
        'jpeg' => 'image/jpeg',
        'gif' => 'image/gif',
        'webp' => 'image/webp',
        'avif' => 'image/avif',
        'svg' => 'image/svg+xml',
        'pdf' => 'application/pdf',
        'txt' => 'text/plain',
        'log' => 'text/plain',
        'md' => 'text/markdown',
        'markdown' => 'text/markdown',
        'csv' => 'text/csv',
        'json' => 'application/json',
        'mp4' => 'video/mp4',
        'webm' => 'video/webm',
        'mov' => 'video/quicktime',
        'mp3' => 'audio/mpeg',
        'wav' => 'audio/wav',
        'ogg' => 'audio/ogg',
        'zip' => 'application/zip',
        'doc' => 'application/msword',
        'docx' => 'application/vnd.openxmlformats-officedocument.wordprocessingml.document',
        'xls' => 'application/vnd.ms-excel',
        'xlsx' => 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
        'ppt' => 'application/vnd.ms-powerpoint',
        'pptx' => 'application/vnd.openxmlformats-officedocument.presentationml.presentation',
        'odt' => 'application/vnd.oasis.opendocument.text',
        'ods' => 'application/vnd.oasis.opendocument.spreadsheet',
        'odp' => 'application/vnd.oasis.opendocument.presentation',
        'epub' => 'application/epub+zip',
    ];
}

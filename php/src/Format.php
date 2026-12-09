<?php

namespace Cabinet;

/** An image format of a variant. */
enum Format: string
{
    case Webp = 'webp';
    case Jpeg = 'jpeg';
    case Png = 'png';
    /** URL transformers make AVIF; the native transformer falls back to WebP. */
    case Avif = 'avif';

    /** The file extension, such as `webp`. */
    public function extension(): string
    {
        return match ($this) {
            self::Webp => 'webp',
            self::Jpeg => 'jpg',
            self::Png => 'png',
            self::Avif => 'avif',
        };
    }

    public function mime(): string
    {
        return "image/{$this->value}";
    }

    /** The format of an image with this MIME type. */
    public static function ofMime(string $mime): ?self
    {
        return match (trim(explode(';', $mime, 2)[0])) {
            'image/webp' => self::Webp,
            'image/jpeg', 'image/jpg' => self::Jpeg,
            'image/png' => self::Png,
            'image/avif' => self::Avif,
            default => null,
        };
    }
}

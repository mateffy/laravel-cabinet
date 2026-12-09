<?php

namespace Cabinet\Transformers;

use Cabinet\Fit;
use Cabinet\Format;
use Cabinet\Spec;
use Cabinet\Support\Files;
use Intervention\Image\Drivers\Gd\Driver as GdDriver;
use Intervention\Image\Drivers\Imagick\Driver as ImagickDriver;
use Intervention\Image\ImageManager;
use Intervention\Image\Interfaces\DriverInterface;
use Throwable;

/**
 * Variants made in the app with Intervention Image 3, and stored next to the original. It reads
 * PNG, JPEG, WebP and GIF, and writes PNG, JPEG and WebP. AVIF falls back to WebP. Images of
 * more than `maxPixels` (40 megapixels by default) are not resized. As the Rust reference
 * `src/transform/native.rs`.
 */
final class Native implements Transformer
{
    public function __construct(
        private int $maxPixels = 40_000_000,
        private ?DriverInterface $driver = null,
    ) {}

    /** Does not resize images of more than `pixels`. */
    public function maxPixels(int $pixels): self
    {
        $this->maxPixels = $pixels;

        return $this;
    }

    public function url(Original $original, Spec $spec): ?string
    {
        return null;
    }

    public function make(string $bytes, Spec $spec): ?Made
    {
        $original = match (Files::sniff($bytes)) {
            'image/png', 'image/gif' => Format::Png,
            'image/jpeg' => Format::Jpeg,
            'image/webp' => Format::Webp,
            default => null,
        };
        if ($original === null) {
            return null;
        }
        $size = @getimagesizefromstring($bytes);
        if ($size === false || $size[0] < 1 || $size[1] < 1 || $size[0] * $size[1] > $this->maxPixels) {
            return null;
        }
        try {
            $image = (new ImageManager($this->driver ?? self::defaultDriver()))->read($bytes);
        } catch (Throwable) {
            return null;
        }

        [$scaled, $cropped] = $spec->targetSize($image->width(), $image->height());
        $image->resize($scaled[0], $scaled[1]);
        if ($spec->fit === Fit::Cover && $scaled !== $cropped) {
            $image->crop($cropped[0], $cropped[1], intdiv($scaled[0] - $cropped[0], 2), intdiv($scaled[1] - $cropped[1], 2));
        }

        $output = $spec->outputFormat($original);
        if ($output === Format::Avif) {
            $output = Format::Webp;
        }
        $quality = $spec->quality ?? Spec::DEFAULT_QUALITY;
        $encoded = match ($output) {
            Format::Jpeg => $image->toJpeg(quality: $quality),
            Format::Png => $image->toPng(),
            default => $image->toWebp(quality: $quality),
        };

        return new Made((string) $encoded, $output, $image->width(), $image->height());
    }

    public function makesFiles(): bool
    {
        return true;
    }

    private static function defaultDriver(): DriverInterface
    {
        return extension_loaded('gd') ? new GdDriver : new ImagickDriver;
    }
}

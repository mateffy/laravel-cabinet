<?php

namespace Cabinet;

/**
 * How to make a variant, independent of the transformer that makes it. As the Rust reference `Spec`.
 */
final class Spec
{
    public const DEFAULT_QUALITY = 82;

    public function __construct(
        public readonly ?int $width = null,
        public readonly ?int $height = null,
        public readonly Fit $fit = Fit::Contain,
        public readonly ?Format $format = null,
        public readonly ?int $quality = null,
    ) {}

    /** The original size and format. */
    public static function original(): self
    {
        return new self;
    }

    /** Exactly `width` × `height`: scale to cover, then crop the center. */
    public static function cover(int $width, int $height): self
    {
        return new self($width, $height, Fit::Cover);
    }

    /** Fits in `width` × `height`, and keeps the aspect ratio. */
    public static function contain(int $width, int $height): self
    {
        return new self($width, $height, Fit::Contain);
    }

    /** Exactly `width` × `height`: stretches. */
    public static function fill(int $width, int $height): self
    {
        return new self($width, $height, Fit::Fill);
    }

    /** Width `width`; the height keeps the aspect ratio. */
    public static function width(int $width): self
    {
        return new self($width, null, Fit::Contain);
    }

    /** Height `height`; the width keeps the aspect ratio. */
    public static function height(int $height): self
    {
        return new self(null, $height, Fit::Contain);
    }

    public function withFormat(?Format $format): self
    {
        return new self($this->width, $this->height, $this->fit, $format, $this->quality);
    }

    public function withQuality(?int $quality): self
    {
        return new self($this->width, $this->height, $this->fit, $this->format, $quality === null ? null : max(1, min(100, $quality)));
    }

    /** The format of the variant of an original in `original`. */
    public function outputFormat(?Format $original): Format
    {
        return $this->format ?? $original ?? Format::Png;
    }

    /**
     * The size of an image of `width` × `height` with this spec: before cropping, and after.
     * `contain`, `width` and `height` never enlarge an image; `cover` and `fill` give the exact
     * size. As the Rust reference `target_size` in `src/transform/mod.rs`.
     *
     * @return array{0: array{0: int, 1: int}, 1: array{0: int, 1: int}}
     */
    public function targetSize(int $width, int $height): array
    {
        $w = (float) max($width, 1);
        $h = (float) max($height, 1);
        $size = fn (float $value): int => (int) max(1.0, min((float) 4294967295, self::roundHalfAwayFromZero($value)));

        if ($this->width !== null && $this->height === null) {
            if ($this->width < $width) {
                $scaled = [$this->width, $size($h * $this->width / $w)];

                return [$scaled, $scaled];
            }

            return [[$width, $height], [$width, $height]];
        }
        if ($this->width === null && $this->height !== null) {
            if ($this->height < $height) {
                $scaled = [$size($w * $this->height / $h), $this->height];

                return [$scaled, $scaled];
            }

            return [[$width, $height], [$width, $height]];
        }
        if ($this->width === null || $this->height === null) {
            return [[$width, $height], [$width, $height]];
        }

        [$tw, $th] = [$this->width, $this->height];

        return match ($this->fit) {
            Fit::Fill => [[$tw, $th], [$tw, $th]],
            Fit::Contain => (function () use ($tw, $th, $w, $h, $size) {
                $scale = min($tw / $w, $th / $h, 1.0);
                $scaled = [$size($w * $scale), $size($h * $scale)];

                return [$scaled, $scaled];
            })(),
            Fit::Cover => (function () use ($tw, $th, $w, $h, $size) {
                $scale = max($tw / $w, $th / $h);

                return [[$size($w * $scale), $size($h * $scale)], [$tw, $th]];
            })(),
        };
    }

    private static function roundHalfAwayFromZero(float $value): float
    {
        return round($value, 0, PHP_ROUND_HALF_UP);
    }
}

<?php

namespace Cabinet\Attributes;

use Attribute;
use Cabinet\Format;
use Cabinet\Spec;
use InvalidArgumentException;

/**
 * Declares the size of an image variant on a case of a `Variants` enum. Give one size, or none
 * to keep the original size.
 *
 * ```php
 * #[Variant(cover: [320, 320], format: Format::Webp)]
 * case Thumb = 'thumb';
 * #[Variant(width: 1920, quality: 80)]
 * case Large = 'large';
 * ```
 */
#[Attribute(Attribute::TARGET_CLASS_CONSTANT)]
final class Variant
{
    /**
     * @param  array{0: int, 1: int}|null  $cover  Exactly `w × h`: scale to cover, then crop the center.
     * @param  array{0: int, 1: int}|null  $contain  Fits in `w × h`.
     * @param  array{0: int, 1: int}|null  $fill  Exactly `w × h`: stretches.
     * @param  int|null  $width  Width `w`; the height keeps the aspect ratio.
     * @param  int|null  $height  Height `h`; the width keeps the aspect ratio.
     * @param  Format|null  $format  The format. By default the format of the original.
     * @param  int|null  $quality  1 to 100. By default 82.
     */
    public function __construct(
        public readonly ?array $cover = null,
        public readonly ?array $contain = null,
        public readonly ?array $fill = null,
        public readonly ?int $width = null,
        public readonly ?int $height = null,
        public readonly ?Format $format = null,
        public readonly ?int $quality = null,
    ) {}

    public function spec(): Spec
    {
        $sizes = array_filter([
            'cover' => $this->cover,
            'contain' => $this->contain,
            'fill' => $this->fill,
            'width' => $this->width,
            'height' => $this->height,
        ], fn ($size) => $size !== null);
        if (count($sizes) > 1) {
            throw new InvalidArgumentException('a variant has one size: cover, contain, fill, width, or height');
        }
        $box = fn (array $size): array => [(int) ($size[0] ?? 0), (int) ($size[1] ?? 0)];
        $spec = match (array_key_first($sizes)) {
            'cover' => Spec::cover(...$box($this->cover)),
            'contain' => Spec::contain(...$box($this->contain)),
            'fill' => Spec::fill(...$box($this->fill)),
            'width' => Spec::width($this->width),
            'height' => Spec::height($this->height),
            default => Spec::original(),
        };

        return $spec->withFormat($this->format)->withQuality($this->quality);
    }
}

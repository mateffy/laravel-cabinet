<?php

namespace Cabinet\Attributes;

use Attribute;
use Cabinet\Kind;
use Cabinet\OnDelete;
use Cabinet\Rules;

/**
 * Declares a role on a case of a `References` enum.
 *
 * ```php
 * #[Reference(one: true, accepts: [Kind::Image], onDelete: OnDelete::Restrict)]
 * case Cover = 'cover';
 * #[Reference(accepts: [Kind::Image, Kind::Video], max: 20)]
 * case Gallery = 'gallery';
 * ```
 */
#[Attribute(Attribute::TARGET_CLASS_CONSTANT)]
final class Reference
{
    /**
     * @param  bool  $one  The role holds one entry. By default it holds an ordered list.
     * @param  array<Kind|string>  $accepts  The kinds it accepts. Empty means all kinds.
     * @param  array<string|class-string>  $sources  The sources it accepts. Empty means all.
     * @param  int|null  $max_megabytes  The largest file it accepts.
     * @param  int|null  $max  The most entries, for a list.
     * @param  OnDelete  $onDelete  What deleting a referenced entry does.
     */
    public function __construct(
        public readonly bool $one = false,
        public readonly array $accepts = [],
        public readonly array $sources = [],
        public readonly ?int $max_megabytes = null,
        public readonly ?int $max = null,
        public readonly OnDelete $onDelete = OnDelete::Detach,
    ) {}

    public function rules(): Rules
    {
        return Rules::make($this->accepts, $this->sources, $this->max_megabytes, $this->one);
    }
}

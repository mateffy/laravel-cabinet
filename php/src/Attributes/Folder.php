<?php

namespace Cabinet\Attributes;

use Attribute;
use BackedEnum;
use Cabinet\Kind;
use Cabinet\Rules;

/**
 * Declares a fixed folder on a case of a `Folders` enum.
 *
 * ```php
 * #[Folder(label: 'Contracts & letters', accepts: [Kind::Pdf], max_megabytes: 20)]
 * case Documents = 'documents';
 * ```
 */
#[Attribute(Attribute::TARGET_CLASS_CONSTANT)]
final class Folder
{
    /**
     * @param  string|null  $label  The name that the browser shows. By default the case's value, capitalized.
     * @param  array<Kind|string>  $accepts  The kinds it accepts. Empty means all kinds.
     * @param  array<string|class-string>  $sources  The sources it accepts, by name or by class. Empty means all.
     * @param  int|null  $max_megabytes  The largest file it accepts.
     * @param  bool  $single  The folder holds one entry. A new entry replaces the old entries.
     * @param  array<BackedEnum|string>  $variants  The variants that images in this folder get.
     * @param  string|null  $disk  The disk for new files in this folder, instead of `CABINET_DISK`.
     * @param  class-string<\Cabinet\FolderRule>|null  $validate  A custom check for new entries.
     */
    public function __construct(
        public readonly ?string $label = null,
        public readonly array $accepts = [],
        public readonly array $sources = [],
        public readonly ?int $max_megabytes = null,
        public readonly bool $single = false,
        public readonly array $variants = [],
        public readonly ?string $disk = null,
        public readonly ?string $validate = null,
    ) {}

    public function rules(): Rules
    {
        return Rules::make($this->accepts, $this->sources, $this->max_megabytes, $this->single, $this->variants);
    }
}

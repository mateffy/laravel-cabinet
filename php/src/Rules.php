<?php

namespace Cabinet;

use BackedEnum;
use JsonSerializable;

/**
 * What a folder or a role accepts, and which variants its images get. The empty rules accept anything.
 */
final class Rules implements JsonSerializable
{
    /**
     * @param  list<Kind>  $accepts  The kinds it accepts. Empty means any kind.
     * @param  list<string>  $sources  The sources it accepts, by name. Empty means any source.
     * @param  int|null  $maxBytes  The largest file it accepts.
     * @param  bool  $single  Whether it holds one entry at most.
     * @param  list<string>  $variants  The variants its images get, by name.
     */
    public function __construct(
        public readonly array $accepts = [],
        public readonly array $sources = [],
        public readonly ?int $maxBytes = null,
        public readonly bool $single = false,
        public readonly array $variants = [],
    ) {}

    /**
     * Rules from the arguments of an attribute or from code.
     *
     * @param  array<Kind|string>  $accepts
     * @param  array<string|class-string>  $sources  Source names, or classes of sources.
     * @param  array<BackedEnum|string>  $variants
     */
    public static function make(
        array $accepts = [],
        array $sources = [],
        ?int $maxMegabytes = null,
        bool $single = false,
        array $variants = [],
    ): self {
        return new self(
            accepts: array_values(array_map(fn (Kind|string $kind) => $kind instanceof Kind ? $kind : Kind::from($kind), $accepts)),
            sources: array_values(array_map(self::sourceName(...), $sources)),
            maxBytes: $maxMegabytes === null ? null : $maxMegabytes * 1024 * 1024,
            single: $single,
            variants: array_values(array_map(fn (BackedEnum|string $variant) => $variant instanceof BackedEnum ? (string) $variant->value : $variant, $variants)),
        );
    }

    /** Rules as stored in JSON, or `null` for none. */
    public static function fromArray(?array $rules): ?self
    {
        if ($rules === null) {
            return null;
        }

        return new self(
            accepts: array_values(array_filter(array_map(fn ($kind) => is_string($kind) ? Kind::tryFrom($kind) : null, (array) ($rules['accepts'] ?? [])))),
            sources: array_values(array_filter((array) ($rules['sources'] ?? []), 'is_string')),
            maxBytes: isset($rules['max_bytes']) && is_numeric($rules['max_bytes']) ? (int) $rules['max_bytes'] : null,
            single: (bool) ($rules['single'] ?? false),
            variants: array_values(array_filter((array) ($rules['variants'] ?? []), 'is_string')),
        );
    }

    private static function sourceName(string $source): string
    {
        if (class_exists($source) && is_subclass_of($source, Sources\Source::class)) {
            return app($source)->name();
        }

        return $source;
    }

    /**
     * Why these rules refuse an entry of `kind` from `source`, of `size` bytes if a file, or
     * `null` when they accept it. As the Rust reference `Rules::allows`, with the messages of
     * the specification.
     */
    public function refusal(Kind $kind, string $source, ?int $size): ?string
    {
        if ($this->accepts !== [] && ! in_array($kind, $this->accepts, true)) {
            $accepted = implode(', ', array_map(fn (Kind $kind) => $kind->value, $this->accepts));

            return "this folder accepts {$accepted}, not {$kind->value}";
        }
        if ($this->sources !== [] && ! in_array($source, $this->sources, true)) {
            return 'this folder accepts entries from '.implode(', ', $this->sources).", not from {$source}";
        }
        if ($this->maxBytes !== null && $size !== null && $size > $this->maxBytes) {
            return 'this folder accepts files of up to '.self::megabytes($this->maxBytes).' MB, and this file has '.self::megabytes($size).' MB';
        }

        return null;
    }

    public function allows(Kind $kind, string $source, ?int $size): bool
    {
        return $this->refusal($kind, $source, $size) === null;
    }

    /**
     * The rules that both allow: a user folder may narrow the rules of its fixed folder, but not
     * widen them. Lists without a common item keep the outer list.
     */
    public function narrow(self $inner): self
    {
        return new self(
            accepts: self::intersect($this->accepts, $inner->accepts),
            sources: self::intersect($this->sources, $inner->sources),
            maxBytes: match (true) {
                $this->maxBytes !== null && $inner->maxBytes !== null => min($this->maxBytes, $inner->maxBytes),
                default => $this->maxBytes ?? $inner->maxBytes,
            },
            single: $this->single || $inner->single,
            variants: $this->variants,
        );
    }

    public function isEmpty(): bool
    {
        return $this == new self;
    }

    /**
     * @template T
     *
     * @param  list<T>  $outer
     * @param  list<T>  $inner
     * @return list<T>
     */
    private static function intersect(array $outer, array $inner): array
    {
        if ($outer === []) {
            return $inner;
        }
        if ($inner === []) {
            return $outer;
        }
        $common = array_values(array_filter($outer, fn ($item) => in_array($item, $inner, true)));

        return $common === [] ? $outer : $common;
    }

    /** `bytes / 1048576` with one decimal place, rounded half up, in integer arithmetic as the Rust reference. */
    public static function megabytes(int $bytes): string
    {
        $tenths = intdiv($bytes * 10 + 524288, 1048576);

        return intdiv($tenths, 10).'.'.($tenths % 10);
    }

    /** @return array{accepts: list<string>, sources: list<string>, max_bytes: int|null, single: bool, variants: list<string>} */
    public function toArray(): array
    {
        return [
            'accepts' => array_map(fn (Kind $kind) => $kind->value, $this->accepts),
            'sources' => $this->sources,
            'max_bytes' => $this->maxBytes,
            'single' => $this->single,
            'variants' => $this->variants,
        ];
    }

    public function jsonSerialize(): array
    {
        return $this->toArray();
    }
}

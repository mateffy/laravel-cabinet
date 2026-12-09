<?php

namespace Cabinet\Support;

/** What a path is when code declares it: a structure folder, a model folder, or a fixed folder. */
final class Fixed
{
    private function __construct(
        public readonly string $kind,
        public readonly ?string $key = null,
        public readonly ?FixedFolder $folder = null,
    ) {}

    public static function structure(): self
    {
        return new self('structure');
    }

    public static function model(string $key): self
    {
        return new self('model', key: $key);
    }

    public static function folder(FixedFolder $folder): self
    {
        return new self('fixed', folder: $folder);
    }
}

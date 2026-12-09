<?php

namespace Cabinet;

use Illuminate\Database\Eloquent\Model;
use Illuminate\Http\UploadedFile;

/** What to add to a folder: an upload, bytes, a URL, an item of a source, or a record. */
final class Contents
{
    private function __construct(
        public readonly string $type,
        public readonly ?UploadedFile $upload = null,
        public readonly ?string $bytes = null,
        public readonly ?string $url = null,
        public readonly ?string $source = null,
        public readonly ?string $id = null,
        public readonly ?Model $record = null,
        public readonly ?string $name = null,
    ) {}

    /** An upload from a request. */
    public static function upload(UploadedFile $file, ?string $name = null): self
    {
        return new self('upload', upload: $file, name: $name);
    }

    /** Bytes, with a file name such as `report.csv`. */
    public static function bytes(string $name, string $bytes): self
    {
        return new self('bytes', bytes: $bytes, name: $name);
    }

    /** A URL or URI that a registered source recognizes. */
    public static function url(string $url, ?string $name = null): self
    {
        return new self('url', url: $url, name: $name);
    }

    /** The item `id` of a source, such as a YouTube video. */
    public static function external(string $source, string $id, ?string $name = null): self
    {
        return new self('external', source: $source, id: $id, name: $name);
    }

    /** A model of the app, placed in the folder. */
    public static function record(Model&Placeable $model): self
    {
        return new self('record', record: $model);
    }
}

<?php

namespace Cabinet\Connectors;

/**
 * One file or folder in an external system, before it becomes an entry. As the remote item of
 * specification section 9.2: the field names of {@see RemoteItem::toArray()} are fixed, because the
 * React package reads them.
 */
final class RemoteItem
{
    public function __construct(
        public readonly string $id,
        public readonly ?string $parent = null,
        public readonly string $name = '',
        public readonly bool $folder = false,
        public readonly \Cabinet\Kind $kind = \Cabinet\Kind::Other,
        public readonly ?string $mime = null,
        public readonly ?int $size = null,
        public readonly ?string $version = null,
        /** ISO 8601 in UTC, such as `2026-12-10T09:00:00Z`, not Unix seconds. */
        public readonly ?string $modified = null,
        public readonly ?string $webUrl = null,
    ) {}

    /** The item as specification section 9.2 gives it, without the fields of the connection. */
    public function toArray(): array
    {
        return [
            'id' => $this->id,
            'parent' => $this->parent,
            'name' => $this->name,
            'folder' => $this->folder,
            'kind' => $this->kind->value,
            'mime' => $this->mime,
            'size' => $this->size,
            'version' => $this->version,
            'modified' => $this->modified,
            'web_url' => $this->webUrl,
        ];
    }
}

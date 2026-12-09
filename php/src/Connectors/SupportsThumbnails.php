<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Connection;

/** A connector that gives thumbnails. Name the `thumbnails` capability too. */
interface SupportsThumbnails
{
    /** Thumbnail bytes of about `$size` pixels, or `null` when the item has none. */
    public function thumbnail(Connection $connection, string $id, int $size): ?RemoteThumbnail;
}

<?php

namespace Cabinet\Connectors;

/** The bytes of a remote thumbnail, and their MIME type. */
final class RemoteThumbnail
{
    public function __construct(
        public readonly string $bytes,
        public readonly string $mime,
    ) {}
}

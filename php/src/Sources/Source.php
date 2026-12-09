<?php

namespace Cabinet\Sources;

use Cabinet\ExternalInfo;
use Cabinet\Kind;
use Cabinet\Preview;

/**
 * A source of entries: it turns a URL into an item ID, and describes the item. It stores no
 * bytes. Extend {@see BaseSource} for the optional methods, and register it with
 * `Cabinet::source(new MySource)`.
 */
interface Source
{
    /** The name in the database, in JSON and in rules, such as `youtube`. At most 32 characters. */
    public function name(): string;

    /** The kind of an item. */
    public function kind(string $id): Kind;

    /** The ID in a URL that a user pasted, or `null` when it is not one of this source's. */
    public function parse(string $url): ?string;

    /** Whether `id`, given directly, is a valid ID of this source. */
    public function isValidId(string $id): bool;

    /** What can be found about the item. A failure does not stop the item from being added. */
    public function resolve(string $id): ExternalInfo;

    /** How the browser shows the item. */
    public function preview(string $id, ExternalInfo $info): Preview;
}

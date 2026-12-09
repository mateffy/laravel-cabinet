<?php

namespace Cabinet\Connectors;

use Cabinet\Models\Connection;

/**
 * Code that lists and reads files in an external system, such as SharePoint. The optional methods
 * are in the interfaces {@see SupportsThumbnails}, {@see SupportsChanges}, {@see SupportsFeeds},
 * {@see SupportsSearch} and {@see SupportsOauth}; a connector implements the ones it supports, and
 * names them in {@see Connector::capabilities()}. Register a connector with
 * `Cabinet::connector(new MyConnector)`.
 */
interface Connector
{
    /** The name in the database, in JSON and in rules, such as `graph`. At most 32 characters. */
    public function name(): string;

    /**
     * The optional methods that work.
     *
     * @return list<Capability>
     */
    public function capabilities(): array;

    /**
     * One page of items in a remote folder. `$folder` is the folder ID for a connector with
     * {@see UsesFolderIds}, else the path; `null` is the root of the connection. `$cursor` is the
     * cursor of the previous page.
     */
    public function list(Connection $connection, ?string $folder, ?string $cursor): RemotePage;

    /** One item, or `null` when it does not exist. */
    public function stat(Connection $connection, string $id): ?RemoteItem;

    /**
     * The bytes of an item, as a stream.
     *
     * @return resource
     */
    public function read(Connection $connection, string $id);
}

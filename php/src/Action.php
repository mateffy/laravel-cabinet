<?php

namespace Cabinet;

/** What a request to the HTTP API wants to do. The authorizer decides. */
enum Action: string
{
    /** List a folder, or show, download or preview an entry. */
    case View = 'view';
    /** Add an entry or a folder to a folder. */
    case Create = 'create';
    /** Rename, move or reorder an entry or a folder. */
    case Update = 'update';
    /** Delete an entry or a folder. */
    case Delete = 'delete';
    /** List, add, change or remove connections. */
    case Manage = 'manage';
    /** Run a server action. `Target::$action` has its name. */
    case Run = 'run';
}

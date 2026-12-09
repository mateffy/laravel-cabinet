<?php

use Cabinet\Connectors;
use Cabinet\Sources;

return [

    /*
    | The disk for new files, and the directory on it. Files go to
    | `{directory}/{entry id}/original.{ext}`, after the tenant prefix when there is one.
    */
    'disk' => env('CABINET_DISK', 'local'),

    'directory' => env('CABINET_DIRECTORY', 'cabinet'),

    /*
    | The database connection of the cabinet tables. `null` is the default connection. The
    | connection must not have a table prefix: the table names are fixed.
    */
    'connection' => env('CABINET_CONNECTION'),

    /*
    | The HTTP API that the React components use. With `CABINET_ROUTES=false`, register the
    | routes yourself with `Cabinet::routes()`. With the routes on, register an authorizer with
    | `Cabinet::authorize()`, or the app does not start.
    */
    'routes' => (bool) env('CABINET_ROUTES', true),

    'prefix' => env('CABINET_PREFIX', '/cabinet'),

    'middleware' => ['web'],

    'max_upload_megabytes' => (int) env('CABINET_MAX_UPLOAD_MEGABYTES', 100),

    /* How long temporary URLs to files work, in minutes. */
    'url_minutes' => (int) env('CABINET_URL_MINUTES', 60),

    /* Remote files: the largest file to copy, the sync schedule (`0` turns it off), and where OAuth goes back to. */
    'remote_max_megabytes' => (int) env('CABINET_REMOTE_MAX_MEGABYTES', 100),

    'sync_minutes' => (int) env('CABINET_SYNC_MINUTES', 15),

    'connected_url' => env('CABINET_CONNECTED_URL', '/'),

    /*
    | What the app declares: the `Variants` enum, the models (with folders, references or
    | records), fixed folders at a path (`'shared' => SharedFolder::class`), and the sources. You
    | can also call `Cabinet::model()`, `Cabinet::fixed()` and the others in a service provider.
    */
    'variants' => null,

    'models' => [],

    'fixed' => [],

    /*
    | The connectors of external systems: the seven built-in ones, unless the app replaces them.
    | Register your own with `Cabinet::connector(new MyConnector)`.
    */
    'connectors' => [
        Connectors\Graph::class,
        Connectors\Google::class,
        Connectors\Dropbox::class,
        Connectors\Files\Sftp::class,
        Connectors\Files\Ftp::class,
        Connectors\Files\Webdav::class,
        Connectors\Files\S3::class,
    ],

    'sources' => [
        Sources\Link::class,
        Sources\YouTube::class,
        Sources\Vimeo::class,
    ],

    /*
    | The transformer that makes image variants: `native` (Intervention Image, in the app),
    | `imgproxy`, `cloudflare`, or `null` for none. By default imgproxy or Cloudflare when their
    | keys are set, else native.
    */
    'transformer' => env('CABINET_IMGPROXY_URL') ? 'imgproxy' : (env('CABINET_CLOUDFLARE_ZONE') ? 'cloudflare' : 'native'),

    'imgproxy' => [
        'url' => env('CABINET_IMGPROXY_URL'),
        'key' => env('CABINET_IMGPROXY_KEY'),
        'salt' => env('CABINET_IMGPROXY_SALT'),
    ],

    'cloudflare' => [
        'zone' => env('CABINET_CLOUDFLARE_ZONE'),
    ],

    /* The keys of the connectors. */
    'graph' => [
        'client_id' => env('CABINET_GRAPH_CLIENT_ID'),
        'client_secret' => env('CABINET_GRAPH_CLIENT_SECRET'),
        'tenant' => env('CABINET_GRAPH_TENANT', 'common'),
    ],

    'dropbox' => [
        'key' => env('CABINET_DROPBOX_KEY'),
        'secret' => env('CABINET_DROPBOX_SECRET'),
    ],

    'google' => [
        'client_id' => env('CABINET_GOOGLE_CLIENT_ID'),
        'client_secret' => env('CABINET_GOOGLE_CLIENT_SECRET'),
    ],

];

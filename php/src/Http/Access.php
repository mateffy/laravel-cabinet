<?php

namespace Cabinet\Http;

use Cabinet\Action;
use Cabinet\Cabinet;
use Cabinet\Exceptions\Forbidden;
use Cabinet\FolderPath;
use Cabinet\Models\Connection;
use Cabinet\Models\Entry;
use Cabinet\Target;
use Illuminate\Contracts\Auth\Authenticatable;

/** Asks the authorizer of the app. Without one, everything is refused. */
final class Access
{
    public static function check(?Authenticatable $user, Action $action, FolderPath $folder, ?Entry $entry = null, ?string $name = null, ?Connection $connection = null): void
    {
        if (! self::allows($user, $action, $folder, $entry, $name, $connection)) {
            throw new Forbidden;
        }
    }

    public static function allows(?Authenticatable $user, Action $action, FolderPath $folder, ?Entry $entry = null, ?string $name = null, ?Connection $connection = null): bool
    {
        return app(Cabinet::class)->allows($user, $action, new Target($folder, $entry, $connection, $name));
    }
}

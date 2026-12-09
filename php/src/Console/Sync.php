<?php

namespace Cabinet\Console;

use Cabinet\Connectors\Remote;
use Cabinet\Exceptions\RemoteFailed;
use Cabinet\Models\Connection;
use Illuminate\Console\Command;

/**
 * Reads the change feeds, updates the copies of remote files, and copies the entries that are
 * still `pending` or `failed`. As specification section 9.7. `CABINET_SYNC_MINUTES` schedules it.
 */
final class Sync extends Command
{
    protected $signature = 'cabinet:sync';

    protected $description = 'Sync the connections: read the change feeds and copy remote files';

    public function handle(Remote $remote): int
    {
        foreach (Connection::query()->active()->orderBy('id')->get() as $connection) {
            try {
                $remote->sync($connection);
            } catch (RemoteFailed $error) {
                if ($error->authentication) {
                    $connection->markFailed($error->getMessage());
                    continue;
                }
                report($error);
                $this->components->warn("`{$connection->name}`: {$error->getMessage()}");
            }
        }
        $copied = $remote->copyPending();
        $this->components->success("{$copied} remote files are copied.");

        return self::SUCCESS;
    }
}

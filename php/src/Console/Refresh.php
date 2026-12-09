<?php

namespace Cabinet\Console;

use Cabinet\Models\Entry;
use Illuminate\Console\Command;

/** Asks sources again about their items, and updates the titles and URLs of records. */
final class Refresh extends Command
{
    protected $signature = 'cabinet:refresh';

    protected $description = 'Ask sources again about their items, and update the titles of records';

    public function handle(): int
    {
        $updated = 0;
        Entry::query()->whereNull('path')->whereNull('connection_id')->orderBy('id')
            ->each(function (Entry $entry) use (&$updated) {
                if ($entry->refreshInfo()) {
                    $updated++;
                }
            });
        $this->components->success("{$updated} entries are up to date.");

        return self::SUCCESS;
    }
}

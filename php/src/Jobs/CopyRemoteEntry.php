<?php

namespace Cabinet\Jobs;

use Cabinet\Connectors\Remote;
use Cabinet\Models\Entry;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;

/**
 * Copies the bytes of a remote entry with the layout of section 6, makes the variants, and sets
 * `sync_state` to `ready`. The copy records a failure itself, so the queue does not try again;
 * `cabinet:sync` retries the entry.
 */
final class CopyRemoteEntry implements ShouldQueue
{
    use Dispatchable;
    use InteractsWithQueue;
    use Queueable;
    use SerializesModels;

    public int $tries = 1;

    public function __construct(public readonly Entry $entry) {}

    public function handle(Remote $remote): void
    {
        $remote->copy($this->entry);
    }
}

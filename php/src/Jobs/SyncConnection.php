<?php

namespace Cabinet\Jobs;

use Cabinet\Connectors\Remote;
use Cabinet\Models\Connection;
use Illuminate\Bus\Queueable;
use Illuminate\Contracts\Queue\ShouldQueue;
use Illuminate\Foundation\Bus\Dispatchable;
use Illuminate\Queue\InteractsWithQueue;
use Illuminate\Queue\SerializesModels;

/** Syncs one connection now, as `POST /connections/{id}/sync` asks. */
final class SyncConnection implements ShouldQueue
{
    use Dispatchable;
    use InteractsWithQueue;
    use Queueable;
    use SerializesModels;

    public int $tries = 1;

    /** `$connection` is the queue connection of the trait, so the model is `$model`. */
    public function __construct(public readonly Connection $model) {}

    public function handle(Remote $remote): void
    {
        $remote->sync($this->model);
        $remote->copyPending($this->model);
    }
}

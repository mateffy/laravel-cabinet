<?php

namespace Cabinet\Console;

use Cabinet\Events\Unreferenced;
use Cabinet\Models\Reference;
use Illuminate\Console\Command;
use Illuminate\Database\Eloquent\Relations\Relation;

/** Removes the references of models that no longer exist. */
final class Clean extends Command
{
    protected $signature = 'cabinet:clean
        {--dry-run : Only list what would be removed}';

    protected $description = 'Remove the references of models that no longer exist';

    public function handle(): int
    {
        $dryRun = (bool) $this->option('dry-run');
        $models = Reference::query()->select(['model_type', 'model_key'])->distinct()
            ->orderBy('model_type')->orderBy('model_key')->toBase()->get();
        $gone = 0;
        foreach ($models as $model) {
            $class = Relation::getMorphedModel($model->model_type);
            if ($class === null || $class::query()->whereKey($model->model_key)->exists()) {
                continue;
            }
            if (! $dryRun) {
                $references = Reference::query()->where('model_type', $model->model_type)->where('model_key', $model->model_key)->get();
                foreach ($references as $reference) {
                    $reference->delete();
                    event(new Unreferenced($reference));
                }
            }
            $this->line("{$model->model_type} {$model->model_key}");
            $gone++;
        }
        $verb = $dryRun ? 'would lose' : 'lost';
        $this->components->success("{$gone} models that no longer exist {$verb} their references.");

        return self::SUCCESS;
    }
}

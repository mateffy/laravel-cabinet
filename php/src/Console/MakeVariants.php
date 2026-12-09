<?php

namespace Cabinet\Console;

use Cabinet\Cabinet;
use Cabinet\Kind;
use Cabinet\Models\Entry;
use Illuminate\Console\Command;

/** Makes the image variants that a transformer makes in the app, ahead of the first request. */
final class MakeVariants extends Command
{
    protected $signature = 'cabinet:variants
        {--variant= : Make only this variant, by name}
        {--fresh : Make them again, also the ones that exist}';

    protected $description = 'Make the image variants that the transformer makes in the app';

    public function handle(Cabinet $cabinet): int
    {
        if (! $cabinet->transformerInstance()?->makesFiles()) {
            $this->components->info('The transformer makes variants by URL; there is nothing to make in the app.');

            return self::SUCCESS;
        }
        $variant = $this->option('variant');
        if (is_string($variant)) {
            $cabinet->spec($variant);
        }
        $names = is_string($variant) ? [$variant] : array_map('strval', array_keys($cabinet->variantSpecs()));
        $made = 0;
        Entry::query()->where('kind', Kind::Image->value)->whereNotNull('path')->orderBy('id')
            ->each(function (Entry $image) use ($names, &$made) {
                if ($this->option('fresh')) {
                    $image->clearVariants();
                }
                foreach ($names as $name) {
                    if ($image->makeVariant($name) !== null) {
                        $made++;
                    }
                }
            });
        $this->components->success("{$made} variants are ready.");

        return self::SUCCESS;
    }
}

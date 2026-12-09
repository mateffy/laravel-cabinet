<?php

namespace Cabinet\Facades;

use Illuminate\Support\Facades\Facade;

/**
 * @method static \Cabinet\Cabinet variants(string $enum)
 * @method static \Cabinet\Cabinet variant(string $name, \Cabinet\Spec $spec)
 * @method static \Cabinet\Cabinet model(string $class)
 * @method static \Cabinet\Cabinet fixed(string $enum, string $base = '')
 * @method static \Cabinet\Cabinet source(\Cabinet\Sources\Source $source)
 * @method static \Cabinet\Cabinet transformer(?\Cabinet\Transformers\Transformer $transformer)
 * @method static \Cabinet\Cabinet authorize(\Closure|\Cabinet\Authorizer $authorizer)
 * @method static \Cabinet\Cabinet action(\Cabinet\Actions\ServerAction $action)
 * @method static \Cabinet\Cabinet removeAction(string $name)
 * @method static \Cabinet\Cabinet layoutUsing(?\Closure $layout)
 * @method static \Cabinet\Cabinet kindUsing(?\Closure $kind)
 * @method static \Cabinet\Cabinet extraUsing(?\Closure $extra)
 * @method static \Cabinet\Cabinet tenantPrefixUsing(?\Closure $prefix)
 * @method static void routes(?string $prefix = null)
 * @method static list<string> problems()
 *
 * @see \Cabinet\Cabinet
 */
final class Cabinet extends Facade
{
    protected static function getFacadeAccessor(): string
    {
        return \Cabinet\Cabinet::class;
    }
}

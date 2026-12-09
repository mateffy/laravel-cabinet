<?php

namespace Cabinet\Casts;

use Cabinet\Kind;
use Illuminate\Contracts\Database\Eloquent\CastsAttributes;
use Illuminate\Database\Eloquent\Model;

/**
 * The kind of an entry. A kind that this version does not know reads as `other`.
 *
 * @implements CastsAttributes<Kind, Kind|string>
 */
final class AsKind implements CastsAttributes
{
    public function get(Model $model, string $key, mixed $value, array $attributes): Kind
    {
        return is_string($value) ? (Kind::tryFrom($value) ?? Kind::Other) : Kind::Other;
    }

    public function set(Model $model, string $key, mixed $value, array $attributes): string
    {
        return $value instanceof Kind ? $value->value : (string) $value;
    }
}

<?php

namespace Cabinet\Casts;

use Cabinet\Support\Json as Encoder;
use Illuminate\Contracts\Database\Eloquent\CastsAttributes;
use Illuminate\Database\Eloquent\Model;

/**
 * JSON columns as cabinet writes them: without escaped slashes and Unicode. With the `object`
 * argument, an empty array is written as `{}`.
 *
 * @implements CastsAttributes<array|null, array|null>
 */
final class Json implements CastsAttributes
{
    public function __construct(private readonly ?string $shape = null) {}

    public function get(Model $model, string $key, mixed $value, array $attributes): ?array
    {
        if ($value === null) {
            return null;
        }
        $decoded = is_string($value) ? json_decode($value, true) : $value;

        return is_array($decoded) ? $decoded : null;
    }

    public function set(Model $model, string $key, mixed $value, array $attributes): ?string
    {
        if ($value === null) {
            return null;
        }
        if ($value instanceof \JsonSerializable) {
            $value = $value->jsonSerialize();
        }

        return Encoder::encode($value, $this->shape === 'object');
    }
}

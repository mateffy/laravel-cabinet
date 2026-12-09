<?php

namespace Cabinet\Support;

/** JSON as cabinet writes it: without escaped slashes and without escaped Unicode. */
final class Json
{
    public const FLAGS = JSON_UNESCAPED_SLASHES | JSON_UNESCAPED_UNICODE | JSON_PRESERVE_ZERO_FRACTION;

    /** Encodes `value`. An empty array is `{}` when `object` is true. */
    public static function encode(mixed $value, bool $object = false): string
    {
        if ($object && $value === []) {
            return '{}';
        }

        return json_encode($value, self::FLAGS | JSON_THROW_ON_ERROR);
    }

    /** An empty map as `{}` in JSON, else the map. */
    public static function map(array $value): array|object
    {
        return $value === [] ? new \stdClass : $value;
    }
}

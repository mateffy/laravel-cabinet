<?php

namespace Cabinet\Support;

use BackedEnum;
use ReflectionEnumBackedCase;

/** Reads the attributes of enum cases, once per case. */
final class Enums
{
    /** @var array<string, object|null> */
    private static array $cache = [];

    /**
     * The attribute `attribute` on `case`, or `null`.
     *
     * @template T of object
     *
     * @param  class-string<T>  $attribute
     * @return T|null
     */
    public static function attribute(BackedEnum $case, string $attribute): ?object
    {
        $key = $case::class.'::'.$case->name.'@'.$attribute;
        if (! array_key_exists($key, self::$cache)) {
            $found = (new ReflectionEnumBackedCase($case, $case->name))->getAttributes($attribute);
            self::$cache[$key] = $found === [] ? null : $found[0]->newInstance();
        }

        return self::$cache[$key];
    }

    /** `crm-contacts` → `Crm contacts`: a label for a folder that code declares without one. */
    public static function titleCase(string $segment): string
    {
        $words = str_replace(['-', '_'], ' ', $segment);

        return $words === '' ? '' : mb_strtoupper(mb_substr($words, 0, 1)).mb_substr($words, 1);
    }
}

<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/Json.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

/**
 * @internal Reading the API's JSON into typed values, tolerantly: the generated `fromArray()` call these. A member of
 * an unexpected type becomes the type's empty value rather than an error; an enum value this SDK does not know stays a
 * string; unknown members stay in `toArray()`.
 */
final class Json
{
    public static function decode(string $text): mixed
    {
        if ($text === '') {
            return null;
        }
        try {
            return json_decode($text, true, 512, JSON_BIGINT_AS_STRING | JSON_THROW_ON_ERROR);
        } catch (\JsonException) {
            return null;
        }
    }

    public static function asString(mixed $value): string
    {
        return self::asStringOrNull($value) ?? '';
    }

    public static function asStringOrNull(mixed $value): ?string
    {
        if (is_string($value)) {
            return $value;
        }
        if (is_int($value) || is_float($value)) {
            return (string) $value;
        }
        if (is_bool($value)) {
            return $value ? 'true' : 'false';
        }

        return null;
    }

    public static function asInt(mixed $value): int
    {
        return self::asIntOrNull($value) ?? 0;
    }

    public static function asIntOrNull(mixed $value): ?int
    {
        if (is_int($value)) {
            return $value;
        }
        if (is_float($value) || (is_string($value) && is_numeric($value))) {
            return (int) $value;
        }

        return null;
    }

    public static function asFloat(mixed $value): float
    {
        return self::asFloatOrNull($value) ?? 0.0;
    }

    public static function asFloatOrNull(mixed $value): ?float
    {
        if (is_int($value) || is_float($value) || (is_string($value) && is_numeric($value))) {
            return (float) $value;
        }

        return null;
    }

    public static function asBool(mixed $value): bool
    {
        return self::asBoolOrNull($value) ?? false;
    }

    public static function asBoolOrNull(mixed $value): ?bool
    {
        return is_bool($value) ? $value : null;
    }

    /**
     * @return array<string, mixed>
     */
    public static function asObject(mixed $value): array
    {
        return self::asObjectOrNull($value) ?? [];
    }

    /**
     * @return array<string, mixed>|null
     */
    public static function asObjectOrNull(mixed $value): ?array
    {
        if (!is_array($value)) {
            return null;
        }
        $out = [];
        foreach ($value as $key => $member) {
            $out[(string) $key] = $member;
        }

        return $out;
    }

    /**
     * @template T
     *
     * @param \Closure(mixed): T $item
     *
     * @return list<T>
     */
    public static function asList(mixed $value, \Closure $item): array
    {
        return self::asListOrNull($value, $item) ?? [];
    }

    /**
     * @template T
     *
     * @param \Closure(mixed): T $item
     *
     * @return list<T>|null
     */
    public static function asListOrNull(mixed $value, \Closure $item): ?array
    {
        if (!is_array($value)) {
            return null;
        }
        $out = [];
        foreach ($value as $member) {
            $out[] = $item($member);
        }

        return $out;
    }

    /**
     * @template T
     *
     * @param \Closure(mixed): T $item
     *
     * @return array<string, T>
     */
    public static function asMap(mixed $value, \Closure $item): array
    {
        return self::asMapOrNull($value, $item) ?? [];
    }

    /**
     * @template T
     *
     * @param \Closure(mixed): T $item
     *
     * @return array<string, T>|null
     */
    public static function asMapOrNull(mixed $value, \Closure $item): ?array
    {
        if (!is_array($value)) {
            return null;
        }
        $out = [];
        foreach ($value as $key => $member) {
            $out[(string) $key] = $item($member);
        }

        return $out;
    }

    /**
     * An open enum: the case when this SDK knows the value, else the value as it came.
     *
     * @template E of \BackedEnum
     *
     * @param class-string<E> $enum
     *
     * @return E|string
     */
    public static function asEnum(mixed $value, string $enum): \BackedEnum|string
    {
        $string = self::asString($value);

        return $enum::tryFrom($string) ?? $string;
    }

    /**
     * @template E of \BackedEnum
     *
     * @param class-string<E> $enum
     *
     * @return E|string|null
     */
    public static function asEnumOrNull(mixed $value, string $enum): \BackedEnum|string|null
    {
        return $value === null ? null : self::asEnum($value, $enum);
    }

    /**
     * Null for null, else `$then($value)`.
     *
     * @template T
     *
     * @param \Closure(mixed): T $then
     *
     * @return T|null
     */
    public static function nullOr(mixed $value, \Closure $then): mixed
    {
        return $value === null ? null : $then($value);
    }
}

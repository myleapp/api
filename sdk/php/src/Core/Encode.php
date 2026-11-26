<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/Encode.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

use Myle\MyleObject;
use Myle\NotGiven;

/**
 * @internal Turning method arguments into the request: path ids, the query string, the JSON body. A returned resource
 * passed back (a `Money`) is sent as its JSON, an enum case as its value, an empty object as `{}`.
 */
final class Encode
{
    /**
     * The path with each id percent-encoded: `/organizations/{id}/products` → `/organizations/organization_…/products`.
     *
     * @param array<string, string> $ids
     */
    public static function path(string $template, array $ids): string
    {
        return (string) preg_replace_callback(
            '/\{(\w+)\}/',
            static fn (array $m): string => rawurlencode($ids[$m[1]] ?? ''),
            $template,
        );
    }

    /**
     * The query string (with its `?`, empty when nothing is given): null leaves a parameter out, a list repeats it
     * (`tag=bio&tag=local`), a boolean is `true` / `false`.
     *
     * @param array<string, mixed> $query
     */
    public static function query(array $query): string
    {
        $pairs = [];
        foreach ($query as $key => $value) {
            foreach (is_array($value) ? $value : [$value] as $one) {
                $text = self::scalar($one);
                if ($text !== null) {
                    $pairs[] = rawurlencode($key) . '=' . rawurlencode($text);
                }
            }
        }

        return $pairs === [] ? '' : '?' . implode('&', $pairs);
    }

    /**
     * A request body: the members given (`NotGiven` ones left out, null kept: it clears in a merge patch), `{}` when
     * none is.
     *
     * @param array<string, mixed> $members
     *
     * @return \stdClass|array<string, mixed>
     */
    public static function body(array $members): \stdClass|array
    {
        $given = self::given($members);

        return $given === [] ? new \stdClass() : $given;
    }

    /**
     * The members actually given: `NotGiven` ones left out, null kept.
     *
     * @param array<string, mixed> $members
     *
     * @return array<string, mixed>
     */
    public static function given(array $members): array
    {
        return array_filter($members, static fn (mixed $v): bool => $v !== NotGiven::Value);
    }

    /** A value as sent: a resource as its JSON, an enum case as its value, arrays member by member. */
    public static function value(mixed $value): mixed
    {
        if ($value instanceof MyleObject) {
            return self::object($value->toArray());
        }
        if ($value instanceof \BackedEnum) {
            return $value->value;
        }
        if (is_array($value)) {
            $out = [];
            foreach ($value as $key => $member) {
                $out[$key] = self::value($member);
            }

            return $out;
        }

        return $value;
    }

    /** A value that is a JSON object: like `value()`, an empty array sent as `{}`. */
    public static function object(mixed $value): mixed
    {
        $encoded = self::value($value);

        return $encoded === [] ? new \stdClass() : $encoded;
    }

    /**
     * A list whose items are encoded by `$item` (a nested request object's encoder).
     *
     * @param \Closure(mixed): mixed $item
     */
    public static function listOf(mixed $value, \Closure $item): mixed
    {
        if (!is_array($value)) {
            return $value;
        }

        return array_map($item, array_values($value));
    }

    private static function scalar(mixed $value): ?string
    {
        if ($value instanceof \BackedEnum) {
            $value = $value->value;
        }
        if ($value instanceof \DateTimeInterface) {
            return $value->format(\DateTimeInterface::RFC3339);
        }

        return match (true) {
            $value === null, $value === NotGiven::Value => null,
            is_bool($value) => $value ? 'true' : 'false',
            is_string($value) => $value,
            is_int($value), is_float($value) => (string) $value,
            $value instanceof \Stringable => (string) $value,
            default => null,
        };
    }
}

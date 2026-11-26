<?php

declare(strict_types=1);

namespace Myle\Tests\Support;

/**
 * The fixtures sdk/generator writes from the document (tests/fixtures/examples.json): every operation's request,
 * success answer and declared errors, and every file method's (`files`).
 */
final class Fixtures
{
    public const BASE_URL = 'https://mock.myle.test';

    /** @var array<string, mixed>|null */
    private static ?array $all = null;

    /** @var array<string, mixed>|null */
    private static ?array $objects = null;

    /** @return array<string, mixed> */
    public static function all(): array
    {
        if (self::$all === null) {
            $decoded = json_decode(self::text(), true, 512, JSON_THROW_ON_ERROR);
            self::$all = is_array($decoded) ? self::stringKeys($decoded) : [];
        }

        return self::$all;
    }

    /**
     * The operations, as arrays.
     *
     * @return list<array<string, mixed>>
     */
    public static function operations(): array
    {
        $out = [];
        foreach (self::list(self::all()['operations'] ?? []) as $op) {
            $out[] = self::map($op);
        }

        return $out;
    }

    /**
     * The file methods (`downloadPdf`), as arrays: the request, the answer (`success.base64`), the file name.
     *
     * @return list<array<string, mixed>>
     */
    public static function files(): array
    {
        $out = [];
        foreach (self::list(self::all()['files'] ?? []) as $file) {
            $out[] = self::map($file);
        }

        return $out;
    }

    /**
     * The bytes a file method's fixture answers.
     *
     * @param array<string, mixed> $file
     */
    public static function fileBytes(array $file): string
    {
        $bytes = base64_decode(self::string(self::map($file['success'])['base64']), true);
        if ($bytes === false) {
            throw new \LogicException('a file fixture is not base64');
        }

        return $bytes;
    }

    /** @return array<string, mixed> */
    public static function operation(string $id): array
    {
        foreach (self::operations() as $op) {
            if ($op['id'] === $id) {
                return $op;
            }
        }
        throw new \LogicException("no fixture {$id}");
    }

    /**
     * The request body of an operation decoded with JSON objects as stdClass: `{}` and `[]` stay apart.
     */
    public static function bodyAsObjects(string $id): mixed
    {
        if (self::$objects === null) {
            $decoded = json_decode(self::text(), false, 512, JSON_THROW_ON_ERROR);
            self::$objects = [];
            if ($decoded instanceof \stdClass && is_array($decoded->operations)) {
                foreach ($decoded->operations as $op) {
                    if ($op instanceof \stdClass && is_string($op->id) && $op->request instanceof \stdClass) {
                        self::$objects[$op->id] = $op->request->body;
                    }
                }
            }
        }

        return self::$objects[$id] ?? null;
    }

    public static function requestId(): string
    {
        return self::string(self::all()['requestId'] ?? '');
    }

    public static function apiVersion(): string
    {
        return self::string(self::all()['apiVersion'] ?? '');
    }

    /**
     * The path of an operation with its fixture ids.
     *
     * @param array<string, mixed> $op
     */
    public static function concretePath(array $op): string
    {
        $params = self::map(self::map($op['request'])['pathParams']);

        return (string) preg_replace_callback(
            '/\{(\w+)\}/',
            static fn (array $m): string => rawurlencode(self::string($params[$m[1]] ?? '')),
            self::string($op['path']),
        );
    }

    /** @return array<string, mixed> */
    public static function map(mixed $value): array
    {
        return is_array($value) ? self::stringKeys($value) : [];
    }

    /** @return list<mixed> */
    public static function list(mixed $value): array
    {
        return is_array($value) ? array_values($value) : [];
    }

    public static function string(mixed $value): string
    {
        return is_string($value) ? $value : (is_int($value) ? (string) $value : '');
    }

    public static function int(mixed $value): int
    {
        return is_int($value) ? $value : 0;
    }

    /**
     * @param array<mixed> $value
     *
     * @return array<string, mixed>
     */
    private static function stringKeys(array $value): array
    {
        $out = [];
        foreach ($value as $k => $v) {
            $out[(string) $k] = $v;
        }

        return $out;
    }

    private static function text(): string
    {
        $text = file_get_contents(__DIR__ . '/../fixtures/examples.json');
        if ($text === false) {
            throw new \LogicException('tests/fixtures/examples.json is missing: run sdk/generator/generate.py');
        }

        return $text;
    }
}

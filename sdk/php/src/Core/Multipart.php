<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/Multipart.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

use Myle\Exception\MyleException;
use Myle\FileUpload;
use Myle\NotGiven;

/**
 * @internal The `multipart/form-data` body of a call that sends a file (RFC 7578).
 */
final class Multipart
{
    /**
     * The text fields, then the file as the `$fileField` part. The part's file name is the `filename` field when the
     * call gives one, else the file's own name, else `file`.
     *
     * @param FileUpload|string|\SplFileInfo|NotGiven|null $file A path, a `SplFileInfo` or a `FileUpload`.
     * @param array<string, mixed> $fields Simple values; `null` and `NotGiven` are left out.
     *
     * @return array{0: string, 1: string} The `Content-Type` (the boundary included) and the body.
     */
    public static function encode(string $fileField, FileUpload|string|\SplFileInfo|NotGiven|null $file, array $fields): array
    {
        if ($file === null || $file instanceof NotGiven) {
            throw new MyleException('The file is required');
        }
        if ($file instanceof \SplFileInfo) {
            $file = FileUpload::fromPath($file->getPathname());
        } elseif (is_string($file)) {
            $file = FileUpload::fromPath($file);
        }
        $content = $file->read();
        do {
            $boundary = '----myle-' . bin2hex(random_bytes(16));
        } while (str_contains($content, $boundary));
        $body = '';
        $name = $file->name;
        foreach ($fields as $key => $value) {
            if ($value === null || $value instanceof NotGiven) {
                continue;
            }
            $text = match (true) {
                $value === true => 'true',
                $value === false => 'false',
                is_scalar($value) => (string) $value,
                $value instanceof \BackedEnum => (string) $value->value,
                default => throw new MyleException("The field {$key} is not a simple value"),
            };
            $body .= "--{$boundary}\r\nContent-Disposition: form-data; name=\"" . self::quoted($key) . "\"\r\n\r\n{$text}\r\n";
            if ($key === 'filename' && $text !== '') {
                $name = $text;
            }
        }
        $body .= "--{$boundary}\r\nContent-Disposition: form-data; name=\"" . self::quoted($fileField) . '"; filename="'
            . self::quoted($name === null || $name === '' ? 'file' : $name) . "\"\r\nContent-Type: "
            . ($file->contentType ?? 'application/octet-stream') . "\r\n\r\n" . $content . "\r\n--{$boundary}--\r\n";

        return ["multipart/form-data; boundary={$boundary}", $body];
    }

    private static function quoted(string $value): string
    {
        return str_replace(['"', "\r", "\n"], ['%22', '%0D', '%0A'], $value);
    }
}

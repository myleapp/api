<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/FileDownload.php: edit the template.

declare(strict_types=1);

namespace Myle;

use Myle\Exception\MyleException;

/**
 * A file a call answered (an invoice's PDF): its bytes, its name and its media type, never decoded.
 *
 * ```php
 * $pdf = $client->organization('organization_…')->invoices->downloadPdf('invoice_…');
 * $pdf->save($pdf->filename ?? 'invoice.pdf');
 * ```
 */
final readonly class FileDownload
{
    /**
     * @param string $data The file's bytes, as received.
     * @param string|null $filename Its name, from `Content-Disposition` (`F-2026-0001.pdf`), the last path segment
     *                              only; null when the API sent none.
     * @param string $contentType Its media type, from `Content-Type` (`application/pdf`).
     * @param ResponseInfo $lastResponse The HTTP response it came in.
     */
    public function __construct(
        public string $data,
        public ?string $filename,
        public string $contentType,
        public ResponseInfo $lastResponse,
    ) {
    }

    /**
     * Writes the bytes to `$path` (replacing the file) and answers the path.
     *
     * @throws MyleException When the file cannot be written.
     */
    public function save(string $path): string
    {
        $written = @file_put_contents($path, $this->data);
        if ($written !== strlen($this->data)) {
            throw new MyleException("Cannot write the file {$path}");
        }

        return $path;
    }

    /** @internal */
    public static function fromResponse(string $data, ResponseInfo $info, string $accept): self
    {
        return new self(
            $data,
            self::filenameOf($info->header('Content-Disposition')),
            $info->header('Content-Type') ?? $accept,
            $info,
        );
    }

    /**
     * The file name of a `Content-Disposition` header (RFC 6266): `filename*=charset''…` (RFC 5987, percent-decoded)
     * when sent, else `filename` (quoted or a bare token). Only the last path segment is kept, so it never names
     * another directory; null when there is none, or it is empty, `.` or `..`.
     */
    public static function filenameOf(?string $disposition): ?string
    {
        if ($disposition === null) {
            return null;
        }
        $name = null;
        if (preg_match("/filename\\*\\s*=\\s*([^']*)'[^']*'([^;]+)/i", $disposition, $m) === 1) {
            $charset = strtoupper(trim($m[1]));
            $decoded = rawurldecode(trim($m[2]));
            if ($charset === 'ISO-8859-1') {
                $name = mb_convert_encoding($decoded, 'UTF-8', 'ISO-8859-1');
            } elseif (mb_check_encoding($decoded, 'UTF-8')) {
                $name = $decoded;
            }
        }
        if ($name === null && preg_match('/filename\s*=\s*(?:"((?:[^"\\\\]|\\\\.)*)"|([^;]+))/i', $disposition, $m) === 1) {
            $name = isset($m[2]) ? trim($m[2]) : (preg_replace('/\\\\(.)/', '$1', $m[1]) ?? $m[1]);
        }
        if ($name === null) {
            return null;
        }
        $segments = preg_split('#[\\\\/]#', $name);
        $base = trim($segments === false ? $name : (string) end($segments));

        return $base === '' || $base === '.' || $base === '..' ? null : $base;
    }
}

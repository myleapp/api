<?php

declare(strict_types=1);

namespace Myle\Tests;

use Myle\Exception\MyleException;
use Myle\FileUpload;
use Myle\Tests\Support\Fixtures;
use Myle\Tests\Support\MockHttpClient;
use Myle\Tests\Support\TestCase;
use PHPUnit\Framework\Attributes\DataProvider;
use Psr\Http\Message\RequestInterface;

/**
 * The operations that receive a file (multipart/form-data): the parts that reach the wire, each way to give the file,
 * the Idempotency-Key and the retries. Nothing runs when the document has no such operation.
 */
final class UploadTest extends TestCase
{
    /** @return iterable<string, array{array<string, mixed>}> */
    public static function uploads(): iterable
    {
        foreach (Fixtures::operations() as $op) {
            if (isset($op['upload'])) {
                yield Fixtures::string($op['id']) => [$op];
            }
        }
    }

    /** @param array<string, mixed> $upload */
    public static function bytes(array $upload): string
    {
        $bytes = base64_decode(Fixtures::string($upload['base64']), true);
        if ($bytes === false) {
            throw new \LogicException('the fixture is not base64');
        }

        return $bytes;
    }

    /**
     * The parts of a multipart body: (name, file name, media type, bytes).
     *
     * @return list<array{0: string, 1: ?string, 2: ?string, 3: string}>
     */
    public static function parts(RequestInterface $request): array
    {
        $contentType = $request->getHeaderLine('Content-Type');
        self::assertStringStartsWith('multipart/form-data; boundary=', $contentType);
        $boundary = substr($contentType, strlen('multipart/form-data; boundary='));
        $body = (string) $request->getBody();
        $delimiter = "--{$boundary}";
        $out = [];
        $at = strpos($body, $delimiter);
        while ($at !== false) {
            $after = $at + strlen($delimiter);
            if (substr($body, $after, 2) === '--') {
                break;
            }
            $headEnd = strpos($body, "\r\n\r\n", $after);
            self::assertNotFalse($headEnd);
            $head = substr($body, $after + 2, $headEnd - $after - 2);
            $next = strpos($body, "\r\n{$delimiter}", $headEnd + 4);
            self::assertNotFalse($next);
            $name = '';
            $filename = null;
            $type = null;
            foreach (explode("\r\n", $head) as $line) {
                if (str_starts_with($line, 'Content-Disposition:')) {
                    if (preg_match('/; name="([^"]*)"/', $line, $m) === 1) {
                        $name = $m[1];
                    }
                    if (preg_match('/filename="([^"]*)"/', $line, $m) === 1) {
                        $filename = $m[1];
                    }
                } elseif (str_starts_with($line, 'Content-Type: ')) {
                    $type = substr($line, 14);
                }
            }
            $out[] = [$name, $filename, $type, substr($body, $headEnd + 4, $next - $headEnd - 4)];
            $at = $next + 2;
        }

        return $out;
    }

    /** @param array<string, mixed> $upload */
    public static function assertUpload(RequestInterface $request, array $upload): void
    {
        $parts = self::parts($request);
        $fields = Fixtures::map($upload['fields']);
        self::assertCount(count($fields) + 1, $parts);
        foreach ($parts as [$name, $filename, $type, $data]) {
            if ($name === $upload['fileField']) {
                self::assertSame(self::bytes($upload), $data);
                self::assertSame($upload['filename'], $filename);
                self::assertSame('application/octet-stream', $type);
            } else {
                self::assertArrayHasKey($name, $fields);
                $value = $fields[$name];
                if (!is_scalar($value)) {
                    self::fail("{$name}: a text field is a scalar");
                }
                self::assertSame(is_bool($value) ? ($value ? 'true' : 'false') : (string) $value, $data);
                self::assertNull($filename);
            }
        }
    }

    /**
     * @param array<string, mixed> $op
     * @param array<string, mixed> $params
     */
    private function send(array $op, array $params, int $retries = 0): mixed
    {
        $call = Fixtures::map($op['call']);

        return self::invoke(
            self::resourceOf($this->client(['maxRetries' => $retries]), $op),
            Fixtures::string($call['method']),
            Fixtures::list($call['ids']),
            $params,
        );
    }

    /** @param array<string, mixed> $op */
    #[DataProvider('uploads')]
    public function testEveryKindOfFileSendsTheSameBytes(array $op): void
    {
        $upload = Fixtures::map($op['upload']);
        $field = Fixtures::string($upload['fileField']);
        $bytes = self::bytes($upload);
        $path = tempnam(sys_get_temp_dir(), 'myle-upload');
        self::assertNotFalse($path);
        file_put_contents($path, $bytes);
        $stream = fopen($path, 'rb');
        self::assertNotFalse($stream);
        try {
            $kinds = [
                'path' => [$path, basename($path)],
                'SplFileInfo' => [new \SplFileInfo($path), basename($path)],
                'contents' => [FileUpload::fromContents($bytes, 'given.bin'), 'given.bin'],
                'nameless contents' => [FileUpload::fromContents($bytes), 'file'],
                'stream' => [FileUpload::fromStream($stream, 's.bin'), 's.bin'],
            ];
            foreach ($kinds as $kind => [$file, $name]) {
                $this->mock->on(null);
                $this->send($op, [$field => $file]);
                $parts = self::parts($this->mock->received[0]);
                $sent = array_values(array_filter($parts, static fn (array $p): bool => $p[0] === $field))[0];
                self::assertSame($bytes, $sent[3], $kind);
                self::assertSame($name, $sent[1], $kind);
                self::assertSame('application/octet-stream', $sent[2], $kind);
            }
        } finally {
            fclose($stream);
            unlink($path);
        }
    }

    /** @param array<string, mixed> $op */
    #[DataProvider('uploads')]
    public function testARetrySendsTheSameBytesAndKey(array $op): void
    {
        $upload = Fixtures::map($op['upload']);
        $field = Fixtures::string($upload['fileField']);
        $bytes = self::bytes($upload);
        $this->mock->on(static fn (RequestInterface $r, int $attempt): mixed => $attempt === 1
            ? MockHttpClient::json(503, MockHttpClient::envelope('core.unavailable'))
            : null);
        $this->send($op, [$field => FileUpload::fromStream(self::stream($bytes), 'r.bin')], 1);
        self::assertCount(2, $this->mock->received);
        self::assertSame(
            $this->mock->received[0]->getHeaderLine('Idempotency-Key'),
            $this->mock->received[1]->getHeaderLine('Idempotency-Key'),
        );
        self::assertNotSame('', $this->mock->received[0]->getHeaderLine('Idempotency-Key'));
        foreach ($this->mock->received as $request) {
            $sent = array_values(array_filter(self::parts($request), static fn (array $p): bool => $p[0] === $field))[0];
            self::assertSame($bytes, $sent[3]);
        }
    }

    /** @param array<string, mixed> $op */
    #[DataProvider('uploads')]
    public function testAMissingFileIsRefusedBeforeAnyRequest(array $op): void
    {
        $this->expectException(\ArgumentCountError::class);
        try {
            $this->send($op, []);
        } finally {
            self::assertSame([], $this->mock->received);
        }
    }

    /** @param array<string, mixed> $op */
    #[DataProvider('uploads')]
    public function testAFileThatCannotBeReadIsRefused(array $op): void
    {
        $field = Fixtures::string(Fixtures::map($op['upload'])['fileField']);
        $this->expectException(MyleException::class);
        try {
            $this->send($op, [$field => '/nonexistent/' . bin2hex(random_bytes(4))]);
        } finally {
            self::assertSame([], $this->mock->received);
        }
    }

    /** @return resource */
    private static function stream(string $bytes)
    {
        $stream = fopen('php://memory', 'r+b');
        self::assertNotFalse($stream);
        fwrite($stream, $bytes);
        rewind($stream);

        return $stream;
    }
}

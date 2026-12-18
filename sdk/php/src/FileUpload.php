<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/FileUpload.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * A file to send: the `file` parameter of a method that receives one takes a `FileUpload`, a path (`string`) or a
 * `\SplFileInfo`. The content is read once, when the call is made, and kept in memory: a retry sends the same bytes.
 *
 * ```php
 * FileUpload::fromPath('report.pdf');
 * FileUpload::fromContents($bytes, 'report.pdf', 'application/pdf');
 * FileUpload::fromStream(fopen('php://input', 'rb'), 'upload.bin');
 * ```
 */
final class FileUpload
{
    private ?string $contents;

    /**
     * @param resource|null $stream
     */
    private function __construct(
        private readonly ?string $path,
        ?string $contents,
        private $stream,
        public readonly ?string $name,
        public readonly ?string $contentType,
    ) {
        $this->contents = $contents;
    }

    /** A file read from disk when the call is made; its name is the path's last element. */
    public static function fromPath(string $path, ?string $contentType = null): self
    {
        return new self($path, null, null, basename($path), $contentType);
    }

    /** A file held in memory (a `filename` given to the call wins over `$name`). */
    public static function fromContents(string $contents, ?string $name = null, ?string $contentType = null): self
    {
        return new self(null, $contents, null, $name, $contentType);
    }

    /**
     * A file read from a stream, to its end, when the call is made.
     *
     * @param resource $stream
     */
    public static function fromStream($stream, ?string $name = null, ?string $contentType = null): self
    {
        return new self(null, null, $stream, $name, $contentType);
    }

    /**
     * The content, read on the first call.
     *
     * @internal
     */
    public function read(): string
    {
        if ($this->contents !== null) {
            return $this->contents;
        }
        if ($this->path !== null) {
            $read = @file_get_contents($this->path);
            if ($read === false) {
                throw new Exception\MyleException("The file cannot be read: {$this->path}");
            }

            return $this->contents = $read;
        }
        $read = $this->stream === null ? false : stream_get_contents($this->stream);
        if ($read === false) {
            throw new Exception\MyleException('The file cannot be read from its stream');
        }

        return $this->contents = $read;
    }
}

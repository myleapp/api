<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/Call.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

use Myle\MyleObject;
use Myle\RequestOptions;

/**
 * @internal What a resource method asks the transport to send.
 */
final readonly class Call
{
    /**
     * @param array<string, mixed> $query
     * @param mixed $body The JSON body, already encoded (null: none).
     * @param string|null $rawBody A body sent as it is (a `multipart/form-data` upload, see `Multipart`), with its
     *                             `$contentType` (the boundary included); `$body` is then null.
     * @param string|null $accept The `Accept` header when the answer is a file (`application/pdf`).
     */
    public function __construct(
        public string $operationId,
        public string $method,
        public string $pathTemplate,
        public string $path,
        public array $query = [],
        public mixed $body = null,
        public ?string $contentType = null,
        public ?string $accept = null,
        public ?string $rawBody = null,
        public bool $idempotent = false,
        public ?string $idempotencyKey = null,
        public MyleObject|string|null $ifMatch = null,
        public bool $retrySafe = false,
        public bool $authenticated = true,
        public ?RequestOptions $options = null,
    ) {
    }
}

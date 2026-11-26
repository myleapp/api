<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/ResponseInfo.php: edit the template.

declare(strict_types=1);

namespace Myle;

use Psr\Http\Message\ResponseInterface;

/**
 * What the HTTP response of a call said, besides its body: `$product->lastResponse()`, `$page->lastResponse`.
 */
final readonly class ResponseInfo
{
    /**
     * @param int $status The HTTP status.
     * @param array<string, list<string>> $headers The headers, names lower-cased.
     * @param string|null $requestId `Myle-Request-Id`: the request's id in Myle's logs, for support.
     * @param bool $idempotentReplayed `Myle-Idempotent-Replayed: true`: the answer replays an earlier call made with
     *                                 the same idempotency key.
     */
    public function __construct(
        public int $status,
        public array $headers,
        public ?string $requestId,
        public bool $idempotentReplayed,
    ) {
    }

    /** A header's value (its values joined by `, `), case-insensitive; null when absent. */
    public function header(string $name): ?string
    {
        $values = $this->headers[strtolower($name)] ?? null;

        return $values === null ? null : implode(', ', $values);
    }

    /** @internal */
    public static function fromResponse(ResponseInterface $response): self
    {
        $headers = [];
        foreach ($response->getHeaders() as $name => $values) {
            $key = strtolower((string) $name);
            $headers[$key] = array_merge($headers[$key] ?? [], array_values($values));
        }
        $requestId = $response->getHeaderLine('Myle-Request-Id');

        return new self(
            $response->getStatusCode(),
            $headers,
            $requestId === '' ? null : $requestId,
            $response->getHeaderLine('Myle-Idempotent-Replayed') === 'true',
        );
    }
}

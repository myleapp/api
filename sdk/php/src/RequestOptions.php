<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/RequestOptions.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * The options of one call, overriding the client's: the last argument of every method.
 *
 * ```php
 * $client->me->get(options: new RequestOptions(timeout: 5.0, maxRetries: 0, acceptLanguage: 'fr'));
 * ```
 */
final readonly class RequestOptions
{
    /**
     * @param float|null $timeout Seconds an attempt may take, when the SDK built the HTTP client (see `Client`); the
     *                            client's by default.
     * @param int|null $maxRetries How many times to retry this call; the client's by default.
     * @param array<string, string> $headers More headers for this call (`traceparent`…), sent last.
     * @param string|null $acceptLanguage The language of this call's error message: `fr` or `en`.
     */
    public function __construct(
        public ?float $timeout = null,
        public ?int $maxRetries = null,
        public array $headers = [],
        public ?string $acceptLanguage = null,
    ) {
    }
}

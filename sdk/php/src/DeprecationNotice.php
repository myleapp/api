<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/DeprecationNotice.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * What `onDeprecation` receives when an operation is answered with an older behavior (`Deprecation` or `Sunset`):
 * time to move `apiVersion`.
 */
final readonly class DeprecationNotice
{
    /**
     * @param string $operationId The operation: `listProducts`.
     * @param string $method `GET`, `POST`…
     * @param string $path The path template: `/organizations/{id}/products`.
     * @param string $apiVersion The `Myle-API-Version` the client sent.
     * @param string|null $deprecation The `Deprecation` header (RFC 9745, `@<unix seconds>`).
     * @param string|null $sunset The `Sunset` header (RFC 8594): when the behavior stops being served, if set.
     * @param string|null $link The changelog page of the change (`Link: <…>; rel="deprecation"`).
     */
    public function __construct(
        public string $operationId,
        public string $method,
        public string $path,
        public string $apiVersion,
        public ?string $deprecation,
        public ?string $sunset,
        public ?string $link,
    ) {
    }
}

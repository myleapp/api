<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/MyleException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

/**
 * Every exception this SDK throws.
 *
 * ```text
 * MyleException
 * ├── ConnectionException            the request got no answer (network, DNS, TLS, a body cut short)
 * │   └── TimeoutException           no answer within the timeout
 * └── ApiException                   the API answered an error: status, errorCode, context(), getMessage(), requestId
 *     ├── BadRequestException (400), AuthenticationException (401), PaymentRequiredException (402),
 *     │   PermissionDeniedException (403), NotFoundException (404), ConflictException (409),
 *     │   PreconditionFailedException (412), UnprocessableEntityException (422), RateLimitException (429)…
 *     │   └── one class per error code: CoreNotFoundException, ArticleBarcodeDuplicateException…
 *     └── InternalServerException (500): BadGatewayException (502), ServiceUnavailableException (503)
 * ```
 *
 * Thrown as it is for a mistake caught before sending: no API key, a malformed `apiVersion`.
 */
class MyleException extends \RuntimeException
{
}

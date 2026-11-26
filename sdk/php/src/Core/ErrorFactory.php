<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Core/ErrorFactory.php: edit the template.

declare(strict_types=1);

namespace Myle\Core;

use Myle\Exception\ApiException;
use Myle\Exception\AuthenticationException;
use Myle\Exception\BadGatewayException;
use Myle\Exception\BadRequestException;
use Myle\Exception\ConflictException;
use Myle\Exception\InternalServerException;
use Myle\Exception\MethodNotAllowedException;
use Myle\Exception\NotAcceptableException;
use Myle\Exception\NotFoundException;
use Myle\Exception\PayloadTooLargeException;
use Myle\Exception\PaymentRequiredException;
use Myle\Exception\PermissionDeniedException;
use Myle\Exception\PreconditionFailedException;
use Myle\Exception\RateLimitException;
use Myle\Exception\ServiceUnavailableException;
use Myle\Exception\UnprocessableEntityException;
use Myle\Exception\UnsupportedMediaTypeException;

/**
 * @internal An error answer → its exception: the class of its code when the SDK knows the code, else its status's,
 * else `ApiException` (`InternalServerException` for an unknown 5xx).
 */
final class ErrorFactory
{
    /** @var array<int, class-string<ApiException>> */
    public const STATUS_CLASSES = [
        400 => BadRequestException::class,
        401 => AuthenticationException::class,
        402 => PaymentRequiredException::class,
        403 => PermissionDeniedException::class,
        404 => NotFoundException::class,
        405 => MethodNotAllowedException::class,
        406 => NotAcceptableException::class,
        409 => ConflictException::class,
        412 => PreconditionFailedException::class,
        413 => PayloadTooLargeException::class,
        415 => UnsupportedMediaTypeException::class,
        422 => UnprocessableEntityException::class,
        429 => RateLimitException::class,
        500 => InternalServerException::class,
        502 => BadGatewayException::class,
        503 => ServiceUnavailableException::class,
    ];

    /**
     * @param array<string, class-string<ApiException>> $byCode
     *
     * @return class-string<ApiException>
     */
    public static function classFor(int $status, string $code, array $byCode): string
    {
        return $byCode[$code] ?? self::STATUS_CLASSES[$status] ?? ($status >= 500 ? InternalServerException::class : ApiException::class);
    }

    /**
     * @param array<string, class-string<ApiException>> $byCode
     */
    public static function fromResponse(int $status, string $text, \Myle\ResponseInfo $info, array $byCode): ApiException
    {
        $parsed = Json::decode($text);
        $envelope = Json::asObject($parsed);
        $code = is_string($envelope['code'] ?? null) ? $envelope['code'] : '';
        $context = Json::asObject($envelope['context'] ?? null);
        $message = is_string($envelope['error'] ?? null) ? $envelope['error'] : mb_substr($text, 0, 500);
        $requestId = is_string($envelope['request_id'] ?? null) ? $envelope['request_id'] : $info->requestId;
        $class = self::classFor($status, $code, $byCode);

        return new $class(
            status: $status,
            errorCode: $code,
            rawContext: $context,
            message: $message !== '' ? $message : "HTTP {$status}",
            requestId: $requestId,
            headers: $info->headers,
            body: $parsed ?? $text,
            retryAfter: Transport::parseRetryAfter($info->header('Retry-After')),
        );
    }
}

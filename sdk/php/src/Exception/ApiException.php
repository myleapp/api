<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Exception/ApiException.php: edit the template.

declare(strict_types=1);

namespace Myle\Exception;

use Myle\MyleObject;

/**
 * An error answered by the Myle API.
 *
 * Catch the class of a code (`ProductBarcodeDuplicateException`) or of a status (`ConflictException`), or branch on
 * `errorCode`; read `context()`, typed by the code; show `getMessage()` to a person (French or English, from
 * `acceptLanguage`): never parse it. Give `requestId` to Myle's support. `getCode()` is the HTTP status.
 *
 * ```php
 * try {
 *     $org->products->barcodes->create('product_…', value: '3017620422003', format: 'EAN_13');
 * } catch (ProductBarcodeDuplicateException $e) {
 *     echo 'already there: ', $e->context()->value;
 * } catch (ApiException $e) {
 *     echo $e->status, ' ', $e->errorCode, ' ', $e->getMessage(), ' ', $e->requestId;
 * }
 * ```
 */
class ApiException extends MyleException
{
    /** The error code of the class (`products.barcode.duplicate`); null for a status class. */
    public const CODE = null;

    /** The HTTP status the code is answered with; null when the document names none. */
    public const STATUS = null;

    /**
     * @param int $status The HTTP status: 404, 409…
     * @param string $errorCode The error code, `<module>.<area>.<reason>`: `products.barcode.duplicate`. Stable:
     *                          branch on it. Empty when the answer was not the API's JSON envelope.
     * @param array<string, mixed> $rawContext The context as received.
     * @param string $message The human sentence (`error`), French or English: never parse it.
     * @param string|null $requestId The request's id in Myle's logs (`request_id`, `Myle-Request-Id`).
     * @param array<string, list<string>> $headers The response's headers, names lower-cased.
     * @param mixed $body The decoded body (the raw text when it was not JSON).
     * @param float|null $retryAfter `Retry-After` in seconds, when the API sent one (429, 503, 409
     *                               core.idempotency-key-in-use).
     */
    public function __construct(
        public readonly int $status,
        public readonly string $errorCode,
        public readonly array $rawContext,
        string $message,
        public readonly ?string $requestId,
        public readonly array $headers,
        public readonly mixed $body,
        public readonly ?float $retryAfter,
        ?\Throwable $previous = null,
    ) {
        parent::__construct($message, $status, $previous);
    }

    /**
     * The detail of the error, typed by the code (each code's class narrows it); an array for a code this SDK does
     * not know.
     *
     * @return MyleObject|array<string, mixed>
     */
    public function context(): MyleObject|array
    {
        return $this->rawContext;
    }

    /** A header of the error response (its values joined by `, `), case-insensitive; null when absent. */
    public function header(string $name): ?string
    {
        $values = $this->headers[strtolower($name)] ?? null;

        return $values === null ? null : implode(', ', $values);
    }

    public function __toString(): string
    {
        return ($this->errorCode !== '' ? "{$this->status} {$this->errorCode}: " : "{$this->status}: ") . $this->getMessage();
    }
}

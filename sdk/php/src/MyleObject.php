<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/MyleObject.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * A resource or a detail as the API returned it: typed public properties (camelCase, as on the wire), plus
 * `toArray()` (the JSON object as received, members this SDK does not know included), `get()` for any member,
 * `etag()` (its version, for `ifMatch`) and `lastResponse()`.
 *
 * Models are immutable (`readonly`). A member this SDK version does not know is never lost: `toArray()` and
 * `get('newMember')` reach it.
 */
abstract readonly class MyleObject implements \JsonSerializable
{
    /**
     * @param array<string, mixed> $raw The JSON object as received.
     */
    public function __construct(
        private array $raw = [],
        private ?ResponseInfo $lastResponse = null,
    ) {
    }

    /**
     * The JSON object as received: camelCase members, unknown ones included.
     *
     * @return array<string, mixed>
     */
    public function toArray(): array
    {
        return $this->raw;
    }

    /** Any member as received, known to this SDK or not (null when absent). */
    public function get(string $member): mixed
    {
        return $this->raw[$member] ?? null;
    }

    /** Whether the API sent this member (even as null). */
    public function has(string $member): bool
    {
        return array_key_exists($member, $this->raw);
    }

    /** The `ETag` of this version of the resource, for `ifMatch`; null when the API sent none. */
    public function etag(): ?string
    {
        return $this->lastResponse?->header('ETag');
    }

    /** The HTTP response this resource came in; null for a nested object. */
    public function lastResponse(): ?ResponseInfo
    {
        return $this->lastResponse;
    }

    public function jsonSerialize(): mixed
    {
        return $this->raw === [] ? new \stdClass() : $this->raw;
    }
}

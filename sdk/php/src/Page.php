<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Page.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * One page of a list: `$paginator->firstPage()`.
 *
 * @template T
 */
final readonly class Page
{
    /**
     * @param list<T> $data The items of this page.
     * @param string|null $nextCursor The cursor of the next page; null on the last one.
     * @param ResponseInfo $lastResponse The HTTP response of this page.
     * @param (\Closure(string): Page<T>)|null $next
     */
    public function __construct(
        public array $data,
        public ?string $nextCursor,
        public ResponseInfo $lastResponse,
        private ?\Closure $next = null,
    ) {
    }

    /** Whether a next page exists. */
    public function hasMore(): bool
    {
        return $this->nextCursor !== null;
    }

    /**
     * The next page, or null on the last one.
     *
     * @return Page<T>|null
     */
    public function nextPage(): ?self
    {
        if ($this->nextCursor === null || $this->next === null) {
            return null;
        }

        return ($this->next)($this->nextCursor);
    }
}

<?php

// Copied by sdk/generator from sdk/generator/templates/php/src/Paginator.php: edit the template.

declare(strict_types=1);

namespace Myle;

/**
 * The items of a list, fetched a page at a time as you iterate: `foreach ($client->…->list() as $item)` follows
 * `nextCursor` until the last page. Nothing is requested until you iterate or ask for a page.
 *
 * ```php
 * foreach ($org->articles->list(status: 'ACTIVE') as $article) {
 *     echo $article->name, "\n";
 * }
 * $page = $org->articles->list(limit: 200)->firstPage();   // $page->data, $page->hasMore(), $page->nextPage()
 * $first = $org->articles->list()->toArray(max: 1000);
 * ```
 *
 * @template T
 * @implements \IteratorAggregate<int, T>
 */
final class Paginator implements \IteratorAggregate
{
    /**
     * @internal Made by the resource methods.
     *
     * @param \Closure(?string): array{0: mixed, 1: ResponseInfo} $fetch A page from its cursor (null: the first).
     * @param \Closure(mixed): T $parse An item from its JSON.
     * @param bool $followsCursor False for a list that is a single page, whatever `nextCursor` says.
     */
    public function __construct(
        private readonly \Closure $fetch,
        private readonly \Closure $parse,
        private readonly bool $followsCursor,
    ) {
    }

    /**
     * The first page.
     *
     * @return Page<T>
     */
    public function firstPage(): Page
    {
        return $this->page(null);
    }

    /**
     * The pages, one after the other.
     *
     * @return \Generator<int, Page<T>>
     */
    public function pages(): \Generator
    {
        $page = $this->firstPage();
        while ($page !== null) {
            yield $page;
            $page = $page->nextPage();
        }
    }

    /**
     * Every item, page after page.
     *
     * @return \Generator<int, T>
     */
    public function getIterator(): \Generator
    {
        foreach ($this->pages() as $page) {
            foreach ($page->data as $item) {
                yield $item;
            }
        }
    }

    /**
     * The items in an array: every one, or the first `$max` (no page is fetched beyond them).
     *
     * @return list<T>
     */
    public function toArray(?int $max = null): array
    {
        $out = [];
        if ($max !== null && $max <= 0) {
            return $out;
        }
        foreach ($this as $item) {
            $out[] = $item;
            if ($max !== null && count($out) >= $max) {
                break;
            }
        }

        return $out;
    }

    /**
     * @return Page<T>
     */
    private function page(?string $cursor): Page
    {
        [$data, $info] = ($this->fetch)($cursor);
        $envelope = is_array($data) ? $data : [];
        $next = $envelope['nextCursor'] ?? null;
        $items = $envelope['data'] ?? [];
        $parsed = [];
        foreach (is_array($items) ? $items : [] as $item) {
            $parsed[] = ($this->parse)($item);
        }

        return new Page(
            $parsed,
            $this->followsCursor && is_string($next) ? $next : null,
            $info,
            fn (string $cursor): Page => $this->page($cursor),
        );
    }
}

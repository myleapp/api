// Copied by sdk/generator from sdk/generator/templates/typescript/src/core/pagination.ts: edit the template.

/**
 * Lists: every list operation answers `{data, nextCursor}` (`nextCursor` absent on the last page). A list method
 * returns a `Paginator`: iterate it with `for await` and it follows `nextCursor` for you, page after page; or take
 * one page with `firstPage()` and walk on with `nextPage()`.
 */

import type { Answer, ResponseInfo } from './http.js';

/** One page of a list. */
export interface Page<T> {
  /** The items of this page. */
  readonly data: T[];
  /** The cursor of the next page, or null on the last one. */
  readonly nextCursor: string | null;
  /** Whether another page follows. */
  readonly hasMore: boolean;
  /** The HTTP response of this page. */
  readonly lastResponse: ResponseInfo;
  /** The next page, or null on the last one. */
  nextPage(): Promise<Page<T> | null>;
}

interface Envelope<T> {
  data: T[];
  nextCursor?: string | null;
}

/**
 * The items of a list, fetched a page at a time as you iterate.
 *
 * @example
 * ```ts
 * for await (const product of org.products.list({ status: 'ACTIVE' })) console.log(product.name);
 *
 * const page = await org.products.list({ limit: 200 }).firstPage();
 * console.log(page.data.length, page.hasMore);
 * ```
 */
export class Paginator<T> implements AsyncIterable<T> {
  /**
   * @internal
   * @param fetchPage fetches the page at a cursor (undefined: the first page)
   * @param followsCursor whether the operation takes a cursor; when not, the list is one page
   */
  constructor(
    private readonly fetchPage: (cursor: string | undefined) => Promise<Answer<Envelope<T>>>,
    private readonly followsCursor: boolean,
  ) {}

  /** The first page. */
  firstPage(): Promise<Page<T>> {
    return this.page(undefined);
  }

  /** The pages, one after the other. */
  async *pages(): AsyncGenerator<Page<T>, void, undefined> {
    let page: Page<T> | null = await this.firstPage();
    while (page !== null) {
      yield page;
      page = await page.nextPage();
    }
  }

  /** Every item, across pages. */
  async *[Symbol.asyncIterator](): AsyncGenerator<T, void, undefined> {
    for await (const page of this.pages()) yield* page.data;
  }

  /** The items in an array: every one, or the first `max`. */
  async toArray(options: { max?: number } = {}): Promise<T[]> {
    const out: T[] = [];
    if (options.max !== undefined && options.max <= 0) return out;
    for await (const item of this) {
      out.push(item);
      if (options.max !== undefined && out.length >= options.max) break;
    }
    return out;
  }

  private async page(cursor: string | undefined): Promise<Page<T>> {
    const { data, response } = await this.fetchPage(cursor);
    const next = this.followsCursor ? (data.nextCursor ?? null) : null;
    return {
      data: data.data ?? [],
      nextCursor: next,
      hasMore: next !== null,
      lastResponse: response,
      nextPage: () => (next === null ? Promise.resolve(null) : this.page(next)),
    };
  }
}

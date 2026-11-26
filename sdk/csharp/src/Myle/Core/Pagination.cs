// Copied by sdk/generator from sdk/generator/templates/csharp/Core/Pagination.cs: edit the template.

#nullable enable

using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Runtime.CompilerServices;
using System.Text.Json.Serialization;
using System.Threading;
using System.Threading.Tasks;

namespace Myle;

/// <summary>
/// A page of a list as the API sends it, <c>{data, nextCursor}</c>: public for the source-generated
/// <see cref="MyleJsonContext"/> only; use <see cref="Page{T}"/>.
/// </summary>
[EditorBrowsable(EditorBrowsableState.Never)]
public sealed class PageEnvelope<T>
{
    /// <summary>The items.</summary>
    [JsonPropertyName("data")]
    public List<T>? Data { get; set; }

    /// <summary>The cursor of the next page, absent on the last one.</summary>
    [JsonPropertyName("nextCursor")]
    public string? NextCursor { get; set; }
}

/// <summary>One page of a list.</summary>
public sealed class Page<T>
{
    private readonly Func<string, CancellationToken, Task<Page<T>>> _next;

    internal Page(IReadOnlyList<T> data, string? nextCursor, ResponseInfo response, Func<string, CancellationToken, Task<Page<T>>> next)
    {
        Data = data;
        NextCursor = nextCursor;
        LastResponse = response;
        _next = next;
    }

    /// <summary>The items of this page.</summary>
    public IReadOnlyList<T> Data { get; }

    /// <summary>The cursor of the next page, or null on the last one.</summary>
    public string? NextCursor { get; }

    /// <summary>Whether another page follows.</summary>
    public bool HasMore => NextCursor is not null;

    /// <summary>The HTTP response of this page.</summary>
    public ResponseInfo LastResponse { get; }

    /// <summary>The next page, or null on the last one.</summary>
    public async Task<Page<T>?> NextPageAsync(CancellationToken cancellationToken = default) =>
        NextCursor is null ? null : await _next(NextCursor, cancellationToken).ConfigureAwait(false);
}

/// <summary>
/// The items of a list, fetched a page at a time as you iterate: <c>await foreach</c> follows <c>nextCursor</c> for
/// you. Nothing is requested until you iterate or ask for a page; each iteration starts again from the first page.
/// </summary>
/// <example>
/// <code>
/// await foreach (var product in org.Products.ListAsync(new ProductListParams { Status = [ProductStatus.Active] }))
///     Console.WriteLine(product.Name);
///
/// var page = await org.Products.ListAsync(new ProductListParams { Limit = 200 }).FirstPageAsync();
/// Console.WriteLine($"{page.Data.Count} {page.HasMore}");
/// var firstHundred = await org.Products.ListAsync().ToListAsync(max: 100);
/// </code>
/// </example>
public sealed class Paginator<T> : IAsyncEnumerable<T>
{
    private readonly Func<string?, CancellationToken, Task<(PageEnvelope<T> Page, ResponseInfo Info)>> _fetch;
    private readonly bool _followsCursor;

    internal Paginator(Func<string?, CancellationToken, Task<(PageEnvelope<T> Page, ResponseInfo Info)>> fetch, bool followsCursor)
    {
        _fetch = fetch;
        _followsCursor = followsCursor;
    }

    /// <summary>The first page.</summary>
    public Task<Page<T>> FirstPageAsync(CancellationToken cancellationToken = default) => PageAsync(null, cancellationToken);

    /// <summary>The pages, one after the other.</summary>
    public async IAsyncEnumerable<Page<T>> PagesAsync([EnumeratorCancellation] CancellationToken cancellationToken = default)
    {
        Page<T>? page = await FirstPageAsync(cancellationToken).ConfigureAwait(false);
        while (page is not null)
        {
            yield return page;
            page = await page.NextPageAsync(cancellationToken).ConfigureAwait(false);
        }
    }

    /// <summary>Every item, across pages.</summary>
    public IAsyncEnumerator<T> GetAsyncEnumerator(CancellationToken cancellationToken = default) =>
        Items(cancellationToken).GetAsyncEnumerator(cancellationToken);

    private async IAsyncEnumerable<T> Items([EnumeratorCancellation] CancellationToken cancellationToken)
    {
        await foreach (var page in PagesAsync(cancellationToken).ConfigureAwait(false))
        {
            foreach (var item in page.Data) yield return item;
        }
    }

    /// <summary>The items in a list: every one, or the first <paramref name="max"/> (no page beyond them is fetched).</summary>
    public async Task<List<T>> ToListAsync(int? max = null, CancellationToken cancellationToken = default)
    {
        var items = new List<T>();
        if (max is <= 0) return items;
        await foreach (var item in this.WithCancellation(cancellationToken).ConfigureAwait(false))
        {
            items.Add(item);
            if (max is not null && items.Count >= max) break;
        }
        return items;
    }

    private async Task<Page<T>> PageAsync(string? cursor, CancellationToken cancellationToken)
    {
        var (envelope, info) = await _fetch(cursor, cancellationToken).ConfigureAwait(false);
        var next = _followsCursor ? envelope.NextCursor : null;
        return new Page<T>((IReadOnlyList<T>?)envelope.Data ?? Array.Empty<T>(), next, info, (c, ct) => PageAsync(c, ct));
    }
}

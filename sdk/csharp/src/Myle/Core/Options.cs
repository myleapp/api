// Copied by sdk/generator from sdk/generator/templates/csharp/Core/Options.cs: edit the template.

#nullable enable

using System;
using System.Collections.Generic;
using System.Net.Http;

namespace Myle;

/// <summary>The options of a <see cref="MyleClient"/>.</summary>
/// <example>
/// <code>
/// using var client = new MyleClient(new MyleClientOptions
/// {
///     ApiKey = Environment.GetEnvironmentVariable("MYLE_API_KEY"),
///     MaxRetries = 3,
///     Timeout = TimeSpan.FromSeconds(30),
///     AcceptLanguage = "fr",
///     OnDeprecation = notice => logger.LogWarning("{Operation} is deprecated", notice.OperationId),
/// });
/// </code>
/// </example>
public sealed class MyleClientOptions
{
    /// <summary>
    /// An API key (<c>Authorization: Bearer &lt;key&gt;</c>), user or organization: read from the <c>MYLE_API_KEY</c>
    /// environment variable when null. Treated as an opaque string. Only the public operations
    /// (<c>Rights.ListAsync()</c>) work without one.
    /// </summary>
    public string? ApiKey { get; set; }

    /// <summary>
    /// The contract date sent as <c>Myle-API-Version</c> (<c>YYYY-MM-DD</c>): the API answers with the behavior of that
    /// date. Defaults to the date of the document this SDK was generated from
    /// (<see cref="MyleClient.DefaultApiVersion"/>), so an API change never breaks this code.
    /// </summary>
    public string? ApiVersion { get; set; }

    /// <summary>The API's address: <c>MYLE_BASE_URL</c> when null, else <c>https://api.myleapp.fr</c>.</summary>
    public string? BaseUrl { get; set; }

    /// <summary>How many times a failed call is retried (network error, 429, 5xx when safe to repeat). 2 by default.</summary>
    public int MaxRetries { get; set; } = 2;

    /// <summary>
    /// The time an attempt may take, response body included. 60 seconds by default;
    /// <see cref="System.Threading.Timeout.InfiniteTimeSpan"/> for none. An <see cref="HttpClient"/> of yours also
    /// applies its own <see cref="HttpClient.Timeout"/>.
    /// </summary>
    public TimeSpan Timeout { get; set; } = TimeSpan.FromSeconds(60);

    /// <summary>The language of error messages (<c>MyleApiException.Message</c>): <c>fr</c> or <c>en</c> (the API's default).</summary>
    public string? AcceptLanguage { get; set; }

    /// <summary>Headers sent with every request.</summary>
    public IReadOnlyDictionary<string, string>? DefaultHeaders { get; set; }

    /// <summary>
    /// An <see cref="System.Net.Http.HttpClient"/> of yours (a proxy, a handler, <c>IHttpClientFactory</c>); the client
    /// creates and disposes its own when null. Yours is never disposed by the SDK.
    /// </summary>
    public HttpClient? HttpClient { get; set; }

    /// <summary>
    /// Called once per operation and client when the API answers it with an older behavior (<c>Deprecation</c>,
    /// <c>Sunset</c>): time to move to a newer <see cref="ApiVersion"/>. By default a line on the standard error
    /// (<see cref="DeprecationNotice.WriteToStandardError"/>); null to stay silent.
    /// </summary>
    public Action<DeprecationNotice>? OnDeprecation { get; set; } = DeprecationNotice.WriteToStandardError;

    /// <summary>
    /// The <c>Myle-Client</c> header (<c>&lt;platform&gt;/&lt;version&gt;</c>), for a program built on this SDK;
    /// <c>sdk-csharp/&lt;version&gt;</c> when null.
    /// </summary>
    public string? MyleClientHeader { get; set; }
}

/// <summary>The options a call takes, after its parameters. Every member is optional.</summary>
/// <example>
/// <code>
/// var article = await org.Articles.GetAsync("article_…");
/// await org.Articles.UpdateAsync(article.Id, new ArticleUpdateParams { Name = "Foin" },
///     new RequestOptions { IfMatch = article, Timeout = TimeSpan.FromSeconds(10) });
/// </code>
/// </example>
public sealed class RequestOptions
{
    /// <summary>
    /// Only if the resource is still at this version (<c>If-Match</c>): the resource you read, or its
    /// <see cref="MyleObject.ETag"/>. When it changed since, the call throws <c>CorePreconditionFailedException</c> (412)
    /// and changes nothing. Only the operations that accept <c>If-Match</c> take it (an <see cref="ArgumentException"/>
    /// otherwise).
    /// </summary>
    public IfMatch? IfMatch { get; set; }

    /// <summary>
    /// The <c>Idempotency-Key</c> (1 to 255 visible ASCII characters, kept 24 hours by the API). One is generated per call
    /// and reused by its retries; give your own to make a call safe to repeat across runs (an order number). Only the
    /// operations that accept it take it (an <see cref="ArgumentException"/> otherwise).
    /// </summary>
    public string? IdempotencyKey { get; set; }

    /// <summary>The time an attempt may take; the client's by default.</summary>
    public TimeSpan? Timeout { get; set; }

    /// <summary>How many times to retry; the client's by default.</summary>
    public int? MaxRetries { get; set; }

    /// <summary>More headers for this call (<c>traceparent</c>…).</summary>
    public IReadOnlyDictionary<string, string>? Headers { get; set; }

    /// <summary>The language of the error message of this call: <c>fr</c> or <c>en</c>.</summary>
    public string? AcceptLanguage { get; set; }
}

/// <summary>
/// The version of a resource a write applies to (<c>If-Match</c>): the resource as a call returned it, or its
/// <c>ETag</c> string. Both convert implicitly.
/// </summary>
public readonly struct IfMatch : IEquatable<IfMatch>
{
    /// <summary>An <c>If-Match</c> of this entity tag (<c>"3"</c>).</summary>
    public IfMatch(string? etag) => ETag = etag;

    /// <summary>The entity tag sent; nothing is sent when null (a resource that came without an <c>ETag</c>).</summary>
    public string? ETag { get; }

    /// <summary>The <c>If-Match</c> of an entity tag.</summary>
    public static implicit operator IfMatch(string? etag) => new(etag);

    /// <summary>The <c>If-Match</c> of a resource as a call returned it: its <see cref="MyleObject.ETag"/>.</summary>
    public static implicit operator IfMatch(MyleObject? resource) => new(resource?.ETag);

    /// <summary>The <c>If-Match</c> of a resource as a call returned it: its <see cref="MyleObject.ETag"/>.</summary>
    public static IfMatch From(MyleObject? resource) => new(resource?.ETag);

    /// <inheritdoc/>
    public bool Equals(IfMatch other) => string.Equals(ETag, other.ETag, StringComparison.Ordinal);

    /// <inheritdoc/>
    public override bool Equals(object? obj) => obj is IfMatch other && Equals(other);

    /// <inheritdoc/>
    public override int GetHashCode() => ETag is null ? 0 : StringComparer.Ordinal.GetHashCode(ETag);

    /// <summary>Whether two values carry the same entity tag.</summary>
    public static bool operator ==(IfMatch left, IfMatch right) => left.Equals(right);

    /// <summary>Whether two values carry different entity tags.</summary>
    public static bool operator !=(IfMatch left, IfMatch right) => !left.Equals(right);

    /// <inheritdoc/>
    public override string ToString() => ETag ?? "";
}

/// <summary>What <see cref="MyleClientOptions.OnDeprecation"/> receives when an operation is answered with an older behavior.</summary>
/// <param name="OperationId">The operation: <c>listArticles</c>.</param>
/// <param name="Method">Its HTTP method.</param>
/// <param name="Path">Its path template: <c>/organizations/{id}/articles</c>.</param>
/// <param name="ApiVersion">The <c>Myle-API-Version</c> the client sent.</param>
/// <param name="Deprecation">The <c>Deprecation</c> header (RFC 9745, <c>@&lt;unix seconds&gt;</c>): when the behavior was superseded.</param>
/// <param name="Sunset">The <c>Sunset</c> header (RFC 8594, an HTTP date): when the behavior stops being served, if set.</param>
/// <param name="Link">The changelog page of the change (<c>Link: &lt;…&gt;; rel="deprecation"</c>).</param>
public sealed record DeprecationNotice(
    string OperationId,
    string Method,
    string Path,
    string ApiVersion,
    string? Deprecation,
    string? Sunset,
    string? Link)
{
    /// <summary>The default handler: one line on the standard error.</summary>
    public static void WriteToStandardError(DeprecationNotice notice)
    {
        ArgumentNullException.ThrowIfNull(notice);
        Console.Error.WriteLine(notice.Describe());
    }

    /// <summary>The notice as a sentence.</summary>
    public string Describe() =>
        $"Myle API: {Method} {Path} ({OperationId}) answered with the behavior of Myle-API-Version {ApiVersion}, "
        + "which is deprecated"
        + (Sunset is null ? "" : $" and served until {Sunset}")
        + ". Move to a newer ApiVersion"
        + (Link is null ? "." : $": {Link}");
}

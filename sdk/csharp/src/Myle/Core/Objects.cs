// Copied by sdk/generator from sdk/generator/templates/csharp/Core/Objects.cs: edit the template.

#nullable enable

using System;
using System.Collections;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace Myle;

/// <summary>
/// What every object of the API has: the members this SDK does not know yet (kept in <see cref="ExtensionData"/>),
/// and, on the object a call returned, its <see cref="ETag"/> and <see cref="LastResponse"/>.
/// </summary>
/// <remarks>
/// Equality (<c>==</c>, <c>Equals</c>) compares the members of the type only: <see cref="ExtensionData"/>,
/// <see cref="ETag"/> and <see cref="LastResponse"/> are left out, and a list member compares by reference.
/// </remarks>
public abstract record MyleObject
{
    /// <summary>The members of the JSON this SDK does not know yet (a newer API), as received; null when none.</summary>
    [JsonExtensionData]
    public Dictionary<string, JsonElement>? ExtensionData { get; set; }

    /// <summary>
    /// The <c>ETag</c> of this version of the resource, for <see cref="RequestOptions.IfMatch"/>; null when the API sent
    /// none, or on an object nested in another.
    /// </summary>
    [JsonIgnore]
    public string? ETag { get; internal set; }

    /// <summary>The HTTP response this object came in; null on an object nested in another.</summary>
    [JsonIgnore]
    public ResponseInfo? LastResponse { get; internal set; }

    /// <summary>Equality of the type's members only (see the remarks of <see cref="MyleObject"/>).</summary>
    public virtual bool Equals(MyleObject? other) => other is not null && EqualityContract == other.EqualityContract;

    /// <inheritdoc/>
    public override int GetHashCode() => EqualityContract.GetHashCode();

    /// <summary>Prints the type's members only.</summary>
    protected virtual bool PrintMembers(StringBuilder builder) => false;
}

/// <summary>What the HTTP response of a call said, besides its body.</summary>
public sealed class ResponseInfo
{
    internal ResponseInfo(int status, ResponseHeaders headers)
    {
        Status = status;
        Headers = headers;
        RequestId = headers["Myle-Request-Id"];
        IdempotentReplayed = string.Equals(headers["Myle-Idempotent-Replayed"], "true", StringComparison.OrdinalIgnoreCase);
    }

    /// <summary>The HTTP status: 200, 201…</summary>
    public int Status { get; }

    /// <summary>The response's headers.</summary>
    public ResponseHeaders Headers { get; }

    /// <summary><c>Myle-Request-Id</c>: the request's id in Myle's logs, for support.</summary>
    public string? RequestId { get; }

    /// <summary><c>Myle-Idempotent-Replayed: true</c>: the answer replays an earlier call with the same idempotency key.</summary>
    public bool IdempotentReplayed { get; }
}

/// <summary>The headers of a response, names case-insensitive (the response's and its content's together).</summary>
public sealed class ResponseHeaders : IReadOnlyCollection<KeyValuePair<string, IReadOnlyList<string>>>
{
    private readonly Dictionary<string, List<string>> _values = new(StringComparer.OrdinalIgnoreCase);

    /// <summary>Headers from name and value pairs (for tests and fakes).</summary>
    public ResponseHeaders(IEnumerable<KeyValuePair<string, string>> headers)
    {
        ArgumentNullException.ThrowIfNull(headers);
        foreach (var (name, value) in headers) Add(name, value);
    }

    internal ResponseHeaders() { }

    internal void Add(string name, string value)
    {
        if (!_values.TryGetValue(name, out var list)) _values[name] = list = new List<string>();
        list.Add(value);
    }

    /// <summary>The value of a header (several joined with <c>", "</c>), or null when absent.</summary>
    public string? this[string name] => _values.TryGetValue(name, out var list) ? string.Join(", ", list) : null;

    /// <summary>The values of a header, empty when absent.</summary>
    public IReadOnlyList<string> GetValues(string name) => _values.TryGetValue(name, out var list) ? list : Array.Empty<string>();

    /// <summary>Whether the response carries this header.</summary>
    public bool Contains(string name) => _values.ContainsKey(name);

    /// <inheritdoc/>
    public int Count => _values.Count;

    /// <inheritdoc/>
    public IEnumerator<KeyValuePair<string, IReadOnlyList<string>>> GetEnumerator() =>
        _values.Select(kv => new KeyValuePair<string, IReadOnlyList<string>>(kv.Key, kv.Value)).GetEnumerator();

    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}

/// <summary>
/// A file a call answered (<c>Invoices.DownloadPdfAsync</c>): its bytes as received (never decoded), its name and its
/// media type, with the response it came in.
/// </summary>
/// <example>
/// <code>
/// var pdf = await client.Organization("organization_…").Invoices.DownloadPdfAsync("invoice_…");
/// await pdf.SaveAsync(pdf.FileName ?? "invoice.pdf");
/// </code>
/// </example>
public sealed class FileDownload
{
    internal FileDownload(byte[] content, string contentType, ResponseInfo response)
    {
        Content = content;
        ContentType = contentType;
        LastResponse = response;
        FileName = ContentDisposition.FileName(response.Headers["Content-Disposition"]);
    }

    /// <summary>The file's bytes, exactly as received.</summary>
    public byte[] Content { get; }

    /// <summary>
    /// The file name <c>Content-Disposition</c> gives (<c>FA-2026-0042.pdf</c>): its last path segment only, so it never
    /// names another directory; null when the response gives none.
    /// </summary>
    public string? FileName { get; }

    /// <summary><c>Content-Type</c> of the response (<c>application/pdf</c>); the media type asked for when it sent none.</summary>
    public string ContentType { get; }

    /// <summary>The HTTP response the file came in (status, headers, <c>Myle-Request-Id</c>).</summary>
    public ResponseInfo LastResponse { get; }

    /// <summary>The bytes as a read-only stream.</summary>
    public Stream OpenRead() => new MemoryStream(Content, writable: false);

    /// <summary>Writes the bytes to <paramref name="path"/> (created, or replaced).</summary>
    /// <param name="path">The file to write.</param>
    /// <param name="cancellationToken">Cancels the write.</param>
    public Task SaveAsync(string path, CancellationToken cancellationToken = default)
    {
        ArgumentException.ThrowIfNullOrEmpty(path);
        return File.WriteAllBytesAsync(path, Content, cancellationToken);
    }
}

/// <summary>The file name of a <c>Content-Disposition</c> header (RFC 6266).</summary>
internal static partial class ContentDisposition
{
    /// <summary>
    /// The file name of a <c>Content-Disposition</c> header: <c>filename*=UTF-8''…</c> (RFC 5987, percent-decoded) when
    /// sent, else <c>filename</c> (quoted, or a bare token); only its last path segment is kept (split on <c>/</c> and
    /// <c>\</c>), trimmed. Null when there is no header, no name, or the name is empty, <c>.</c> or <c>..</c>.
    /// </summary>
    /// <param name="header">The header's value, or null.</param>
    public static string? FileName(string? header)
    {
        if (header is null) return null;
        string? name = null;
        var extended = Extended().Match(header);
        if (extended.Success && extended.Groups[2].Value.Length > 0)
        {
            name = PercentDecode(extended.Groups[2].Value.Trim());
        }
        if (name is null)
        {
            var plain = Plain().Match(header);
            if (plain.Success)
            {
                name = plain.Groups[1].Success ? Unescape().Replace(plain.Groups[1].Value, "$1") : plain.Groups[2].Value.Trim();
            }
        }
        if (name is null) return null;
        var cut = name.LastIndexOfAny(['/', '\\']);
        var last = (cut < 0 ? name : name[(cut + 1)..]).Trim();
        return last.Length == 0 || last == "." || last == ".." ? null : last;
    }

    [GeneratedRegex("filename\\*\\s*=\\s*([^']*)'[^']*'([^;]+)", RegexOptions.IgnoreCase)]
    private static partial Regex Extended();

    [GeneratedRegex("filename\\s*=\\s*(?:\"((?:[^\"\\\\]|\\\\.)*)\"|([^;]+))", RegexOptions.IgnoreCase)]
    private static partial Regex Plain();

    [GeneratedRegex("\\\\(.)")]
    private static partial Regex Unescape();

    private static readonly UTF8Encoding StrictUtf8 = new(encoderShouldEmitUTF8Identifier: false, throwOnInvalidBytes: true);

    /// <summary>Percent-decodes UTF-8 (as <c>decodeURIComponent</c>): null when malformed.</summary>
    private static string? PercentDecode(string s)
    {
        var bytes = new List<byte>(s.Length);
        for (var i = 0; i < s.Length; i++)
        {
            if (s[i] == '%')
            {
                if (i + 2 >= s.Length || !Uri.IsHexDigit(s[i + 1]) || !Uri.IsHexDigit(s[i + 2])) return null;
                bytes.Add(Convert.ToByte(s.Substring(i + 1, 2), 16));
                i += 2;
            }
            else
            {
                bytes.AddRange(Encoding.UTF8.GetBytes(s[i].ToString()));
            }
        }
        try
        {
            return StrictUtf8.GetString(bytes.ToArray());
        }
        catch (DecoderFallbackException)
        {
            return null;
        }
    }
}

/// <summary>
/// A member of a merge patch (<c>application/merge-patch+json</c>, RFC 7396), in one of three states: not set (left
/// out of the request: the member stays as it is), set to null (sent as <c>null</c>: the member is cleared), or set
/// to a value. A value or null converts implicitly, so <c>Name = "Foin"</c> and <c>AccountingNumber = null</c> read
/// as plain assignments; a member never assigned is not sent.
/// </summary>
/// <typeparam name="T">The member's type, nullable when the API accepts null for it.</typeparam>
public readonly struct Optional<T> : IEquatable<Optional<T>>
{
    private readonly T _value;

    /// <summary>A set member: sent with this value (null included).</summary>
    public Optional(T value)
    {
        _value = value;
        IsSet = true;
    }

    /// <summary>Whether the member is sent.</summary>
    public bool IsSet { get; }

    /// <summary>The value sent; throws when the member is not set.</summary>
    public T Value => IsSet ? _value : throw new InvalidOperationException("The member is not set.");

    /// <summary>A member left out of the request (the default).</summary>
    public static Optional<T> Unset => default;

    /// <summary>A set member: sent with this value (null included).</summary>
    public static implicit operator Optional<T>(T value) => new(value);

    /// <inheritdoc/>
    public bool Equals(Optional<T> other) =>
        IsSet == other.IsSet && (!IsSet || EqualityComparer<T>.Default.Equals(_value, other._value));

    /// <inheritdoc/>
    public override bool Equals(object? obj) => obj is Optional<T> other && Equals(other);

    /// <inheritdoc/>
    public override int GetHashCode() => IsSet ? HashCode.Combine(true, _value) : 0;

    /// <summary>Whether two members are in the same state, with equal values.</summary>
    public static bool operator ==(Optional<T> left, Optional<T> right) => left.Equals(right);

    /// <summary>Whether two members differ.</summary>
    public static bool operator !=(Optional<T> left, Optional<T> right) => !left.Equals(right);

    /// <inheritdoc/>
    public override string ToString() => IsSet ? _value?.ToString() ?? "null" : "(not set)";
}

/// <summary>Builds <see cref="Optional{T}"/> values when no implicit conversion applies (an interface-typed variable).</summary>
public static class Optional
{
    /// <summary>A set member: sent with this value (null included).</summary>
    /// <example><code>IReadOnlyList&lt;string&gt; tags = …; var patch = new ArticleUpdateParams { Tags = Optional.Of(tags) };</code></example>
    public static Optional<T> Of<T>(T value) => new(value);
}

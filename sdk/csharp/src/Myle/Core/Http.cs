// Copied by sdk/generator from sdk/generator/templates/csharp/Core/Http.cs: edit the template.

#nullable enable

using System;
using System.Collections.Concurrent;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Net.Http;
using System.Net.Http.Headers;
using System.Text;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;

namespace Myle;

/// <summary>The body of a request, written by generated code (no reflection: trimming and AOT safe).</summary>
internal interface IJsonWritable
{
    void WriteJson(Utf8JsonWriter writer);
}

/// <summary>The query parameters of a request, added by generated code.</summary>
internal interface IQueryParams
{
    void AddTo(QueryBuilder query);
}

/// <summary>What a resource method asks the client to send.</summary>
internal sealed class RequestSpec
{
    public required string OperationId { get; init; }
    public required HttpMethod Method { get; init; }
    /// <summary>The path template, for notices: <c>/organizations/{id}/articles/{articleId}</c>.</summary>
    public required string PathTemplate { get; init; }
    /// <summary>The path, ids encoded.</summary>
    public required string Path { get; init; }
    public IQueryParams? Query { get; init; }
    public IJsonWritable? Body { get; init; }
    /// <summary>A file upload: the parameters write the <c>multipart/form-data</c> body (see <c>Upload.cs</c>).</summary>
    public IMultipartForm? Form { get; init; }
    public string ContentType { get; init; } = "application/json";
    public string Accept { get; init; } = "application/json";
    /// <summary>Accepts <c>Idempotency-Key</c>.</summary>
    public bool Idempotent { get; init; }
    /// <summary>Accepts <c>If-Match</c>.</summary>
    public bool Conditional { get; init; }
    /// <summary>Safe to send twice: GET, PUT, DELETE, or a write with an idempotency key.</summary>
    public bool RetrySafe { get; init; }
    /// <summary>Needs a credential (false for the public operations).</summary>
    public bool Authenticated { get; init; } = true;
    public RequestOptions? Options { get; init; }
}

/// <summary>A query string: repeated names for lists, values in their wire form.</summary>
internal sealed class QueryBuilder
{
    private readonly List<KeyValuePair<string, string>> _pairs = new();

    public void Add(string name, string? value)
    {
        if (value is not null) _pairs.Add(new(name, value));
    }

    /// <summary>The name/value pairs added (the text fields of a multipart form are collected here too).</summary>
    public IReadOnlyList<KeyValuePair<string, string>> Pairs => _pairs;

    public void Add(string name, bool? value) => Add(name, value is null ? null : value.Value ? "true" : "false");

    public void Add(string name, long? value) => Add(name, value?.ToString(CultureInfo.InvariantCulture));

    public void Add(string name, double? value) => Add(name, value?.ToString("R", CultureInfo.InvariantCulture));

    public void Add(string name, DateOnly? value) => Add(name, value is null ? null : Wire.Date(value.Value));

    public void Add(string name, DateTimeOffset? value) => Add(name, value is null ? null : Wire.Instant(value.Value));

    public void Add<T>(string name, IEnumerable<T>? values, Func<T, string?> wire)
    {
        if (values is null) return;
        foreach (var value in values) Add(name, wire(value));
    }

    /// <summary>Replaces every value of a name (the page's cursor replaces the one the caller gave).</summary>
    public void Set(string name, string? value)
    {
        _pairs.RemoveAll(p => p.Key == name);
        Add(name, value);
    }

    public override string ToString()
    {
        if (_pairs.Count == 0) return "";
        var sb = new StringBuilder();
        foreach (var (name, value) in _pairs)
        {
            sb.Append(sb.Length == 0 ? '?' : '&');
            sb.Append(Uri.EscapeDataString(name)).Append('=').Append(Uri.EscapeDataString(value));
        }
        return sb.ToString();
    }
}

/// <summary>Values in their wire form, and the writers generated code calls.</summary>
internal static class Wire
{
    public static string Date(DateOnly value) => value.ToString("yyyy-MM-dd", CultureInfo.InvariantCulture);

    public static string Instant(DateTimeOffset value) =>
        value.ToUniversalTime().ToString("yyyy-MM-dd'T'HH:mm:ss.FFFFFFF'Z'", CultureInfo.InvariantCulture);

    /// <summary>A path segment: the id escaped.</summary>
    public static string Segment(string id, string name)
    {
        ArgumentException.ThrowIfNullOrEmpty(id, name);
        return Uri.EscapeDataString(id);
    }

    public static void Write(Utf8JsonWriter w, string? value)
    {
        if (value is null) w.WriteNullValue();
        else w.WriteStringValue(value);
    }

    public static void Write(Utf8JsonWriter w, bool? value)
    {
        if (value is null) w.WriteNullValue();
        else w.WriteBooleanValue(value.Value);
    }

    public static void Write(Utf8JsonWriter w, long? value)
    {
        if (value is null) w.WriteNullValue();
        else w.WriteNumberValue(value.Value);
    }

    public static void Write(Utf8JsonWriter w, double? value)
    {
        if (value is null) w.WriteNullValue();
        else w.WriteNumberValue(value.Value);
    }

    public static void Write(Utf8JsonWriter w, DateOnly? value) => Write(w, value is null ? null : Date(value.Value));

    public static void Write(Utf8JsonWriter w, DateTimeOffset? value) => Write(w, value is null ? null : Instant(value.Value));

    public static void Write(Utf8JsonWriter w, System.Text.Json.Nodes.JsonNode? value)
    {
        if (value is null) w.WriteNullValue();
        else value.WriteTo(w);
    }

    public static void Write(Utf8JsonWriter w, IJsonWritable? value)
    {
        if (value is null) w.WriteNullValue();
        else value.WriteJson(w);
    }

    /// <summary>A value of a response model sent back (a <c>Money</c>), through the source-generated metadata.</summary>
    public static void Write<T>(Utf8JsonWriter w, T? value, JsonTypeInfo<T> type) where T : class
    {
        if (value is null) w.WriteNullValue();
        else JsonSerializer.Serialize(w, value, type);
    }

    public static void Write<T>(Utf8JsonWriter w, IEnumerable<T>? values, Action<Utf8JsonWriter, T> item)
    {
        if (values is null)
        {
            w.WriteNullValue();
            return;
        }
        w.WriteStartArray();
        foreach (var value in values) item(w, value);
        w.WriteEndArray();
    }

    public static void Write<T>(Utf8JsonWriter w, IEnumerable<KeyValuePair<string, T>>? values, Action<Utf8JsonWriter, T> item)
    {
        if (values is null)
        {
            w.WriteNullValue();
            return;
        }
        w.WriteStartObject();
        foreach (var (key, value) in values)
        {
            w.WritePropertyName(key);
            item(w, value);
        }
        w.WriteEndObject();
    }
}

/// <summary>The HTTP core the resources call: authentication, versions, idempotency, If-Match, retries, errors, notices.</summary>
internal sealed partial class MyleHttp : IDisposable
{
    private const string DefaultBaseUrl = "https://api.myleapp.fr";
    /// <summary>A <c>Retry-After</c> longer than this is not waited for: the exception is thrown, with its <c>RetryAfter</c>.</summary>
    private static readonly TimeSpan MaxRetryAfter = TimeSpan.FromSeconds(60);

    private readonly HttpClient _http;
    private readonly bool _ownsHttp;
    private readonly string? _apiKey;
    private readonly string _baseUrl;
    private readonly int _maxRetries;
    private readonly TimeSpan _timeout;
    private readonly string? _acceptLanguage;
    private readonly IReadOnlyDictionary<string, string> _defaultHeaders;
    private readonly Action<DeprecationNotice>? _onDeprecation;
    private readonly string _clientHeader;
    private readonly Func<MyleApiErrorDetails, MyleApiException?> _codeExceptions;
    private readonly ConcurrentDictionary<string, bool> _noticed = new(StringComparer.Ordinal);

    public MyleHttp(MyleClientOptions options, string defaultApiVersion, string defaultClientHeader,
        Func<MyleApiErrorDetails, MyleApiException?> codeExceptions)
    {
        ArgumentNullException.ThrowIfNull(options);
        _apiKey = NullIfEmpty(options.ApiKey) ?? NullIfEmpty(Environment.GetEnvironmentVariable("MYLE_API_KEY"));
        ApiVersion = options.ApiVersion ?? defaultApiVersion;
        if (!DateVersion().IsMatch(ApiVersion))
        {
            throw new MyleException($"ApiVersion must be a date, YYYY-MM-DD: {ApiVersion}");
        }
        _baseUrl = (NullIfEmpty(options.BaseUrl) ?? NullIfEmpty(Environment.GetEnvironmentVariable("MYLE_BASE_URL")) ?? DefaultBaseUrl)
            .TrimEnd('/');
        if (options.MaxRetries < 0) throw new ArgumentOutOfRangeException(nameof(options), "MaxRetries must be 0 or more.");
        _maxRetries = options.MaxRetries;
        _timeout = options.Timeout;
        _acceptLanguage = NullIfEmpty(options.AcceptLanguage);
        _defaultHeaders = options.DefaultHeaders ?? new Dictionary<string, string>();
        _onDeprecation = options.OnDeprecation;
        _clientHeader = options.MyleClientHeader ?? defaultClientHeader;
        _codeExceptions = codeExceptions;
        if (options.HttpClient is null)
        {
            _http = new HttpClient { Timeout = Timeout.InfiniteTimeSpan };
            _ownsHttp = true;
        }
        else
        {
            _http = options.HttpClient;
        }
    }

    public string ApiVersion { get; }

    [GeneratedRegex(@"^\d{4}-\d{2}-\d{2}$")]
    private static partial Regex DateVersion();

    [GeneratedRegex("<([^>]+)>\\s*;\\s*rel=\"?deprecation\"?", RegexOptions.IgnoreCase)]
    private static partial Regex DeprecationLink();

    private static string? NullIfEmpty(string? s) => string.IsNullOrEmpty(s) ? null : s;

    public void Dispose()
    {
        if (_ownsHttp) _http.Dispose();
    }

    /// <summary>A single resource, with its <c>ETag</c> and the response.</summary>
    public async Task<T> SendObjectAsync<T>(RequestSpec spec, JsonTypeInfo<T> type, CancellationToken cancellationToken)
        where T : MyleObject
    {
        var (body, info) = await SendAsync(spec, null, cancellationToken).ConfigureAwait(false);
        var value = Parse(body, type, spec) ?? throw new MyleException($"{spec.OperationId}: the API answered no object.");
        value.ETag = info.Headers["ETag"];
        value.LastResponse = info;
        return value;
    }

    /// <summary>A single answer that is not an object of the API (free-form JSON): the parsed answer.</summary>
    public async Task<JsonElement> SendJsonAsync(RequestSpec spec, CancellationToken cancellationToken)
    {
        var (body, _) = await SendAsync(spec, null, cancellationToken).ConfigureAwait(false);
        if (body.Length == 0) return default;
        try
        {
            using var document = JsonDocument.Parse(body);
            return document.RootElement.Clone();
        }
        catch (JsonException e)
        {
            throw new MyleException($"{spec.OperationId}: the API's answer could not be read: {e.Message}", e);
        }
    }

    /// <summary>An answer without a body (204).</summary>
    public async Task SendEmptyAsync(RequestSpec spec, CancellationToken cancellationToken) =>
        await SendAsync(spec, null, cancellationToken).ConfigureAwait(false);

    /// <summary>A file answer (<c>Accept: application/pdf</c>): the bytes as received, never decoded.</summary>
    public async Task<FileDownload> SendFileAsync(RequestSpec spec, CancellationToken cancellationToken)
    {
        var (body, info) = await SendAsync(spec, null, cancellationToken).ConfigureAwait(false);
        return new FileDownload(body, info.Headers["Content-Type"] ?? spec.Accept, info);
    }

    /// <summary>A list: a paginator fetching one page per call, following <c>nextCursor</c> when <paramref name="followsCursor"/>.</summary>
    public Paginator<T> Paginate<T>(RequestSpec spec, JsonTypeInfo<PageEnvelope<T>> type, bool followsCursor,
        CancellationToken cancellationToken) =>
        new(async (cursor, ct) =>
        {
            using var linked = Link(cancellationToken, ct, out var token);
            var (body, info) = await SendAsync(spec, cursor, token).ConfigureAwait(false);
            var page = Parse(body, type, spec) ?? new PageEnvelope<T>();
            return (page, info);
        }, followsCursor);

    internal static CancellationTokenSource? Link(CancellationToken a, CancellationToken b, out CancellationToken token)
    {
        if (!a.CanBeCanceled || !b.CanBeCanceled)
        {
            token = a.CanBeCanceled ? a : b;
            return null;
        }
        var linked = CancellationTokenSource.CreateLinkedTokenSource(a, b);
        token = linked.Token;
        return linked;
    }

    private static T? Parse<T>(byte[] body, JsonTypeInfo<T> type, RequestSpec spec)
    {
        if (body.Length == 0) return default;
        try
        {
            return JsonSerializer.Deserialize(body, type);
        }
        catch (JsonException e)
        {
            throw new MyleException($"{spec.OperationId}: the API's answer could not be read: {e.Message}", e);
        }
    }

    /// <summary>Sends a request, retrying what is safe to retry; answers the body of a 2xx, throws for the rest.</summary>
    public async Task<(byte[] Body, ResponseInfo Info)> SendAsync(RequestSpec spec, string? cursor, CancellationToken cancellationToken)
    {
        var options = spec.Options ?? new RequestOptions();
        if (spec.Authenticated && _apiKey is null)
        {
            throw new MyleException("No API key: pass ApiKey to the client or set the MYLE_API_KEY environment variable.");
        }
        if (options.IfMatch is not null && !spec.Conditional)
        {
            throw new ArgumentException($"{spec.OperationId} does not accept If-Match.", nameof(spec));
        }
        if (options.IdempotencyKey is not null && !spec.Idempotent)
        {
            throw new ArgumentException($"{spec.OperationId} does not accept Idempotency-Key.", nameof(spec));
        }
        byte[]? body = null;
        var contentType = spec.ContentType;
        if (spec.Form is not null)
        {
            var form = await spec.Form.BuildAsync(cancellationToken).ConfigureAwait(false);
            body = form.Bytes;
            contentType = form.ContentType;
        }
        else if (spec.Body is not null)
        {
            using var buffer = new MemoryStream();
            using (var writer = new Utf8JsonWriter(buffer)) spec.Body.WriteJson(writer);
            body = buffer.ToArray();
        }
        // One key per call, generated before the first attempt: every retry sends the same one.
        var idempotencyKey = spec.Idempotent ? options.IdempotencyKey ?? Guid.NewGuid().ToString("D") : null;
        var query = new QueryBuilder();
        spec.Query?.AddTo(query);
        if (cursor is not null) query.Set("cursor", cursor);
        var url = new Uri(_baseUrl + spec.Path + query);
        var maxRetries = options.MaxRetries ?? _maxRetries;
        var timeout = options.Timeout ?? _timeout;

        for (var attempt = 0; ; attempt++)
        {
            var retriesLeft = attempt < maxRetries;
            cancellationToken.ThrowIfCancellationRequested();
            using var request = BuildRequest(spec, options, url, body, contentType, idempotencyKey);
            using var attemptCancellation = CancellationTokenSource.CreateLinkedTokenSource(cancellationToken);
            if (timeout != Timeout.InfiniteTimeSpan) attemptCancellation.CancelAfter(timeout);
            int status;
            ResponseHeaders headers;
            byte[] bytes;
            MyleConnectionException? failure = null;
            try
            {
                using var response = await _http
                    .SendAsync(request, HttpCompletionOption.ResponseHeadersRead, attemptCancellation.Token)
                    .ConfigureAwait(false);
                status = (int)response.StatusCode;
                headers = HeadersOf(response);
                // The body is part of the attempt: a reset or the timeout while reading it is a connection failure too.
                bytes = await response.Content.ReadAsByteArrayAsync(attemptCancellation.Token).ConfigureAwait(false);
            }
            catch (OperationCanceledException) when (cancellationToken.IsCancellationRequested)
            {
                throw;
            }
            catch (OperationCanceledException e)
            {
                failure = new MyleTimeoutException(
                    $"{spec.Method} {spec.PathTemplate}: no answer within {timeout.TotalSeconds.ToString(CultureInfo.InvariantCulture)} s", e);
                status = 0;
                headers = new ResponseHeaders();
                bytes = Array.Empty<byte>();
            }
            catch (Exception e) when (e is HttpRequestException or IOException)
            {
                failure = new MyleConnectionException($"The request to {spec.Method} {spec.PathTemplate} failed: {e.Message}", e);
                status = 0;
                headers = new ResponseHeaders();
                bytes = Array.Empty<byte>();
            }
            if (failure is not null)
            {
                if (spec.RetrySafe && retriesLeft)
                {
                    await Task.Delay(Backoff(attempt), cancellationToken).ConfigureAwait(false);
                    continue;
                }
                throw failure;
            }

            Notice(spec, headers);
            var info = new ResponseInfo(status, headers);
            if (status is >= 200 and < 300) return (bytes, info);

            var error = ErrorFrom(status, headers, bytes);
            var retryable = status == 429 // refused before anything ran
                || error.Code == "core.idempotency-key-in-use" // the first call with this key still runs
                || (spec.RetrySafe && (status >= 500 || status == 408));
            if (retryable && retriesLeft && (error.RetryAfter is null || error.RetryAfter <= MaxRetryAfter))
            {
                await Task.Delay(error.RetryAfter ?? Backoff(attempt), cancellationToken).ConfigureAwait(false);
                continue;
            }
            throw error;
        }
    }

    private HttpRequestMessage BuildRequest(RequestSpec spec, RequestOptions options, Uri url, byte[]? body, string contentType, string? idempotencyKey)
    {
        var request = new HttpRequestMessage(spec.Method, url);
        var h = request.Headers;
        h.TryAddWithoutValidation("Accept", spec.Accept);
        h.TryAddWithoutValidation("Myle-API-Version", ApiVersion);
        h.TryAddWithoutValidation("Myle-Client", _clientHeader);
        foreach (var (name, value) in _defaultHeaders) Put(h, name, value);
        if (_apiKey is not null) h.TryAddWithoutValidation("Authorization", "Bearer " + _apiKey);
        var language = NullIfEmpty(options.AcceptLanguage) ?? _acceptLanguage;
        if (language is not null) h.TryAddWithoutValidation("Accept-Language", language);
        if (idempotencyKey is not null) h.TryAddWithoutValidation("Idempotency-Key", idempotencyKey);
        if (options.IfMatch?.ETag is { } etag) h.TryAddWithoutValidation("If-Match", etag);
        if (options.Headers is not null)
        {
            foreach (var (name, value) in options.Headers) Put(h, name, value);
        }
        if (body is not null)
        {
            request.Content = new ByteArrayContent(body);
            request.Content.Headers.ContentType = MediaTypeHeaderValue.Parse(contentType);
        }
        return request;
    }

    private static void Put(HttpRequestHeaders headers, string name, string value)
    {
        headers.Remove(name);
        headers.TryAddWithoutValidation(name, value);
    }

    private static ResponseHeaders HeadersOf(HttpResponseMessage response)
    {
        var headers = new ResponseHeaders();
        foreach (var (name, values) in response.Headers)
        {
            foreach (var value in values) headers.Add(name, value);
        }
        foreach (var (name, values) in response.Content.Headers)
        {
            foreach (var value in values) headers.Add(name, value);
        }
        return headers;
    }

    private MyleApiException ErrorFrom(int status, ResponseHeaders headers, byte[] bytes)
    {
        var text = Encoding.UTF8.GetString(bytes);
        var code = "";
        string? sentence = null;
        string? requestId = null;
        var context = EmptyObject;
        try
        {
            using var doc = JsonDocument.Parse(bytes);
            var root = doc.RootElement;
            if (root.ValueKind == JsonValueKind.Object)
            {
                if (root.TryGetProperty("code", out var c) && c.ValueKind == JsonValueKind.String) code = c.GetString() ?? "";
                if (root.TryGetProperty("error", out var e) && e.ValueKind == JsonValueKind.String) sentence = e.GetString();
                if (root.TryGetProperty("request_id", out var r) && r.ValueKind == JsonValueKind.String) requestId = r.GetString();
                if (root.TryGetProperty("context", out var x) && x.ValueKind == JsonValueKind.Object) context = x.Clone();
            }
        }
        catch (JsonException)
        {
            // not the error envelope: the status's class, the body as the message
        }
        var details = new MyleApiErrorDetails
        {
            Status = status,
            Code = code,
            Context = context,
            Message = string.IsNullOrEmpty(sentence)
                ? (text.Length > 500 ? text[..500] : text) is { Length: > 0 } t ? t : $"HTTP {status}"
                : sentence,
            RequestId = requestId ?? headers["Myle-Request-Id"],
            Headers = headers,
            Body = text,
            RetryAfter = ParseRetryAfter(headers["Retry-After"], DateTimeOffset.UtcNow),
        };
        return _codeExceptions(details) ?? StatusExceptions.For(details);
    }

    private static readonly JsonElement EmptyObject = JsonDocument.Parse("{}").RootElement.Clone();

    private void Notice(RequestSpec spec, ResponseHeaders headers)
    {
        var deprecation = headers["Deprecation"];
        var sunset = headers["Sunset"];
        if ((deprecation is null && sunset is null) || _onDeprecation is null) return;
        if (!_noticed.TryAdd(spec.OperationId, true)) return;
        var link = DeprecationLink().Match(headers["Link"] ?? "");
        _onDeprecation(new DeprecationNotice(spec.OperationId, spec.Method.Method, spec.PathTemplate, ApiVersion,
            deprecation, sunset, link.Success ? link.Groups[1].Value : null));
    }

    /// <summary><c>Retry-After</c>: a number of seconds or an HTTP date.</summary>
    internal static TimeSpan? ParseRetryAfter(string? value, DateTimeOffset now)
    {
        if (string.IsNullOrWhiteSpace(value)) return null;
        if (double.TryParse(value.Trim(), NumberStyles.Float, CultureInfo.InvariantCulture, out var seconds)
            && double.IsFinite(seconds))
        {
            return TimeSpan.FromSeconds(Math.Max(0, seconds));
        }
        if (DateTimeOffset.TryParse(value.Trim(), CultureInfo.InvariantCulture,
                DateTimeStyles.AssumeUniversal | DateTimeStyles.AllowWhiteSpaces, out var date))
        {
            var delay = date - now;
            return delay < TimeSpan.Zero ? TimeSpan.Zero : delay;
        }
        return null;
    }

    /// <summary>Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter at random.</summary>
    internal static TimeSpan Backoff(int attempt) =>
        TimeSpan.FromSeconds(Math.Min(8, 0.5 * Math.Pow(2, attempt)) * (1 - Random.Shared.NextDouble() * 0.25));
}

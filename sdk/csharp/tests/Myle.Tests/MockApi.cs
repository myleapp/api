// A local mock of the Myle API for the tests: an HttpMessageHandler (no socket, no network). It answers each
// operation of fixtures/examples.json (generated from the document by sdk/generator), or what a test's handler says.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Net;
using System.Net.Http;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;

namespace Myle.Tests;

/// <summary>A request the mock received, read before the client disposed it.</summary>
public sealed record Received(string Method, string Path, IReadOnlyList<KeyValuePair<string, string>> Query,
    Dictionary<string, string> Headers, string? ContentType, string? Body, byte[]? Bytes = null)
{
    public string? Header(string name) => Headers.TryGetValue(name, out var v) ? v : null;

    public IReadOnlyList<string> QueryAll(string name) => Query.Where(p => p.Key == name).Select(p => p.Value).ToList();

    public string? QueryOne(string name) => QueryAll(name).FirstOrDefault();

    public JsonNode? Json => Body is null ? null : JsonNode.Parse(Body);
}

/// <summary>What the mock answers. <see cref="Drop"/>: the connection fails; <see cref="Hang"/>: no answer until canceled.</summary>
public sealed record Reply(int Status, Dictionary<string, string>? Headers = null, object? Body = null)
{
    public bool Drop { get; init; }
    public bool Hang { get; init; }
    public byte[]? Raw { get; init; }

    public static Reply Dropped => new(0) { Drop = true };
    public static Reply Hanging => new(0) { Hang = true };
}

public delegate Reply? Handler(Received request, int attempt);

public sealed class MockApi : HttpMessageHandler
{
    public const string BaseUrl = "https://mock.myle.test";

    private readonly object _gate = new();
    private Handler? _handler;

    public List<Received> Received { get; } = new();

    public MockApi On(Handler? handler)
    {
        lock (_gate)
        {
            _handler = handler;
            Received.Clear();
        }
        return this;
    }

    public MyleClient Client(Action<MyleClientOptions>? configure = null)
    {
        var options = new MyleClientOptions
        {
            ApiKey = "test-key",
            BaseUrl = BaseUrl,
            HttpClient = new HttpClient(this, disposeHandler: false),
            OnDeprecation = null,
        };
        configure?.Invoke(options);
        return new MyleClient(options);
    }

    protected override async Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken)
    {
        var headers = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase);
        foreach (var (name, values) in request.Headers) headers[name] = string.Join(", ", values);
        string? body = null;
        string? contentType = null;
        byte[]? bytes = null;
        if (request.Content is not null)
        {
            bytes = await request.Content.ReadAsByteArrayAsync(cancellationToken);
            body = Encoding.UTF8.GetString(bytes);
            contentType = request.Content.Headers.ContentType?.ToString();
        }
        var uri = request.RequestUri!;
        var received = new Received(request.Method.Method, uri.AbsolutePath, ParseQuery(uri.Query), headers, contentType, body, bytes);
        int attempt;
        Handler? handler;
        lock (_gate)
        {
            Received.Add(received);
            attempt = Received.Count(r => r.Method == received.Method && r.Path == received.Path);
            handler = _handler;
        }
        var reply = handler?.Invoke(received, attempt) ?? Fixtures.Reply(received) ?? new Reply(404,
            Body: new { code = "core.not-found", context = new { kind = "path", name = received.Path }, error = "Not found", request_id = "x" });
        if (reply.Drop) throw new HttpRequestException("connection reset by the mock");
        if (reply.Hang)
        {
            await Task.Delay(Timeout.Infinite, cancellationToken);
        }
        var response = new HttpResponseMessage((HttpStatusCode)reply.Status) { RequestMessage = request };
        var replyBytes = reply.Raw ?? (reply.Body switch
        {
            null => Array.Empty<byte>(),
            JsonNode node => Encoding.UTF8.GetBytes(node.ToJsonString()),
            JsonElement element => Encoding.UTF8.GetBytes(element.GetRawText()),
            string s => Encoding.UTF8.GetBytes(s),
            var o => JsonSerializer.SerializeToUtf8Bytes(o),
        });
        response.Content = new ByteArrayContent(replyBytes);
        var all = new Dictionary<string, string>(StringComparer.OrdinalIgnoreCase) { ["Myle-Request-Id"] = Fixtures.RequestId };
        if (reply.Body is not null) all["Content-Type"] = "application/json";
        foreach (var (k, v) in reply.Headers ?? new()) all[k] = v;
        foreach (var (k, v) in all)
        {
            if (!response.Headers.TryAddWithoutValidation(k, v)) response.Content.Headers.TryAddWithoutValidation(k, v);
        }
        return response;
    }

    private static List<KeyValuePair<string, string>> ParseQuery(string query)
    {
        var pairs = new List<KeyValuePair<string, string>>();
        foreach (var part in query.TrimStart('?').Split('&', StringSplitOptions.RemoveEmptyEntries))
        {
            var eq = part.IndexOf('=');
            var key = Uri.UnescapeDataString(eq < 0 ? part : part[..eq]);
            var value = eq < 0 ? "" : Uri.UnescapeDataString(part[(eq + 1)..]);
            pairs.Add(new(key, value));
        }
        return pairs;
    }
}

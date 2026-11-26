// The fixtures generated from the document (fixtures/examples.json) and the helpers the tests compare with.

using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using Xunit;

namespace Myle.Tests;

public static class Fixtures
{
    public static readonly JsonObject Root =
        JsonNode.Parse(System.IO.File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "fixtures", "examples.json")))!.AsObject();

    public static string ApiVersion => (string)Root["apiVersion"]!;
    public static string RequestId => (string)Root["requestId"]!;
    public static IEnumerable<JsonObject> Operations => Root["operations"]!.AsArray().Select(o => o!.AsObject());
    public static JsonObject ErrorClasses => Root["errorClasses"]!.AsObject();

    public static JsonObject Operation(string id) => Operations.Single(o => (string)o["id"]! == id);

    public static IEnumerable<object[]> OperationIds() => Operations.Select(o => new object[] { (string)o["id"]! });

    /// <summary>The file methods (<c>getInvoicePdf</c>): a fixture each, under the top-level <c>files</c>.</summary>
    public static IEnumerable<JsonObject> Files => Root["files"]!.AsArray().Select(f => f!.AsObject());

    public static JsonObject File(string id) => Files.Single(f => (string)f["id"]! == id);

    public static IEnumerable<object[]> FileIds() => Files.Select(f => new object[] { (string)f["id"]! });

    /// <summary>The bytes of a file fixture, base64-decoded: exactly what the SDK must hand back.</summary>
    public static byte[] FileBytes(JsonObject file) => Convert.FromBase64String((string)file["success"]!["base64"]!);

    /// <summary>The path of a fixture operation, with its example ids.</summary>
    public static string ConcretePath(JsonObject op)
    {
        var path = (string)op["path"]!;
        foreach (var (name, value) in op["request"]!["pathParams"]!.AsObject())
            path = path.Replace("{" + name + "}", Uri.EscapeDataString((string)value!), StringComparison.Ordinal);
        return path;
    }

    public static JsonObject Example(string opId) => Operation(opId)["success"]!["body"]!.DeepClone().AsObject();

    /// <summary>The fixture answer of a request: the file of a file method when it asks for its media type, else its operation's success.</summary>
    public static Reply? Reply(Received request)
    {
        foreach (var file in Files)
        {
            if ((string)file["method"]! != request.Method || ConcretePath(file) != request.Path) continue;
            if (request.Header("Accept") != (string)file["accept"]!) continue;
            var success = file["success"]!.AsObject();
            return new Reply((int)success["status"]!, Headers(success["headers"]!)) { Raw = FileBytes(file) };
        }
        foreach (var op in Operations)
        {
            if ((string)op["method"]! != request.Method || ConcretePath(op) != request.Path) continue;
            var success = op["success"]!.AsObject();
            return new Reply((int)success["status"]!, Headers(success["headers"]!), success["body"]?.DeepClone());
        }
        return null;
    }

    public static Dictionary<string, string> Headers(JsonNode node) =>
        node.AsObject().ToDictionary(kv => kv.Key, kv => (string)kv.Value!);

    public static object Envelope(string code, object? context = null) =>
        new { code, context = context ?? new { }, error = code + "!", request_id = "REQ" };

    public static JsonObject Product(int n)
    {
        var p = Example("getProduct");
        p["id"] = $"product_{n}";
        p["name"] = $"P{n}";
        return p;
    }

    /// <summary>The C# class of an IR error class: ProductBarcodeDuplicateError → ProductBarcodeDuplicateException.</summary>
    public static string ExceptionName(string irClass) =>
        (irClass.EndsWith("Error", StringComparison.Ordinal) ? irClass[..^5] : irClass) + "Exception";

    public static Type ExceptionType(string irClass) =>
        typeof(MyleClient).Assembly.GetType("Myle." + ExceptionName(irClass))
        ?? throw new Xunit.Sdk.XunitException($"no class Myle.{ExceptionName(irClass)}");

    /// <summary>A value of the SDK as JSON, through the source-generated metadata.</summary>
    public static JsonNode? ToJson(object? value) =>
        value is null ? null : JsonNode.Parse(JsonSerializer.Serialize(value, value.GetType(), MyleJsonContext.Default));

    /// <summary>Asserts two JSON values are equal: objects member by member, instants compared as instants.</summary>
    public static void AssertJsonEqual(JsonNode? expected, JsonNode? actual, string at = "$")
    {
        switch (expected)
        {
            case null:
                Assert.True(actual is null, $"{at}: expected null, got {actual?.ToJsonString()}");
                return;
            case JsonObject e:
                var a = Assert.IsType<JsonObject>(actual);
                Assert.True(e.Count == a.Count,
                    $"{at}: members [{string.Join(",", e.Select(x => x.Key))}] vs [{string.Join(",", a.Select(x => x.Key))}]");
                foreach (var (k, v) in e)
                {
                    Assert.True(a.ContainsKey(k), $"{at}.{k} missing");
                    AssertJsonEqual(v, a[k], $"{at}.{k}");
                }
                return;
            case JsonArray e:
                var arr = Assert.IsType<JsonArray>(actual);
                Assert.Equal(e.Count, arr.Count);
                for (var i = 0; i < e.Count; i++) AssertJsonEqual(e[i], arr[i], $"{at}[{i}]");
                return;
            default:
                Assert.NotNull(actual);
                var ev = expected.AsValue();
                var av = actual!.AsValue();
                if (ev.TryGetValue<string>(out var es) && av.TryGetValue<string>(out var @as) && es != @as
                    && es.Contains('T') && DateTimeOffset.TryParse(es, CultureInfo.InvariantCulture, DateTimeStyles.None, out var ed)
                    && DateTimeOffset.TryParse(@as, CultureInfo.InvariantCulture, DateTimeStyles.None, out var ad))
                {
                    Assert.Equal(ed, ad);
                    return;
                }
                Assert.True(JsonNode.DeepEquals(expected, actual), $"{at}: {expected.ToJsonString()} vs {actual.ToJsonString()}");
                return;
        }
    }
}

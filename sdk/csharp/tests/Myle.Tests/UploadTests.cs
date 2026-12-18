// The operations that receive a file (multipart/form-data): the parts that reach the wire, each way to give the file,
// the Idempotency-Key and the retries. Nothing here runs when the document has no such operation.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Text;
using System.Text.Json.Nodes;
using System.Threading.Tasks;
using Myle;
using Xunit;

namespace Myle.Tests;

public sealed class UploadTests
{
    public static IEnumerable<object[]> UploadIds() =>
        Fixtures.Operations.Where(o => o["upload"] is not null).Select(o => new object[] { (string)o["id"]! });

    private sealed record Part(string Name, string? FileName, string? ContentType, byte[] Data);

    private static int IndexOf(byte[] haystack, byte[] needle, int from)
    {
        var i = haystack.AsSpan(from).IndexOf(needle);
        return i < 0 ? -1 : i + from;
    }

    private static List<Part> Parts(Received request)
    {
        Assert.StartsWith("multipart/form-data; boundary=", request.ContentType);
        var boundary = request.ContentType!["multipart/form-data; boundary=".Length..];
        var body = request.Bytes!;
        var delimiter = Encoding.UTF8.GetBytes("--" + boundary);
        var next = Encoding.UTF8.GetBytes("\r\n--" + boundary);
        var crlf2 = Encoding.UTF8.GetBytes("\r\n\r\n");
        var parts = new List<Part>();
        var at = IndexOf(body, delimiter, 0);
        while (true)
        {
            var after = at + delimiter.Length;
            if (body[after] == (byte)'-') return parts;
            var headEnd = IndexOf(body, crlf2, after + 2);
            var head = Encoding.UTF8.GetString(body, after + 2, headEnd - after - 2);
            var end = IndexOf(body, next, headEnd + 4);
            string name = "";
            string? fileName = null;
            string? type = null;
            foreach (var line in head.Split("\r\n"))
            {
                if (line.StartsWith("Content-Disposition:", StringComparison.Ordinal))
                {
                    var n = System.Text.RegularExpressions.Regex.Match(line, "; name=\"([^\"]*)\"");
                    if (n.Success) name = n.Groups[1].Value;
                    var f = System.Text.RegularExpressions.Regex.Match(line, "filename=\"([^\"]*)\"");
                    if (f.Success) fileName = f.Groups[1].Value;
                }
                else if (line.StartsWith("Content-Type: ", StringComparison.Ordinal))
                {
                    type = line["Content-Type: ".Length..];
                }
            }
            parts.Add(new Part(name, fileName, type, body[(headEnd + 4)..end]));
            at = end + 2;
        }
    }

    internal static void AssertUpload(Received request, JsonObject upload)
    {
        var parts = Parts(request);
        var fields = upload["fields"]!.AsObject();
        Assert.Equal(fields.Count + 1, parts.Count);
        foreach (var part in parts)
        {
            if (part.Name == (string)upload["fileField"]!)
            {
                Assert.Equal(Convert.FromBase64String((string)upload["base64"]!), part.Data);
                Assert.Equal((string)upload["filename"]!, part.FileName);
                Assert.Equal("application/octet-stream", part.ContentType);
            }
            else
            {
                var want = fields[part.Name];
                Assert.NotNull(want);
                var text = want!.GetValueKind() == System.Text.Json.JsonValueKind.String ? (string)want! : want!.ToJsonString();
                Assert.Equal(text, Encoding.UTF8.GetString(part.Data));
                Assert.Null(part.FileName);
            }
        }
    }

    [Theory]
    [MemberData(nameof(UploadIds))]
    public async Task Every_kind_of_file_sends_the_same_bytes(string id)
    {
        var upload = Fixtures.Operation(id)["upload"]!.AsObject();
        var bytes = Convert.FromBase64String((string)upload["base64"]!);
        var path = Path.GetTempFileName();
        await File.WriteAllBytesAsync(path, bytes);
        try
        {
            var kinds = new Dictionary<string, FileUpload>
            {
                ["path"] = FileUpload.FromPath(path),
                ["bytes"] = FileUpload.FromBytes(bytes, "given.bin"),
                ["stream"] = FileUpload.FromStream(new MemoryStream(bytes), "s.bin"),
            };
            foreach (var (kind, file) in kinds)
            {
                var api = new MockApi();
                await OperationCalls.Uploads[id](api.Client(o => o.MaxRetries = 0), file);
                var sent = Parts(Assert.Single(api.Received)).Single(p => p.Name == (string)upload["fileField"]!);
                Assert.True(bytes.AsSpan().SequenceEqual(sent.Data), kind);
                // The fixture's `filename` field names the part: it wins over the file's own name.
                Assert.Equal((string)upload["filename"]!, sent.FileName);
            }
        }
        finally
        {
            File.Delete(path);
        }
    }

    [Theory]
    [MemberData(nameof(UploadIds))]
    public async Task A_retry_sends_the_same_bytes_and_the_same_key(string id)
    {
        var upload = Fixtures.Operation(id)["upload"]!.AsObject();
        var bytes = Convert.FromBase64String((string)upload["base64"]!);
        var api = new MockApi();
        api.On((_, attempt) => attempt == 1 ? new Reply(503, Body: new JsonObject
        {
            ["code"] = "core.unavailable", ["context"] = new JsonObject(), ["error"] = "x", ["request_id"] = "x",
        }) : null);
        await OperationCalls.Uploads[id](api.Client(o => o.MaxRetries = 1), FileUpload.FromStream(new MemoryStream(bytes), "r.bin"));
        Assert.Equal(2, api.Received.Count);
        Assert.Equal(api.Received[0].Header("Idempotency-Key"), api.Received[1].Header("Idempotency-Key"));
        Assert.NotNull(api.Received[0].Header("Idempotency-Key"));
        foreach (var request in api.Received)
        {
            Assert.True(bytes.AsSpan().SequenceEqual(Parts(request).Single(p => p.FileName is not null).Data));
        }
    }
}

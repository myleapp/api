// Every operation of the document, called through the SDK against the mock: the request it sends (method, path,
// body, headers) and what it makes of the answer; then every error code the operation declares, thrown as its class;
// every file method (its own fixture: bytes, name, errors); and the catalogue's class tree.

using System;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Text.RegularExpressions;
using System.Threading.Tasks;
using Xunit;

namespace Myle.Tests;

public class OperationsTests
{
    private static MyleClient Client(MockApi api) => api.Client(o => o.MaxRetries = 0);

    [Fact]
    public void Every_operation_of_the_fixtures_has_a_generated_call()
    {
        Assert.Equal(Fixtures.Operations.Select(o => (string)o["id"]!).OrderBy(x => x), OperationCalls.All.Keys.OrderBy(x => x));
        Assert.Equal(Fixtures.Files.Select(f => (string)f["id"]!).OrderBy(x => x), OperationCalls.Files.Keys.OrderBy(x => x));
    }

    [Theory]
    [MemberData(nameof(Fixtures.OperationIds), MemberType = typeof(Fixtures))]
    public async Task Request_and_parsing(string id)
    {
        var op = Fixtures.Operation(id);
        var api = new MockApi();
        var result = await OperationCalls.All[id](Client(api));

        var received = Assert.Single(api.Received);
        Assert.Equal((string)op["method"]!, received.Method);
        Assert.Equal(Fixtures.ConcretePath(op), received.Path);
        Assert.Equal("Bearer test-key", received.Header("Authorization"));
        Assert.Equal(Fixtures.ApiVersion, received.Header("Myle-API-Version"));
        Assert.Matches(new Regex(@"^sdk-csharp/[0-9A-Za-z.+-]+$"), received.Header("Myle-Client")!);
        Assert.Equal("application/json", received.Header("Accept"));
        var body = op["request"]!["body"];
        if (op["upload"] is JsonObject upload)
        {
            UploadTests.AssertUpload(received, upload);
            Assert.NotNull(received.Header("Idempotency-Key"));
        }
        else if (body is not null)
        {
            Fixtures.AssertJsonEqual(body, received.Json);
        }
        else
        {
            Assert.True(string.IsNullOrEmpty(received.Body), $"{id}: a body was sent");
        }
        if ((string)op["method"]! == "POST") Assert.NotNull(received.Header("Idempotency-Key"));
        if ((string)op["method"]! == "GET") Assert.Null(received.Header("Idempotency-Key"));

        var success = op["success"]!.AsObject();
        switch ((string)op["call"]!["kind"]!)
        {
            case "single":
                var resource = Assert.IsAssignableFrom<MyleObject>(result);
                Fixtures.AssertJsonEqual(success["body"], Fixtures.ToJson(result));
                Assert.Equal((string?)success["headers"]!["ETag"], resource.ETag);
                Assert.Equal(Fixtures.RequestId, resource.LastResponse!.RequestId);
                break;
            case "list":
                var page = result!;
                var data = (System.Collections.IEnumerable)page.GetType().GetProperty("Data")!.GetValue(page)!;
                var items = new JsonArray(data.Cast<object>().Select(x => x is string s ? JsonValue.Create(s) : Fixtures.ToJson(x)).ToArray());
                Fixtures.AssertJsonEqual(success["body"]!["data"], items);
                break;
            default:
                Assert.Null(result);
                break;
        }
    }

    [Theory]
    [MemberData(nameof(Fixtures.OperationIds), MemberType = typeof(Fixtures))]
    public async Task Every_declared_error_code_is_thrown_as_its_class(string id)
    {
        var op = Fixtures.Operation(id);
        var api = new MockApi();
        foreach (var error in op["errors"]!.AsArray().Select(e => e!.AsObject()))
        {
            var body = error["body"]!.DeepClone();
            api.On((_, _) => new Reply((int)error["status"]!, Body: body));
            var thrown = await Assert.ThrowsAnyAsync<MyleApiException>(() => OperationCalls.All[id](Client(api)));
            AssertError(error, thrown);
        }
    }

    internal static void AssertError(JsonObject error, MyleApiException thrown)
    {
        var expected = Fixtures.ExceptionType((string)error["class"]!);
        Assert.Equal(expected, thrown.GetType());
        Assert.Equal((int)error["status"]!, thrown.Status);
        Assert.Equal((string)error["code"]!, thrown.Code);
        Fixtures.AssertJsonEqual(error["body"]!["context"], JsonNode.Parse(thrown.Context.GetRawText()));
        Assert.Equal((string)error["body"]!["error"]!, thrown.Message);
        Assert.Equal((string)error["body"]!["request_id"]!, thrown.RequestId);
        // A code with a context schema exposes it typed, with the same members.
        var typed = expected.GetProperty("Context", BindingFlags.Public | BindingFlags.Instance | BindingFlags.DeclaredOnly);
        if (typed is not null)
        {
            var context = typed.GetValue(thrown);
            Assert.NotNull(context);
            Fixtures.AssertJsonEqual(error["body"]!["context"], Fixtures.ToJson(context));
        }
    }

    [Theory]
    [MemberData(nameof(Fixtures.FileIds), MemberType = typeof(Fixtures))]
    public async Task Every_file_method_downloads_the_bytes_untouched(string id)
    {
        var file = Fixtures.File(id);
        var api = new MockApi();
        var result = await OperationCalls.Files[id](Client(api));

        var received = Assert.Single(api.Received);
        Assert.Equal((string)file["method"]!, received.Method);
        Assert.Equal(Fixtures.ConcretePath(file), received.Path);
        Assert.Equal((string)file["accept"]!, received.Header("Accept"));
        Assert.Equal("Bearer test-key", received.Header("Authorization"));
        Assert.Equal(Fixtures.ApiVersion, received.Header("Myle-API-Version"));
        Assert.Null(received.Header("If-Match"));
        Assert.Null(received.Header("Idempotency-Key"));
        var query = file["request"]!["query"]!.AsObject()
            .Select(kv => new KeyValuePair<string, string>(kv.Key, (string)kv.Value!)).OrderBy(kv => kv.Key);
        Assert.Equal(query, received.Query.OrderBy(kv => kv.Key));
        if (file["request"]!["body"] is null) Assert.Null(received.Body);

        var success = file["success"]!.AsObject();
        Assert.Equal(Fixtures.FileBytes(file), result.Content);
        Assert.Equal((string)success["headers"]!["Content-Type"]!, result.ContentType);
        Assert.Equal((string?)file["filename"], result.FileName);
        Assert.Equal((int)success["status"]!, result.LastResponse.Status);
        Assert.Equal(Fixtures.RequestId, result.LastResponse.RequestId);

        // Errors of a file download are JSON, thrown as their class like any call's.
        foreach (var error in file["errors"]!.AsArray().Select(e => e!.AsObject()))
        {
            var body = error["body"]!.DeepClone();
            api.On((_, _) => new Reply((int)error["status"]!, Body: body));
            var thrown = await Assert.ThrowsAnyAsync<MyleApiException>(() => OperationCalls.Files[id](Client(api)));
            AssertError(error, thrown);
        }
    }

    [Fact]
    public void Every_error_code_of_the_catalogue_has_its_class_extending_its_status_class()
    {
        var statusClasses = new Dictionary<int, Type>
        {
            [400] = typeof(BadRequestException), [401] = typeof(AuthenticationException),
            [402] = typeof(PaymentRequiredException), [403] = typeof(PermissionDeniedException),
            [404] = typeof(NotFoundException), [405] = typeof(MethodNotAllowedException),
            [406] = typeof(NotAcceptableException), [409] = typeof(ConflictException),
            [412] = typeof(PreconditionFailedException), [413] = typeof(PayloadTooLargeException),
            [415] = typeof(UnsupportedMediaTypeException), [422] = typeof(UnprocessableEntityException),
            [429] = typeof(RateLimitException), [500] = typeof(InternalServerErrorException),
            [502] = typeof(BadGatewayException), [503] = typeof(ServiceUnavailableException),
        };
        Assert.Equal(Fixtures.ErrorClasses.Count, MyleErrorCatalog.ExceptionTypes.Count);
        foreach (var (code, irClass) in Fixtures.ErrorClasses)
        {
            var type = Fixtures.ExceptionType((string)irClass!);
            Assert.Equal(code, type.GetField("ErrorCode")!.GetValue(null));
            Assert.Equal(type, MyleErrorCatalog.ExceptionTypes[code]);
            var status = (int?)type.GetProperty("ErrorStatus")!.GetValue(null);
            Assert.Equal(status is null ? typeof(MyleApiException) : statusClasses.GetValueOrDefault(status.Value, typeof(MyleApiException)), type.BaseType);
            Assert.True(typeof(MyleApiException).IsAssignableFrom(type));
            Assert.True(typeof(MyleException).IsAssignableFrom(type));
        }
        Assert.True(typeof(MyleTimeoutException).IsSubclassOf(typeof(MyleConnectionException)));
        Assert.True(typeof(MyleConnectionException).IsSubclassOf(typeof(MyleException)));
        Assert.True(typeof(BadGatewayException).IsSubclassOf(typeof(InternalServerErrorException)));
    }
}

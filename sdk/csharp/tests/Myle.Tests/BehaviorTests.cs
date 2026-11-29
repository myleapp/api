// The client's behavior: pagination, retries, idempotency keys, Retry-After, If-Match, merge patches, deprecation
// notices, headers, tolerance, timeouts, connections. Against the mock handler, no network.

using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net.Http;
using System.Text.Json;
using System.Text.Json.Nodes;
using System.Threading;
using System.Threading.Tasks;
using Xunit;

namespace Myle.Tests;

public class PaginationTests
{
    private const string Org = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private const string ListPath = $"/organizations/{Org}/articles";

    private static readonly Dictionary<string, JsonObject> Pages = new()
    {
        [""] = new JsonObject { ["data"] = new JsonArray(Fixtures.Article(1), Fixtures.Article(2)), ["nextCursor"] = "c2" },
        ["c2"] = new JsonObject { ["data"] = new JsonArray(Fixtures.Article(3)), ["nextCursor"] = "c3" },
        ["c3"] = new JsonObject { ["data"] = new JsonArray(Fixtures.Article(4)) },
    };

    private static MockApi Paged() => new MockApi().On((r, _) =>
        r.Path == ListPath ? new Reply(200, Body: Pages[r.QueryOne("cursor") ?? ""].DeepClone()) : null);

    [Fact]
    public async Task Await_foreach_follows_nextCursor_passing_the_filters_each_time()
    {
        var api = Paged();
        var names = new List<string>();
        var list = api.Client().Organization(Org).Articles.ListAsync(new ArticleListParams
        {
            Status = [ArticleStatus.Active],
            Tag = ["bio", "local"],
            UpdatedAfter = new DateTimeOffset(2026, 11, 1, 8, 0, 0, TimeSpan.FromHours(1)),
            Sort = ArticleSort.UpdatedAtDesc,
        });
        await foreach (var p in list) names.Add(p.Name);
        Assert.Equal(new[] { "P1", "P2", "P3", "P4" }, names);
        Assert.Equal(new string?[] { null, "c2", "c3" }, api.Received.Select(r => r.QueryOne("cursor")));
        foreach (var r in api.Received)
        {
            Assert.Equal(new[] { "ACTIVE" }, r.QueryAll("status"));
            Assert.Equal(new[] { "bio", "local" }, r.QueryAll("tag"));
            Assert.Equal("2026-11-01T07:00:00Z", r.QueryOne("updatedAfter"));
            Assert.Equal("-updatedAt", r.QueryOne("sort"));
        }
    }

    [Fact]
    public async Task FirstPage_NextPage_HasMore_ToList()
    {
        var api = Paged();
        var list = api.Client().Organization(Org).Articles.ListAsync(new ArticleListParams { Limit = 2 });
        var first = await list.FirstPageAsync();
        Assert.Equal(2, first.Data.Count);
        Assert.True(first.HasMore);
        Assert.Equal("c2", first.NextCursor);
        Assert.Equal("2", api.Received[0].QueryOne("limit"));
        Assert.Equal(Fixtures.RequestId, first.LastResponse.RequestId);
        var second = await first.NextPageAsync();
        Assert.Single(second!.Data);
        var third = await second.NextPageAsync();
        Assert.False(third!.HasMore);
        Assert.Null(await third.NextPageAsync());
        Assert.Equal(3, (await list.ToListAsync(max: 3)).Count);
        Assert.Equal(4, (await list.ToListAsync()).Count);
        var pages = new List<int>();
        await foreach (var page in list.PagesAsync()) pages.Add(page.Data.Count);
        Assert.Equal(new[] { 2, 1, 1 }, pages);
    }

    [Fact]
    public async Task A_given_cursor_starts_there_and_ToList_stops_at_max_without_another_page()
    {
        var api = Paged();
        var names = new List<string>();
        await foreach (var p in api.Client().Organization(Org).Articles.ListAsync(new ArticleListParams { Cursor = "c2" }))
            names.Add(p.Name);
        Assert.Equal(new[] { "P3", "P4" }, names);

        api = Paged();
        Assert.Equal(2, (await api.Client().Organization(Org).Articles.ListAsync().ToListAsync(max: 2)).Count);
        Assert.Single(api.Received);
        Assert.Empty(await api.Client().Organization(Org).Articles.ListAsync().ToListAsync(max: 0));
        Assert.Single(api.Received);
    }

    [Fact]
    public async Task A_list_without_a_cursor_parameter_is_one_page_whatever_nextCursor_says()
    {
        var api = new MockApi().On((_, _) => new Reply(200, Body: new { data = new[] { "a", "b" }, nextCursor = "ignored" }));
        var tags = new List<string>();
        await foreach (var t in api.Client().Organization(Org).Articles.ListTagsAsync()) tags.Add(t);
        Assert.Equal(new[] { "a", "b" }, tags);
        Assert.Single(api.Received);
        Assert.False((await api.Client().Organization(Org).Articles.ListTagsAsync().FirstPageAsync()).HasMore);
    }

    [Fact]
    public async Task Nothing_is_requested_until_iteration_and_cancellation_stops_it()
    {
        var api = Paged();
        var list = api.Client().Organization(Org).Articles.ListAsync();
        Assert.Empty(api.Received);
        using var cts = new CancellationTokenSource();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(async () =>
        {
            await foreach (var _ in list.WithCancellation(cts.Token)) cts.Cancel();
        });
        Assert.Single(api.Received);
    }
}

public class RetryTests
{
    private const string Org = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private const string Article = "article_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";

    private static ArticleCreateParams Body() => new() { Number = "A1", Name = "Foin", VatRate = "5.5" };

    [Fact]
    public async Task One_idempotency_key_per_call_the_same_on_its_retries()
    {
        var api = new MockApi().On((r, attempt) =>
            r.Method == "POST" && attempt == 1 ? new Reply(503, Body: Fixtures.Envelope("core.unavailable")) : null);
        var created = await api.Client(o => o.MaxRetries = 2).Organization(Org).Articles.CreateAsync(Body());
        Assert.Equal("article", created.Object);
        var keys = api.Received.Select(r => r.Header("Idempotency-Key")).ToList();
        Assert.Equal(2, keys.Count);
        Assert.Matches("^[0-9a-f-]{36}$", keys[0]);
        Assert.Equal(keys[0], keys[1]);
        api.On(null);
        await api.Client().Organization(Org).Articles.CreateAsync(Body());
        Assert.NotEqual(keys[0], api.Received[0].Header("Idempotency-Key"));
    }

    [Fact]
    public async Task A_dropped_connection_is_retried_with_the_same_key_the_caller_can_choose()
    {
        var api = new MockApi().On((r, attempt) => r.Method == "POST" && attempt == 1 ? Reply.Dropped : null);
        await api.Client(o => o.MaxRetries = 1).Organization(Org).Articles
            .CreateAsync(Body(), new RequestOptions { IdempotencyKey = "order-2026-0042" });
        Assert.Equal(new[] { "order-2026-0042", "order-2026-0042" }, api.Received.Select(r => r.Header("Idempotency-Key")));
    }

    [Fact]
    public async Task A_replay_is_told_by_LastResponse()
    {
        var api = new MockApi().On((r, _) => r.Method == "POST"
            ? new Reply(201, new() { ["Myle-Idempotent-Replayed"] = "true", ["ETag"] = "\"7\"" }, Fixtures.Article(9))
            : null);
        var created = await api.Client().Organization(Org).Articles.CreateAsync(Body());
        Assert.True(created.LastResponse!.IdempotentReplayed);
        Assert.Equal("\"7\"", created.ETag);
        Assert.Equal(201, created.LastResponse.Status);
    }

    [Fact]
    public async Task A_write_without_an_idempotency_key_is_not_retried_on_a_5xx()
    {
        var api = new MockApi().On((_, _) => new Reply(500, Body: Fixtures.Envelope("core.internal-error")));
        await Assert.ThrowsAsync<CoreInternalException>(() =>
            api.Client(o => o.MaxRetries = 2).Organization(Org).Articles.UpdateAsync(Article, new ArticleUpdateParams { Name = "x" }));
        Assert.Single(api.Received);
        // Nor on a dropped connection.
        api.On((_, _) => Reply.Dropped);
        await Assert.ThrowsAsync<MyleConnectionException>(() =>
            api.Client(o => o.MaxRetries = 2).Organization(Org).Articles.UpdateAsync(Article, new ArticleUpdateParams { Name = "x" }));
        Assert.Single(api.Received);
    }

    [Fact]
    public async Task A_get_is_retried_on_a_5xx_then_the_error_is_thrown()
    {
        var api = new MockApi().On((_, _) => new Reply(502, Body: Fixtures.Envelope("core.bad-gateway", new { service = "einvoicing" })));
        var e = await Assert.ThrowsAsync<CoreBadGatewayException>(() =>
            api.Client(o => o.MaxRetries = 1).Organization(Org).Articles.GetAsync(Article));
        Assert.Equal("einvoicing", e.Context.Service);
        Assert.IsAssignableFrom<BadGatewayException>(e);
        Assert.Equal(2, api.Received.Count);
    }

    [Fact]
    public async Task Idempotency_key_reused_is_not_retried_and_in_use_is_retried_with_the_same_key()
    {
        var api = new MockApi().On((_, _) => new Reply(422, Body: Fixtures.Envelope("core.idempotency-key-reused")));
        await Assert.ThrowsAsync<CoreIdempotencyKeyReusedException>(() => api.Client().Organization(Org).Articles.CreateAsync(Body()));
        Assert.Single(api.Received);

        api.On((_, attempt) => attempt == 1
            ? new Reply(409, new() { ["Retry-After"] = "0" }, Fixtures.Envelope("core.idempotency-key-in-use"))
            : null);
        await api.Client().Organization(Org).Articles.CreateAsync(Body());
        Assert.Equal(2, api.Received.Count);
        Assert.Equal(api.Received[0].Header("Idempotency-Key"), api.Received[1].Header("Idempotency-Key"));
    }

    [Fact]
    public async Task A_429_waits_Retry_After_seconds_then_retries_even_a_write_without_key()
    {
        var api = new MockApi().On((_, attempt) => attempt == 1
            ? new Reply(429, new() { ["Retry-After"] = "1" }, Fixtures.Envelope("core.rate-limited", new { policy = "write" }))
            : null);
        var watch = Stopwatch.StartNew();
        var updated = await api.Client().Organization(Org).Articles.UpdateAsync(Article, new ArticleUpdateParams { Name = "x" });
        Assert.True(watch.ElapsedMilliseconds >= 950, $"waited {watch.ElapsedMilliseconds} ms");
        Assert.Equal("article", updated.Object);
        Assert.Equal(2, api.Received.Count);
    }

    [Fact]
    public async Task A_429_with_an_HTTP_date_waits_until_then()
    {
        var api = new MockApi().On((_, attempt) => attempt == 1
            ? new Reply(429, new() { ["Retry-After"] = DateTimeOffset.UtcNow.AddSeconds(2).ToString("r", CultureInfo.InvariantCulture) },
                Fixtures.Envelope("core.rate-limited", new { policy = "read" }))
            : null);
        var watch = Stopwatch.StartNew();
        await api.Client().Organization(Org).Articles.GetAsync(Article);
        Assert.True(watch.ElapsedMilliseconds >= 900, $"waited {watch.ElapsedMilliseconds} ms");
        Assert.Equal(2, api.Received.Count);
    }

    [Fact]
    public void Retry_After_reads_seconds_and_HTTP_dates()
    {
        var now = new DateTimeOffset(2026, 11, 22, 10, 0, 0, TimeSpan.Zero);
        Assert.Equal(TimeSpan.FromSeconds(3), MyleHttp.ParseRetryAfter("3", now));
        Assert.Equal(TimeSpan.FromSeconds(1.5), MyleHttp.ParseRetryAfter("1.5", now));
        Assert.Equal(TimeSpan.FromSeconds(30), MyleHttp.ParseRetryAfter("Sun, 22 Nov 2026 10:00:30 GMT", now));
        Assert.Equal(TimeSpan.Zero, MyleHttp.ParseRetryAfter("Sun, 22 Nov 2026 09:00:00 GMT", now));
        Assert.Null(MyleHttp.ParseRetryAfter("soon", now));
        Assert.Null(MyleHttp.ParseRetryAfter(null, now));
        for (var attempt = 0; attempt < 8; attempt++)
        {
            var max = Math.Min(8, 0.5 * Math.Pow(2, attempt));
            var delay = MyleHttp.Backoff(attempt).TotalSeconds;
            Assert.InRange(delay, max * 0.75 - 1e-9, max);
        }
    }

    [Fact]
    public async Task When_retries_run_out_the_typed_error_carries_RetryAfter_and_the_policy()
    {
        var api = new MockApi().On((_, _) =>
            new Reply(429, new() { ["Retry-After"] = "0" }, Fixtures.Envelope("core.rate-limited", new { policy = "read" })));
        var e = await Assert.ThrowsAsync<CoreRateLimitedException>(() =>
            api.Client(o => o.MaxRetries = 2).Organization(Org).Articles.GetAsync(Article));
        Assert.IsAssignableFrom<RateLimitException>(e);
        Assert.Equal("read", e.Context.Policy);
        Assert.Equal(TimeSpan.Zero, e.RetryAfter);
        Assert.Equal(3, api.Received.Count);
    }

    [Fact]
    public async Task A_Retry_After_longer_than_a_minute_is_not_waited_for()
    {
        var api = new MockApi().On((_, _) =>
            new Reply(429, new() { ["Retry-After"] = "3600" }, Fixtures.Envelope("core.rate-limited", new { policy = "read" })));
        var e = await Assert.ThrowsAsync<CoreRateLimitedException>(() => api.Client().Organization(Org).Articles.GetAsync(Article));
        Assert.Equal(TimeSpan.FromHours(1), e.RetryAfter);
        Assert.Single(api.Received);
    }

    [Fact]
    public async Task MaxRetries_of_a_call_overrides_the_clients()
    {
        var api = new MockApi().On((_, _) => new Reply(503, Body: Fixtures.Envelope("core.unavailable")));
        await Assert.ThrowsAsync<CoreUnavailableException>(() =>
            api.Client(o => o.MaxRetries = 0).Organization(Org).Articles.GetAsync(Article, new RequestOptions { MaxRetries = 1 }));
        Assert.Equal(2, api.Received.Count);
    }
}

public class ConditionalTests
{
    private const string Org = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private const string Article = "article_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private const string ArticlePath = $"/organizations/{Org}/articles/{Article}";
    private const string Current = "\"2\"";

    private static MockApi Conditional() => new MockApi().On((r, _) =>
    {
        if (r.Path != ArticlePath) return null;
        if (r.Method == "GET") return new Reply(200, new() { ["ETag"] = Current }, Fixtures.Article(1));
        var ifMatch = r.Header("If-Match");
        if (ifMatch is not null && ifMatch != Current) return new Reply(412, Body: Fixtures.Envelope("core.precondition-failed"));
        return r.Method == "DELETE" ? new Reply(204) : new Reply(200, new() { ["ETag"] = "\"3\"" }, Fixtures.Article(1));
    });

    [Fact]
    public async Task Every_single_resource_carries_its_ETag_and_LastResponse()
    {
        var api = Conditional();
        var p = await api.Client().Organization(Org).Articles.GetAsync(Article);
        Assert.Equal(Current, p.ETag);
        Assert.Equal(200, p.LastResponse!.Status);
        Assert.Equal(Fixtures.RequestId, p.LastResponse.RequestId);
        var json = JsonSerializer.Serialize(p, MyleJsonContext.Default.Article);
        Assert.DoesNotContain("ETag", json, StringComparison.Ordinal);
        Assert.DoesNotContain("LastResponse", json, StringComparison.Ordinal);
    }

    [Fact]
    public async Task IfMatch_takes_the_resource_or_its_etag_and_a_stale_one_throws_412()
    {
        var api = Conditional();
        var articles = api.Client().Organization(Org).Articles;
        var p = await articles.GetAsync(Article);
        var updated = await articles.UpdateAsync(Article, new ArticleUpdateParams { Name = "x" }, new RequestOptions { IfMatch = p });
        Assert.Equal(Current, api.Received[1].Header("If-Match"));
        Assert.Equal("application/merge-patch+json", api.Received[1].ContentType);
        Assert.Equal("\"3\"", updated.ETag);
        var e = await Assert.ThrowsAsync<CorePreconditionFailedException>(() =>
            articles.UpdateAsync(Article, new ArticleUpdateParams { Name = "y" }, new RequestOptions { IfMatch = "\"1\"" }));
        Assert.Equal(412, e.Status);
        Assert.IsAssignableFrom<PreconditionFailedException>(e);
        await Assert.ThrowsAsync<CorePreconditionFailedException>(() =>
            articles.DeleteAsync(Article, new RequestOptions { IfMatch = "\"1\"" }));
        await articles.DeleteAsync(Article, new RequestOptions { IfMatch = Current });
        Assert.Equal(Current, api.Received[^1].Header("If-Match"));
    }

    [Fact]
    public async Task IfMatch_or_IdempotencyKey_on_an_operation_that_takes_none_is_refused_before_sending()
    {
        var api = Conditional();
        await Assert.ThrowsAsync<ArgumentException>(() =>
            api.Client().Organization(Org).Articles.GetAsync(Article, new RequestOptions { IfMatch = Current }));
        await Assert.ThrowsAsync<ArgumentException>(() =>
            api.Client().Organization(Org).Articles.GetAsync(Article, new RequestOptions { IdempotencyKey = "k" }));
        Assert.Empty(api.Received);
    }

    [Fact]
    public async Task A_merge_patch_sends_null_to_clear_and_leaves_out_what_is_not_assigned()
    {
        var api = Conditional();
        await api.Client().Organization(Org).Articles.UpdateAsync(Article,
            new ArticleUpdateParams { AccountingNumber = null, Name = "x", Tags = new[] { "bio" } });
        Fixtures.AssertJsonEqual(JsonNode.Parse("""{"accountingNumber":null,"name":"x","tags":["bio"]}"""), api.Received[0].Json);
        IReadOnlyList<string>? tags = null;
        await api.Client().Organization(Org).Articles.UpdateAsync(Article,
            new ArticleUpdateParams { Tags = Optional.Of(tags), UnitPrice = new Money { Amount = "3.10", Currency = "EUR" } });
        Fixtures.AssertJsonEqual(JsonNode.Parse("""{"tags":null,"unitPrice":{"amount":"3.10","currency":"EUR"}}"""), api.Received[1].Json);
        await api.Client().Organization(Org).Articles.UpdateAsync(Article, new ArticleUpdateParams());
        Assert.Equal("{}", api.Received[2].Body);
        Assert.False(new ArticleUpdateParams().Name.IsSet);
        Assert.True(new ArticleUpdateParams { Name = null }.Name.IsSet);
    }

    [Fact]
    public async Task Nested_request_objects_are_sent_with_their_wire_names_and_optional_members_left_out()
    {
        var api = new MockApi();
        await api.Client().Organization(Org).Invoices.CreateAsync(new InvoiceCreateParams
        {
            CompanyId = "company_1",
            Lines =
            [
                new InvoiceLineInput { Name = "Foin", Quantity = "2", UnitPrice = new Money { Amount = "12.50", Currency = "EUR" }, VatRate = "5.5", DiscountRate = "10" },
            ],
            Tags = ["bio"],
        });
        Fixtures.AssertJsonEqual(JsonNode.Parse("""
            {"companyId":"company_1","lines":[{"name":"Foin","quantity":"2","unitPrice":{"amount":"12.50","currency":"EUR"},
             "vatRate":"5.5","discountRate":"10"}],"tags":["bio"]}
            """), api.Received[0].Json);
        Assert.Equal("application/json", api.Received[0].ContentType);
    }
}

public class HeadersTests
{
    private const string Org = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private const string Article = "article_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";

    [Fact]
    public async Task Version_client_language_authorization_and_extra_headers()
    {
        var api = new MockApi();
        await api.Client(o => { o.ApiVersion = "2027-03-01"; o.AcceptLanguage = "fr"; }).Me.GetAsync();
        var h = api.Received[0];
        Assert.Equal("2027-03-01", h.Header("Myle-API-Version"));
        Assert.Equal("fr", h.Header("Accept-Language"));
        Assert.Equal("Bearer test-key", h.Header("Authorization"));
        Assert.Equal("sdk-csharp/" + MyleClient.SdkVersion, h.Header("Myle-Client"));
        Assert.Equal(MyleClient.DefaultApiVersion, Fixtures.ApiVersion);
        await api.Client().Me.GetAsync(new RequestOptions
        {
            AcceptLanguage = "en",
            Headers = new Dictionary<string, string> { ["traceparent"] = "00-abc-def-01" },
        });
        Assert.Equal(Fixtures.ApiVersion, api.Received[1].Header("Myle-API-Version"));
        Assert.Equal("en", api.Received[1].Header("Accept-Language"));
        Assert.Equal("00-abc-def-01", api.Received[1].Header("traceparent"));
        await api.Client(o =>
        {
            o.MyleClientHeader = "my-app/1.2.0 (42)";
            o.DefaultHeaders = new Dictionary<string, string> { ["X-Debug"] = "1" };
        }).Me.GetAsync(CancellationToken.None);
        Assert.Equal("my-app/1.2.0 (42)", api.Received[2].Header("Myle-Client"));
        Assert.Equal("1", api.Received[2].Header("X-Debug"));
        Assert.Null(api.Received[2].Header("Accept-Language"));
        Assert.Equal("2027-03-01", api.Client(o => o.ApiVersion = "2027-03-01").ApiVersion);
    }

    [Fact]
    public void A_malformed_ApiVersion_is_refused_before_any_call()
    {
        Assert.Throws<MyleException>(() => new MockApi().Client(o => o.ApiVersion = "latest"));
    }

    [Fact]
    public async Task Deprecation_and_Sunset_call_OnDeprecation_once_per_operation_and_client()
    {
        var notices = new List<DeprecationNotice>();
        var api = new MockApi().On((r, _) => new Reply(200, new()
        {
            ["Deprecation"] = "@1772323200",
            ["Sunset"] = "Tue, 01 Sep 2027 00:00:00 GMT",
            ["Link"] = "<https://developers.myleapp.fr/changelog/2027-03-01>; rel=\"deprecation\"",
        }, r.Path.EndsWith("/me", StringComparison.Ordinal) ? Fixtures.Example("getMe") : Fixtures.Article(1)));
        var client = api.Client(o => o.OnDeprecation = notices.Add);
        await client.Me.GetAsync();
        await client.Me.GetAsync();
        await client.Organization(Org).Articles.GetAsync(Article);
        Assert.Equal(2, notices.Count);
        Assert.Equal(new DeprecationNotice("getMe", "GET", "/me", Fixtures.ApiVersion, "@1772323200",
            "Tue, 01 Sep 2027 00:00:00 GMT", "https://developers.myleapp.fr/changelog/2027-03-01"), notices[0]);
        Assert.Equal("getArticle", notices[1].OperationId);
        Assert.Contains("Move to a newer ApiVersion", notices[0].Describe(), StringComparison.Ordinal);
        // Another client notices again.
        await api.Client(o => o.OnDeprecation = notices.Add).Me.GetAsync();
        Assert.Equal(3, notices.Count);
        // The default handler is a line on the standard error; null silences it.
        Assert.NotNull(new MyleClientOptions().OnDeprecation);
    }

    [Fact]
    public async Task Unknown_codes_fall_back_on_their_status_class()
    {
        var api = new MockApi().On((_, _) => new Reply(401, Body: Fixtures.Envelope("auth.credential.something-new")));
        var e = await Assert.ThrowsAnyAsync<MyleApiException>(() => api.Client().Me.GetAsync());
        Assert.Equal(typeof(AuthenticationException), e.GetType());
        Assert.Equal("auth.credential.something-new", e.Code);
        api.On((_, _) => new Reply(418, Body: Fixtures.Envelope("core.teapot")));
        Assert.Equal(typeof(MyleApiException), (await Assert.ThrowsAnyAsync<MyleApiException>(() => api.Client().Me.GetAsync())).GetType());
        api.On((_, _) => new Reply(504, Body: "<html>gateway timeout</html>"));
        var gateway = await Assert.ThrowsAnyAsync<MyleApiException>(() => api.Client(o => o.MaxRetries = 0).Me.GetAsync());
        Assert.Equal(typeof(InternalServerErrorException), gateway.GetType());
        Assert.Equal("", gateway.Code);
        Assert.Equal("<html>gateway timeout</html>", gateway.Message);
        Assert.Equal(JsonValueKind.Object, gateway.Context.ValueKind);
        api.On((_, _) => new Reply(404, Body: Fixtures.Envelope("core.not-found", new { kind = "article", name = Article })));
        var notFound = await Assert.ThrowsAsync<CoreNotFoundException>(() => api.Client().Organization(Org).Articles.GetAsync(Article));
        Assert.Equal("article", notFound.Context.Kind);
        Assert.Equal("article", ((MyleApiException)notFound).Context.GetProperty("kind").GetString());
    }

    [Fact]
    public async Task Unknown_members_and_enum_values_are_kept()
    {
        var body = Fixtures.Article(1);
        body["status"] = "ARCHIVED";
        body["futureMember"] = new JsonObject { ["x"] = 1 };
        body["barcodes"] = new JsonArray(new JsonObject { ["id"] = "barcode_1", ["value"] = "123", ["format"] = "QR", ["isPrimary"] = true });
        var api = new MockApi().On((_, _) => new Reply(200, Body: body));
        var p = await api.Client().Organization(Org).Articles.GetAsync(Article);
        Assert.Equal("ARCHIVED", p.Status.Value);
        Assert.False(p.Status.IsKnown);
        Assert.NotEqual(ArticleStatus.Active, p.Status);
        Assert.True(ArticleStatus.Active.IsKnown);
        Assert.Equal(ArticleStatus.Active, (ArticleStatus)"ACTIVE");
        Assert.Equal("QR", p.Barcodes[0].Format.Value);
        Assert.Equal(1, p.ExtensionData!["futureMember"].GetProperty("x").GetInt32());
        Fixtures.AssertJsonEqual(body, Fixtures.ToJson(p));
    }

    [Fact]
    public async Task Records_compare_by_their_members()
    {
        var api = new MockApi();
        var a = await api.Client().Organization(Org).Articles.GetAsync(Article);
        var b = await api.Client().Organization(Org).Articles.GetAsync(Article);
        Assert.Equal(a.UnitPrice, b.UnitPrice);
        Assert.Equal(a.UnitPrice! with { }, b.UnitPrice);
        Assert.NotEqual(a.UnitPrice, b.UnitPrice! with { Amount = "0" });
    }
}

[Collection("environment")]
public class EnvironmentTests
{
    [Fact]
    public async Task The_key_comes_from_MYLE_API_KEY_and_without_one_only_public_operations_are_sent()
    {
        var saved = Environment.GetEnvironmentVariable("MYLE_API_KEY");
        try
        {
            var api = new MockApi();
            Environment.SetEnvironmentVariable("MYLE_API_KEY", "from-env");
            await api.Client(o => o.ApiKey = null).Me.GetAsync();
            Assert.Equal("Bearer from-env", api.Received[0].Header("Authorization"));
            Environment.SetEnvironmentVariable("MYLE_API_KEY", null);
            var anonymous = api.Client(o => o.ApiKey = null);
            var e = await Assert.ThrowsAsync<MyleException>(() => anonymous.Me.GetAsync());
            Assert.Contains("No API key", e.Message, StringComparison.Ordinal);
            Assert.Single(api.Received);
            var rights = await anonymous.Rights.ListAsync().FirstPageAsync();
            Assert.NotEmpty(rights.Data);
            Assert.Null(api.Received[^1].Header("Authorization"));
        }
        finally
        {
            Environment.SetEnvironmentVariable("MYLE_API_KEY", saved);
        }
    }
}

public class ConnectionTests
{
    [Fact]
    public async Task A_timeout_throws_MyleTimeoutException_after_the_retries()
    {
        var api = new MockApi().On((_, _) => Reply.Hanging);
        var e = await Assert.ThrowsAsync<MyleTimeoutException>(() =>
            api.Client(o => { o.MaxRetries = 1; o.Timeout = TimeSpan.FromMilliseconds(50); }).Me.GetAsync());
        Assert.IsAssignableFrom<MyleConnectionException>(e);
        Assert.Equal(2, api.Received.Count);
        // A call's timeout overrides the client's.
        api.On((_, _) => Reply.Hanging);
        await Assert.ThrowsAsync<MyleTimeoutException>(() =>
            api.Client(o => o.MaxRetries = 0).Me.GetAsync(new RequestOptions { Timeout = TimeSpan.FromMilliseconds(50) }));
    }

    [Fact]
    public async Task An_infinite_timeout_means_none()
    {
        var api = new MockApi();
        var me = await api.Client(o => o.Timeout = Timeout.InfiniteTimeSpan).Me.GetAsync();
        Assert.Equal((string)Fixtures.Example("getMe")["object"]!, me.Object);
    }

    [Fact]
    public async Task A_body_cut_short_is_a_connection_error_retried_when_safe()
    {
        var calls = 0;
        var handler = new DelegatingStub(_ =>
        {
            calls++;
            var response = new HttpResponseMessage(System.Net.HttpStatusCode.OK);
            response.Content = calls == 1
                ? new StreamContent(new BrokenStream())
                : new StringContent(Fixtures.Example("getMe").ToJsonString());
            return response;
        });
        var client = new MyleClient(new MyleClientOptions
        {
            ApiKey = "k", BaseUrl = MockApi.BaseUrl, MaxRetries = 1, HttpClient = new HttpClient(handler), OnDeprecation = null,
        });
        var me = await client.Me.GetAsync();
        Assert.Equal((string)Fixtures.Example("getMe")["object"]!, me.Object);
        Assert.Equal(2, calls);
        calls = 0;
        var once = new MyleClient(new MyleClientOptions
        {
            ApiKey = "k", BaseUrl = MockApi.BaseUrl, MaxRetries = 0,
            HttpClient = new HttpClient(new DelegatingStub(_ => new HttpResponseMessage { Content = new StreamContent(new BrokenStream()) })),
        });
        await Assert.ThrowsAsync<MyleConnectionException>(() => once.Me.GetAsync());
    }

    [Fact]
    public async Task A_refused_connection_is_a_MyleConnectionException()
    {
        using var down = new MyleClient(new MyleClientOptions { ApiKey = "k", BaseUrl = "http://127.0.0.1:9", MaxRetries = 0 });
        var e = await Assert.ThrowsAsync<MyleConnectionException>(() => down.Me.GetAsync());
        Assert.IsNotType<MyleTimeoutException>(e);
    }

    [Fact]
    public async Task A_canceled_call_throws_OperationCanceledException_not_retried()
    {
        var api = new MockApi();
        using var canceled = new CancellationTokenSource();
        canceled.Cancel();
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => api.Client().Me.GetAsync(canceled.Token));
        Assert.Empty(api.Received);
        api.On((_, _) => Reply.Hanging);
        using var later = new CancellationTokenSource(TimeSpan.FromMilliseconds(50));
        await Assert.ThrowsAnyAsync<OperationCanceledException>(() => api.Client(o => o.MaxRetries = 3).Me.GetAsync(later.Token));
        Assert.Single(api.Received);
    }

    private sealed class DelegatingStub(Func<HttpRequestMessage, HttpResponseMessage> answer) : HttpMessageHandler
    {
        protected override Task<HttpResponseMessage> SendAsync(HttpRequestMessage request, CancellationToken cancellationToken) =>
            Task.FromResult(answer(request));
    }

    private sealed class BrokenStream : Stream
    {
        public override bool CanRead => true;
        public override bool CanSeek => false;
        public override bool CanWrite => false;
        public override long Length => throw new NotSupportedException();
        public override long Position { get => 0; set => throw new NotSupportedException(); }
        public override void Flush() { }
        public override int Read(byte[] buffer, int offset, int count) => throw new IOException("terminated");
        public override long Seek(long offset, SeekOrigin origin) => throw new NotSupportedException();
        public override void SetLength(long value) => throw new NotSupportedException();
        public override void Write(byte[] buffer, int offset, int count) => throw new NotSupportedException();
    }
}

public class FileTests
{
    private const string Org = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private const string Invoice = "invoice_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    private static readonly string InvoicePath = $"/organizations/{Org}/invoices/{Invoice}";

    private static byte[] Pdf => Fixtures.FileBytes(Fixtures.File("getInvoicePdf"));

    private static Reply PdfReply(string? disposition)
    {
        var headers = new Dictionary<string, string> { ["Content-Type"] = "application/pdf" };
        if (disposition is not null) headers["Content-Disposition"] = disposition;
        return new Reply(200, headers) { Raw = Pdf };
    }

    [Fact]
    public async Task DownloadPdf_with_facturx_sends_Accept_and_the_query_and_hands_back_the_bytes_untouched()
    {
        // The fixture is a real PDF with bytes that are not UTF-8: a decode/encode round trip would change them.
        var expected = Pdf;
        Assert.True(expected.AsSpan().IndexOf(new byte[] { 0xe2, 0xe3, 0xcf, 0xd3 }) >= 0);
        var api = new MockApi();
        var file = await api.Client().Organization(Org).Invoices
            .DownloadPdfAsync(Invoice, new GetInvoicePdfParams { Format = InvoiceFormat.Facturx });
        var received = Assert.Single(api.Received);
        Assert.Equal("GET", received.Method);
        Assert.Equal(InvoicePath, received.Path);
        Assert.Equal("application/pdf", received.Header("Accept"));
        Assert.Equal(new[] { "facturx" }, received.QueryAll("format"));
        Assert.Equal(expected, file.Content);
        Assert.Equal("application/pdf", file.ContentType);
        Assert.Equal("invoice-0001.pdf", file.FileName);
        Assert.Equal(200, file.LastResponse.Status);
        Assert.Equal(Fixtures.RequestId, file.LastResponse.RequestId);
        using var stream = file.OpenRead();
        Assert.Equal(file.Content.Length, stream.Length);
    }

    [Fact]
    public async Task The_JSON_get_still_asks_for_JSON_without_format()
    {
        var api = new MockApi();
        var invoice = await api.Client().Organization(Org).Invoices.GetAsync(Invoice);
        var received = Assert.Single(api.Received);
        Assert.Equal("application/json", received.Header("Accept"));
        Assert.Empty(received.QueryAll("format"));
        Assert.Equal(Invoice, invoice.Id);
    }

    [Fact]
    public async Task A_429_then_the_file_is_retried()
    {
        var api = new MockApi().On((r, attempt) => attempt == 1
            ? new Reply(429, new() { ["Retry-After"] = "0" }, Fixtures.Envelope("core.rate-limited", new { policy = "read" }))
            : PdfReply("attachment; filename=\"F.pdf\""));
        var file = await api.Client(o => o.MaxRetries = 1).Organization(Org).Invoices.DownloadPdfAsync(Invoice);
        Assert.Equal(2, api.Received.Count);
        Assert.All(api.Received, r => Assert.Equal("application/pdf", r.Header("Accept")));
        Assert.Equal(Pdf, file.Content);
        Assert.Equal("F.pdf", file.FileName);
    }

    [Fact]
    public async Task An_error_of_a_download_is_thrown_as_its_class()
    {
        var api = new MockApi().On((_, _) => new Reply(409, Body: Fixtures.Envelope("billing.invoice.facturx-unavailable")));
        await Assert.ThrowsAsync<BillingInvoiceFacturxUnavailableException>(() =>
            api.Client().Organization(Org).Invoices.DownloadPdfAsync(Invoice, new GetInvoicePdfParams { Format = InvoiceFormat.Facturx }));
    }

    [Theory]
    [InlineData("inline; filename=\"F.pdf\"; filename*=UTF-8''Facture%20%C3%A9t%C3%A9.pdf", "Facture été.pdf")]
    [InlineData("attachment; filename=\"../../etc/passwd\"", "passwd")]
    [InlineData("attachment; filename=plain.pdf", "plain.pdf")]
    [InlineData("attachment; filename=\"..\"", null)]
    [InlineData("inline", null)]
    [InlineData(null, null)]
    public async Task The_file_name_comes_from_Content_Disposition(string? disposition, string? expected)
    {
        var api = new MockApi().On((_, _) => PdfReply(disposition));
        var file = await api.Client().Organization(Org).Invoices.DownloadPdfAsync(Invoice);
        Assert.Equal(expected, file.FileName);
        Assert.Equal(Pdf, file.Content);
    }

    [Theory]
    [InlineData("attachment; filename=\"a\\\"b.pdf\"", "a\"b.pdf")]
    [InlineData("attachment; filename*=UTF-8''bad%ZZ.pdf; filename=\"ok.pdf\"", "ok.pdf")]
    [InlineData("attachment; filename=\"C:\\\\Users\\\\x.pdf\"", "x.pdf")]
    [InlineData("attachment; filename=\" . \"", null)]
    public void Content_Disposition_edge_cases(string header, string? expected)
    {
        Assert.Equal(expected, ContentDisposition.FileName(header));
    }

    [Fact]
    public async Task SaveAsync_writes_the_exact_bytes()
    {
        var api = new MockApi();
        var file = await api.Client().Organization(Org).Invoices.DownloadPdfAsync(Invoice);
        var path = Path.Combine(AppContext.BaseDirectory, $"download-{Guid.NewGuid():N}.pdf");
        try
        {
            await file.SaveAsync(path);
            Assert.Equal(Pdf, await File.ReadAllBytesAsync(path));
        }
        finally
        {
            File.Delete(path);
        }
    }
}

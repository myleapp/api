package fr.myleapp.myle;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertInstanceOf;
import static org.junit.jupiter.api.Assertions.assertNotEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.ObjectNode;
import java.io.IOException;
import java.net.ServerSocket;
import java.nio.file.Path;
import java.time.Duration;
import java.time.LocalDate;
import java.time.ZoneOffset;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.Collections;
import java.util.HashMap;
import java.util.List;
import java.util.Map;
import java.util.logging.Handler;
import java.util.logging.LogRecord;
import java.util.logging.Logger;
import java.util.stream.Collectors;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.Nested;
import org.junit.jupiter.api.Test;

/**
 * The client's behavior: pagination, retries, idempotency keys, Retry-After, If-Match, merge patches, deprecation
 * notices, headers, the API key, timeouts, tolerance. Against the local mock, no network.
 */
class BehaviorTest {
    static final MockApi MOCK = new MockApi();
    static final String ORG = "organization_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    static final String ARTICLE = "article_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
    static final String ARTICLE_PATH = "/organizations/" + ORG + "/articles/" + ARTICLE;
    static final String LIST_PATH = "/organizations/" + ORG + "/articles";

    @AfterAll
    static void stop() {
        MOCK.close();
    }

    static MyleClientBuilder builder() {
        return MyleClient.builder().apiKey("test-key").baseUrl(MOCK.baseUrl()).onDeprecation(null);
    }

    static MyleClient client() {
        return builder().build();
    }

    static Articles articles(MyleClient client) {
        return client.organization(ORG).articles();
    }

    static ObjectNode example(String operationId) {
        return (ObjectNode) MockApi.operation(operationId).get("success").get("body").deepCopy();
    }

    static ObjectNode article(int n) {
        ObjectNode p = example("getArticle");
        p.put("id", "article_" + n);
        p.put("name", "P" + n);
        return p;
    }

    static Article create(MyleClient client, RequestOptions options) {
        return articles(client).create(
                ArticleCreateParams.builder().number("A1").name("Foin").vatRate("5.5").build(), options);
    }

    @Nested
    class Pagination {
        final Map<String, Object> pages = Map.of(
                "", Map.of("data", List.of(article(1), article(2)), "nextCursor", "c2"),
                "c2", Map.of("data", List.of(article(3)), "nextCursor", "c3"),
                "c3", Map.of("data", List.of(article(4))));

        void paged() {
            MOCK.on((r, a) -> r.path().equals(LIST_PATH)
                    ? MockApi.Reply.json(200, pages.get(r.param("cursor") == null ? "" : r.param("cursor")))
                    : null);
        }

        @Test
        void iterationFollowsNextCursorWithTheFilters() {
            paged();
            List<String> names = new ArrayList<>();
            for (Article p : articles(client()).list(ArticleListParams.builder()
                    .status(ArticleStatus.ACTIVE).tag("bio", "local").build())) {
                names.add(p.name());
            }
            assertEquals(List.of("P1", "P2", "P3", "P4"), names);
            assertEquals(java.util.Arrays.asList(null, "c2", "c3"),
                    MOCK.received.stream().map(r -> r.param("cursor")).collect(Collectors.toList()));
            for (MockApi.Received r : MOCK.received) {
                assertEquals(List.of("ACTIVE"), r.query().get("status"));
                assertEquals(List.of("bio", "local"), r.query().get("tag"));
            }
        }

        @Test
        void streamIsLazy() {
            paged();
            assertEquals(List.of("P1", "P2", "P3", "P4"),
                    articles(client()).list().stream().map(Article::name).collect(Collectors.toList()));
            MOCK.on(null);
            paged();
            assertEquals(2, articles(client()).list().stream().limit(2).count());
            assertEquals(1, MOCK.received.size());
        }

        @Test
        void firstPageNextPageToList() {
            paged();
            Paginator<Article> listing = articles(client()).list(ArticleListParams.builder().limit(2).build());
            Page<Article> first = listing.firstPage();
            assertEquals(2, first.data().size());
            assertTrue(first.hasMore());
            assertEquals("c2", first.nextCursor());
            assertEquals("2", MOCK.request(0).param("limit"));
            Page<Article> second = first.nextPage().orElseThrow();
            assertEquals(1, second.data().size());
            Page<Article> third = second.nextPage().orElseThrow();
            assertFalse(third.hasMore());
            assertTrue(third.nextPage().isEmpty());
            assertEquals(3, listing.toList(3).size());
            assertEquals(4, listing.toList().size());
        }

        @Test
        void aGivenCursorStartsTheListingThere() {
            paged();
            List<String> names = articles(client()).list(ArticleListParams.builder().cursor("c2").build())
                    .stream().map(Article::name).collect(Collectors.toList());
            assertEquals(List.of("P3", "P4"), names);
            assertEquals(List.of("c2", "c3"), MOCK.received.stream().map(r -> r.param("cursor")).collect(Collectors.toList()));
        }

        @Test
        void toListStopsAtMaxWithoutFetchingMore() {
            paged();
            assertEquals(2, articles(client()).list().toList(2).size());
            assertEquals(1, MOCK.received.size());
            assertEquals(List.of(), articles(client()).list().toList(0));
            assertEquals(1, MOCK.received.size());
        }

        @Test
        void aListWithoutCursorIsOnePage() {
            MOCK.on((r, a) -> MockApi.Reply.json(200, Map.of("data", List.of("a", "b"), "nextCursor", "ignored")));
            List<String> tags = new ArrayList<>();
            articles(client()).listTags().forEach(tags::add);
            assertEquals(List.of("a", "b"), tags);
            assertEquals(1, MOCK.received.size());
        }
    }

    @Nested
    class IdempotencyAndRetries {
        @Test
        void oneKeyPerCallTheSameOnRetries() {
            MOCK.on((r, a) -> a == 1 ? MockApi.Reply.json(503, MockApi.envelope("core.unavailable", null)) : null);
            Article created = create(builder().maxRetries(2).build(), RequestOptions.none());
            assertEquals("article", created.object());
            List<String> keys = MOCK.received.stream().map(r -> r.header("Idempotency-Key")).collect(Collectors.toList());
            assertEquals(2, keys.size());
            assertTrue(keys.get(0).matches("[0-9a-f-]{36}"), keys.get(0));
            assertEquals(keys.get(0), keys.get(1));
            assertEquals(MockApi.MAPPER.valueToTree(Map.of("number", "A1", "name", "Foin", "vatRate", "5.5")),
                    MOCK.request(0).json());
            MOCK.on(null);
            create(client(), RequestOptions.none());
            assertNotEquals(keys.get(0), MOCK.request(0).header("Idempotency-Key"));
        }

        @Test
        void aDroppedConnectionIsRetriedWithTheKeyTheCallerChose() {
            MOCK.on((r, a) -> a == 1 ? MockApi.Reply.dropped() : null);
            create(builder().maxRetries(1).build(), RequestOptions.builder().idempotencyKey("order-2026-0042").build());
            assertEquals(List.of("order-2026-0042", "order-2026-0042"),
                    MOCK.received.stream().map(r -> r.header("Idempotency-Key")).collect(Collectors.toList()));
        }

        @Test
        void aReplayIsTold() {
            MOCK.on((r, a) -> MockApi.Reply.json(201, Map.of("Myle-Idempotent-Replayed", "true", "ETag", "\"7\""), article(9)));
            Article created = create(client(), RequestOptions.none());
            assertTrue(created.lastResponse().idempotentReplayed());
            assertEquals("\"7\"", created.etag());
            assertEquals(201, created.lastResponse().status());
        }

        @Test
        void aWriteWithoutKeyIsNotRetriedOn5xx() {
            MOCK.on((r, a) -> MockApi.Reply.json(500, MockApi.envelope("core.internal-error", null)));
            assertThrows(InternalServerException.class, () -> articles(builder().maxRetries(2).build())
                    .update(ARTICLE, ArticleUpdateParams.builder().name("x").build()));
            assertEquals(1, MOCK.received.size());
        }

        @Test
        void aGetIsRetriedOn5xx() {
            MOCK.on((r, a) -> MockApi.Reply.json(502, MockApi.envelope("core.bad-gateway", Map.of("service", "einvoicing"))));
            CoreBadGatewayException e = assertThrows(CoreBadGatewayException.class,
                    () -> articles(builder().maxRetries(1).build()).get(ARTICLE));
            assertInstanceOf(BadGatewayException.class, e);
            assertEquals("einvoicing", e.context().service());
            assertEquals(2, MOCK.received.size());
        }

        @Test
        void idempotencyKeyReusedIsNotRetried() {
            MOCK.on((r, a) -> MockApi.Reply.json(422, MockApi.envelope("core.idempotency-key-reused", null)));
            assertThrows(CoreIdempotencyKeyReusedException.class, () -> create(client(), RequestOptions.none()));
            assertEquals(1, MOCK.received.size());
        }

        @Test
        void idempotencyKeyInUseIsRetriedAfterRetryAfter() {
            MOCK.on((r, a) -> a == 1
                    ? MockApi.Reply.json(409, Map.of("Retry-After", "0"), MockApi.envelope("core.idempotency-key-in-use", null))
                    : null);
            create(client(), RequestOptions.none());
            assertEquals(2, MOCK.received.size());
            assertEquals(MOCK.request(0).header("Idempotency-Key"), MOCK.request(1).header("Idempotency-Key"));
        }

        @Test
        void perCallMaxRetries() {
            MOCK.on((r, a) -> MockApi.Reply.json(503, MockApi.envelope("core.unavailable", null)));
            CoreUnavailableException e = assertThrows(CoreUnavailableException.class, () -> articles(builder().maxRetries(0).build())
                    .get(ARTICLE, RequestOptions.builder().maxRetries(1).build()));
            assertSame(ServiceUnavailableException.class, CoreUnavailableException.class.getSuperclass());
            assertEquals(503, e.status());
            assertEquals(2, MOCK.received.size());
        }
    }

    @Nested
    class RateLimits {
        @Test
        void waitsRetryAfterSecondsThenRetriesEvenAWrite() {
            MOCK.on((r, a) -> a == 1
                    ? MockApi.Reply.json(429, Map.of("Retry-After", "1"), MockApi.envelope("core.rate-limited", Map.of("policy", "write")))
                    : null);
            long started = System.nanoTime();
            Article updated = articles(client()).update(ARTICLE, ArticleUpdateParams.builder().name("x").build());
            assertTrue(System.nanoTime() - started >= 950_000_000L, "waited a second");
            assertEquals("article", updated.object());
            assertEquals(2, MOCK.received.size());
        }

        @Test
        void retryAfterAsAnHttpDate() {
            String when = DateTimeFormatter.RFC_1123_DATE_TIME.format(ZonedDateTime.now(ZoneOffset.UTC).plusSeconds(2));
            MOCK.on((r, a) -> a == 1
                    ? MockApi.Reply.json(429, Map.of("Retry-After", when), MockApi.envelope("core.rate-limited", Map.of("policy", "read")))
                    : null);
            long started = System.nanoTime();
            articles(client()).get(ARTICLE);
            long waited = System.nanoTime() - started;
            assertTrue(waited >= 900_000_000L && waited < 3_500_000_000L, "waited until the date: " + waited);
            assertEquals(2, MOCK.received.size());
        }

        @Test
        void whenRetriesRunOutTheErrorCarriesRetryAfter() {
            MOCK.on((r, a) -> MockApi.Reply.json(429, Map.of("Retry-After", "0"),
                    MockApi.envelope("core.rate-limited", Map.of("policy", "read"))));
            CoreRateLimitedException e = assertThrows(CoreRateLimitedException.class,
                    () -> articles(builder().maxRetries(2).build()).get(ARTICLE));
            assertInstanceOf(RateLimitException.class, e);
            assertEquals("read", e.context().policy());
            assertEquals(Duration.ZERO, e.retryAfter().orElseThrow());
            assertEquals(3, MOCK.received.size());
        }

        @Test
        void aLongRetryAfterIsNotWaitedFor() {
            MOCK.on((r, a) -> MockApi.Reply.json(429, Map.of("Retry-After", "3600"),
                    MockApi.envelope("core.rate-limited", Map.of("policy", "read"))));
            long started = System.nanoTime();
            CoreRateLimitedException e = assertThrows(CoreRateLimitedException.class, () -> articles(client()).get(ARTICLE));
            assertTrue(System.nanoTime() - started < 5_000_000_000L);
            assertEquals(Duration.ofHours(1), e.retryAfter().orElseThrow());
            assertEquals(1, MOCK.received.size());
        }
    }

    @Nested
    class ConditionalRequests {
        static final String CURRENT = "\"2\"";

        void conditional() {
            MOCK.on((r, a) -> {
                if (!r.path().equals(ARTICLE_PATH)) {
                    return null;
                }
                if (r.method().equals("GET")) {
                    return MockApi.Reply.json(200, Map.of("ETag", CURRENT), article(1));
                }
                String ifMatch = r.header("If-Match");
                if (ifMatch != null && !ifMatch.equals(CURRENT)) {
                    return MockApi.Reply.json(412, MockApi.envelope("core.precondition-failed", null));
                }
                return r.method().equals("DELETE")
                        ? MockApi.Reply.empty(204, Map.of())
                        : MockApi.Reply.json(200, Map.of("ETag", "\"3\""), article(1));
            });
        }

        @Test
        void everySingleResourceCarriesItsEtag() {
            conditional();
            Article p = articles(client()).get(ARTICLE);
            assertEquals(CURRENT, p.etag());
            assertEquals(MockApi.REQUEST_ID, p.lastResponse().requestId());
            assertFalse(p.toJson().has("etag"));
            assertNull(p.barcodes().get(0).etag(), "a nested object has no etag");
        }

        @Test
        void ifMatchTakesTheResourceOrItsEtagAnd412Throws() {
            conditional();
            Articles articles = articles(client());
            Article p = articles.get(ARTICLE);
            Article updated = articles.update(ARTICLE, ArticleUpdateParams.builder().name("x").build(),
                    RequestOptions.builder().ifMatch(p).build());
            assertEquals(CURRENT, MOCK.request(1).header("If-Match"));
            assertEquals("application/merge-patch+json", MOCK.request(1).header("Content-Type"));
            assertEquals("\"3\"", updated.etag());
            CorePreconditionFailedException e = assertThrows(CorePreconditionFailedException.class,
                    () -> articles.update(ARTICLE, ArticleUpdateParams.builder().name("y").build(),
                            RequestOptions.builder().ifMatch("\"1\"").build()));
            assertEquals(412, e.status());
            assertInstanceOf(PreconditionFailedException.class, e);
            assertThrows(CorePreconditionFailedException.class,
                    () -> articles.delete(ARTICLE, RequestOptions.builder().ifMatch("\"1\"").build()));
            articles.delete(ARTICLE, RequestOptions.builder().ifMatch(CURRENT).build());
        }

        @Test
        void ifMatchAndIdempotencyKeyAreSentOnlyWhereTheOperationTakesThem() {
            conditional();
            articles(client()).get(ARTICLE, RequestOptions.builder().ifMatch("\"1\"").idempotencyKey("k").build());
            assertNull(MOCK.request(0).header("If-Match"));
            assertNull(MOCK.request(0).header("Idempotency-Key"));
        }

        @Test
        void nullClearsAMemberAndNotSetLeavesItOut() {
            conditional();
            articles(client()).update(ARTICLE, ArticleUpdateParams.builder().accountingNumber(null).name("x").build());
            JsonNode body = MOCK.request(0).json();
            assertEquals(2, body.size());
            assertTrue(body.get("accountingNumber").isNull());
            assertEquals("x", body.get("name").asText());
            assertFalse(body.has("tags"));
        }

        @Test
        void nestedRequestObjectsAreSentCamelCase() {
            MOCK.on(null);
            articles(client()).create(ArticleCreateParams.builder().number("A1").name("Foin").vatRate("5.5")
                    .unitPrice(new Money("12.50", "EUR"))
                    .initialStock(InitialStock.builder().quantity("3").lot(InitialStockLot.builder().number("L1")
                            .bestBeforeDate(LocalDate.of(2027, 1, 31)).build()).build())
                    .build());
            JsonNode body = MOCK.request(0).json();
            assertEquals(MockApi.MAPPER.valueToTree(Map.of("quantity", "3",
                    "lot", Map.of("number", "L1", "bestBeforeDate", "2027-01-31"))), body.get("initialStock"));
            assertEquals(MockApi.MAPPER.valueToTree(Map.of("amount", "12.50", "currency", "EUR")), body.get("unitPrice"));
        }

        @Test
        void aRequiredMemberLeftOutFailsInTheBuilder() {
            IllegalStateException e = assertThrows(IllegalStateException.class,
                    () -> ArticleCreateParams.builder().number("A1").build());
            assertTrue(e.getMessage().contains("name"), e.getMessage());
            assertThrows(NullPointerException.class, () -> ArticleCreateParams.builder().number(null));
        }
    }

    @Nested
    class HeadersAndVersions {
        @Test
        void headers() {
            MOCK.on(null);
            builder().apiVersion("2027-03-01").acceptLanguage("fr").build().me().get();
            MockApi.Received r = MOCK.request(0);
            assertEquals("2027-03-01", r.header("Myle-API-Version"));
            assertEquals("fr", r.header("Accept-Language"));
            assertEquals("Bearer test-key", r.header("Authorization"));
            assertEquals("sdk-java/" + MyleClient.VERSION, r.header("Myle-Client"));
            assertEquals("application/json", r.header("Accept"));
            client().me().get(RequestOptions.builder().acceptLanguage("en").header("traceparent", "00-abc-def-01").build());
            assertEquals("en", MOCK.request(1).header("Accept-Language"));
            assertEquals("00-abc-def-01", MOCK.request(1).header("traceparent"));
            client().me().get();
            assertEquals(MyleClient.API_VERSION, MOCK.request(2).header("Myle-API-Version"));
            assertEquals(MockApi.FIXTURES.get("apiVersion").asText(), MyleClient.API_VERSION);
            assertNull(MOCK.request(2).header("Accept-Language"));
            builder().myleClient("my-app/1.2").build().me().get();
            assertEquals("my-app/1.2", MOCK.request(3).header("Myle-Client"));
        }

        @Test
        void aMalformedApiVersionIsRefused() {
            assertThrows(MyleException.class, () -> builder().apiVersion("latest").build());
        }

        @Test
        void deprecationIsNoticedOncePerOperationAndClient() {
            List<DeprecationNotice> notices = Collections.synchronizedList(new ArrayList<>());
            Map<String, String> headers = Map.of(
                    "Deprecation", "@1772323200",
                    "Sunset", "Tue, 01 Sep 2027 00:00:00 GMT",
                    "Link", "<https://developers.myleapp.fr/changelog/2027-03-01>; rel=\"deprecation\"");
            MOCK.on((r, a) -> MockApi.Reply.json(200, headers, r.path().equals("/me") ? example("getMe") : article(1)));
            MyleClient myle = builder().onDeprecation(notices::add).build();
            myle.me().get();
            myle.me().get();
            articles(myle).get(ARTICLE);
            assertEquals(2, notices.size());
            assertEquals(new DeprecationNotice("getMe", "GET", "/me", MockApi.FIXTURES.get("apiVersion").asText(),
                    "@1772323200", "Tue, 01 Sep 2027 00:00:00 GMT", "https://developers.myleapp.fr/changelog/2027-03-01"),
                    notices.get(0));
            builder().onDeprecation(notices::add).build().me().get();
            assertEquals(3, notices.size(), "once per client");
        }

        @Test
        void theDefaultNoticeIsAWarning() {
            Logger logger = Logger.getLogger("fr.myleapp.myle");
            List<LogRecord> records = Collections.synchronizedList(new ArrayList<>());
            Handler handler = new Handler() {
                @Override
                public void publish(LogRecord record) {
                    records.add(record);
                }

                @Override
                public void flush() {}

                @Override
                public void close() {}
            };
            logger.addHandler(handler);
            try {
                MOCK.on((r, a) -> MockApi.Reply.json(200, Map.of("Deprecation", "@1772323200"), example("getMe")));
                MyleClient myle = MyleClient.builder().apiKey("k").baseUrl(MOCK.baseUrl()).build();
                myle.me().get();
                myle.me().get();
                assertEquals(1, records.size());
                assertEquals(java.util.logging.Level.WARNING, records.get(0).getLevel());
                assertTrue(records.get(0).getMessage().contains("getMe"), records.get(0).getMessage());
            } finally {
                logger.removeHandler(handler);
            }
        }

        @Test
        void theKeyComesFromTheEnvironmentAndPublicOperationsNeedNone() {
            MOCK.on(null);
            Map<String, String> env = new HashMap<>(Map.of("MYLE_API_KEY", "from-env", "MYLE_BASE_URL", MOCK.baseUrl()));
            MyleClient.builder().environment(env::get).onDeprecation(null).build().me().get();
            assertEquals("Bearer from-env", MOCK.request(0).header("Authorization"));
            env.remove("MYLE_API_KEY");
            MyleClient anonymous = MyleClient.builder().environment(env::get).build();
            MyleException e = assertThrows(MyleException.class, () -> anonymous.me().get());
            assertTrue(e.getMessage().contains("No API key"), e.getMessage());
            assertEquals(1, MOCK.received.size(), "nothing sent without a key");
            assertFalse(anonymous.rights().list().firstPage().data().isEmpty());
            assertNull(MOCK.request(1).header("Authorization"));
        }

        @Test
        void unknownCodesFallBackOnTheirStatusClass() {
            MOCK.on((r, a) -> MockApi.Reply.json(401, MockApi.envelope("auth.credential.something-new", null)));
            AuthenticationException e = assertThrows(AuthenticationException.class, () -> client().me().get());
            assertSame(AuthenticationException.class, e.getClass());
            assertEquals(0, e.rawContext().size());
            assertEquals("401 auth.credential.something-new: auth.credential.something-new!", e.getMessage());
            MOCK.on((r, a) -> MockApi.Reply.json(418, MockApi.envelope("core.teapot", null)));
            assertSame(MyleApiException.class, assertThrows(MyleApiException.class, () -> client().me().get()).getClass());
            MOCK.on((r, a) -> MockApi.Reply.json(404, MockApi.envelope("core.not-found", Map.of("kind", "article", "name", ARTICLE))));
            CoreNotFoundException found = assertThrows(CoreNotFoundException.class, () -> articles(client()).get(ARTICLE));
            assertEquals("article", found.context().kind());
            assertInstanceOf(NotFoundException.class, found);
        }

        @Test
        void aNonJsonErrorKeepsItsBody() {
            MOCK.on((r, a) -> new MockApi.Reply(500, Map.of("Content-Type", "text/plain"), "oops".getBytes(), 0, false));
            InternalServerException e = assertThrows(InternalServerException.class,
                    () -> builder().maxRetries(0).build().me().get());
            assertEquals("oops", e.apiMessage());
            assertEquals("", e.code());
            assertNull(e.body());
        }
    }

    @Nested
    class Tolerance {
        @Test
        void unknownMembersAndEnumValuesAreKept() {
            ObjectNode body = article(1);
            body.put("status", "ARCHIVED");
            body.put("someNewMember", 42);
            MOCK.on((r, a) -> MockApi.Reply.json(200, body));
            Article p = articles(client()).get(ARTICLE);
            assertEquals("ARCHIVED", p.status().value());
            assertFalse(p.status().isKnown());
            assertNotEquals(ArticleStatus.ACTIVE, p.status());
            assertEquals(42, p.toJson().get("someNewMember").asInt());
            assertSame(ArticleStatus.ACTIVE, ArticleStatus.of("ACTIVE"));
        }

        @Test
        void recordsCompareByMembersNotByResponse() {
            MOCK.on((r, a) -> MockApi.Reply.json(200, Map.of("ETag", "\"" + a + "\""), article(1)));
            Article a = articles(client()).get(ARTICLE);
            Article b = articles(client()).get(ARTICLE);
            assertNotEquals(a.etag(), b.etag());
            assertEquals(a, b);
            assertEquals(a.hashCode(), b.hashCode());
            Money m = new Money("1", "EUR");
            assertEquals(new Money("1", "EUR"), m);
            assertNull(m.toJson());
            assertNull(m.etag());
        }
    }

    @Nested
    class Connections {
        @Test
        void aTimeoutThrowsAfterTheRetries() {
            MOCK.on((r, a) -> MockApi.Reply.json(200, example("getMe")).delayed(2000));
            assertThrows(MyleTimeoutException.class,
                    () -> builder().maxRetries(1).timeout(Duration.ofMillis(300)).build().me().get());
            assertEquals(2, MOCK.received.size());
        }

        @Test
        void aPerCallTimeoutAndNone() {
            MOCK.on((r, a) -> MockApi.Reply.json(200, example("getMe")).delayed(400));
            assertThrows(MyleTimeoutException.class, () -> builder().maxRetries(0).build().me()
                    .get(RequestOptions.builder().timeout(Duration.ofMillis(100)).build()));
            User me = builder().maxRetries(0).timeout(Duration.ZERO).build().me().get();
            assertNotNull(me.id());
        }

        @Test
        void aDroppedConnectionIsAConnectionError() {
            MOCK.on((r, a) -> MockApi.Reply.dropped());
            MyleConnectionException e = assertThrows(MyleConnectionException.class,
                    () -> builder().maxRetries(0).build().me().get());
            assertFalse(e instanceof MyleTimeoutException);
        }

        @Test
        void aRefusedConnection() throws Exception {
            int port;
            try (ServerSocket socket = new ServerSocket(0)) {
                port = socket.getLocalPort();
            }
            MyleClient myle = MyleClient.builder().apiKey("k").baseUrl("http://127.0.0.1:" + port).maxRetries(0).build();
            MyleConnectionException e = assertThrows(MyleConnectionException.class, () -> myle.me().get());
            assertFalse(e instanceof MyleTimeoutException);
        }
    }

    @Nested
    class Files {
        static final String INVOICE = "invoice_0193a7c2-5b1e-7c3d-9f40-1a2b3c4d5e6f";
        static final String INVOICE_PATH = "/organizations/" + ORG + "/invoices/" + INVOICE;

        Invoices invoices(MyleClient client) {
            return client.organization(ORG).invoices();
        }

        @Test
        void downloadPdfSendsAcceptAndTheFormatAndKeepsTheBytesUntouched() {
            byte[] expected = MockApi.fileBytes(MockApi.file("getInvoicePdf"));
            // The fixture is a real PDF with bytes that are not UTF-8 (its binary comment line).
            assertTrue(contains(expected, new byte[] {(byte) 0xe2, (byte) 0xe3, (byte) 0xcf, (byte) 0xd3}));
            MOCK.on(null);
            FileDownload pdf = invoices(client()).downloadPdf(INVOICE,
                    GetInvoicePdfParams.builder().format(InvoiceFormat.FACTURX).build());
            MockApi.Received r = MOCK.request(0);
            assertEquals("GET", r.method());
            assertEquals(INVOICE_PATH, r.path());
            assertEquals("application/pdf", r.header("Accept"));
            assertEquals(Map.of("format", List.of("facturx")), r.query());
            assertArrayEquals(expected, pdf.data());
            assertEquals(expected.length, pdf.size());
            assertEquals("application/pdf", pdf.contentType());
            assertEquals("invoice-0001.pdf", pdf.filename());
            assertEquals(200, pdf.lastResponse().status());
            byte[] copy = pdf.data();
            copy[0] = 0;
            assertArrayEquals(expected, pdf.data(), "data() is a copy");
        }

        @Test
        void theJsonGetKeepsAcceptJsonAndSendsNoFormat() {
            MOCK.on(null);
            Invoice invoice = invoices(client()).get(INVOICE);
            assertNotNull(invoice.id());
            MockApi.Received r = MOCK.request(0);
            assertEquals("application/json", r.header("Accept"));
            assertTrue(r.query().isEmpty());
        }

        @Test
        void theFileNameOfContentDisposition() {
            assertEquals("Facture été.pdf", FileDownload.filenameOf(
                    "inline; filename=\"F.pdf\"; filename*=UTF-8''Facture%20%C3%A9t%C3%A9.pdf"));
            assertEquals("passwd", FileDownload.filenameOf("attachment; filename=\"../../etc/passwd\""));
            assertEquals("plain.pdf", FileDownload.filenameOf("attachment; filename=plain.pdf"));
            assertEquals("a\"b.pdf", FileDownload.filenameOf("attachment; filename=\"a\\\"b.pdf\""));
            assertEquals("x.pdf", FileDownload.filenameOf("attachment; filename=\"C:\\\\tmp\\\\x.pdf\""));
            assertNull(FileDownload.filenameOf("attachment; filename=\"..\""));
            assertNull(FileDownload.filenameOf("inline"));
            assertNull(FileDownload.filenameOf(null));
            MOCK.on((r, a) -> new MockApi.Reply(200, Map.of("Content-Type", "application/pdf"), new byte[] {1, 2}, 0, false));
            assertNull(invoices(client()).downloadPdf(INVOICE).filename(), "no Content-Disposition");
        }

        @Test
        void a429ThenTheFileIsRetried() {
            MOCK.on((r, a) -> a == 1 ? MockApi.Reply.json(429, Map.of("Retry-After", "0"),
                    MockApi.envelope("core.rate-limited", Map.of("policy", "read"))) : null);
            FileDownload pdf = invoices(client()).downloadPdf(INVOICE);
            assertEquals(2, MOCK.received.size());
            assertArrayEquals(MockApi.fileBytes(MockApi.file("getInvoicePdf")), pdf.data());
        }

        @Test
        void anErrorIsThrownAsItsClass() {
            MOCK.on((r, a) -> MockApi.Reply.json(409, MockApi.envelope("billing.invoice.facturx-unavailable", null)));
            BillingInvoiceFacturxUnavailableException e = assertThrows(BillingInvoiceFacturxUnavailableException.class,
                    () -> invoices(client()).downloadPdf(INVOICE,
                            GetInvoicePdfParams.builder().format(InvoiceFormat.FACTURX).build()));
            assertEquals(409, e.status());
        }

        @Test
        void saveWritesTheExactBytes() throws IOException {
            MOCK.on(null);
            FileDownload pdf = invoices(client()).downloadPdf(INVOICE);
            Path dir = java.nio.file.Files.createDirectories(Path.of("target", "file-download-test"));
            Path target = dir.resolve("invoice.pdf");
            assertEquals(target, pdf.save(target));
            assertArrayEquals(pdf.data(), java.nio.file.Files.readAllBytes(target));
            java.nio.file.Files.delete(target);
        }

        boolean contains(byte[] haystack, byte[] needle) {
            outer:
            for (int i = 0; i + needle.length <= haystack.length; i++) {
                for (int k = 0; k < needle.length; k++) {
                    if (haystack[i + k] != needle[k]) {
                        continue outer;
                    }
                }
                return true;
            }
            return false;
        }
    }
}

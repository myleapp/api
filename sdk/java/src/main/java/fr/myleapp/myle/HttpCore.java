// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/HttpCore.java: edit the template.
package fr.myleapp.myle;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.ObjectNode;
import java.net.URI;
import java.net.http.HttpClient;
import java.net.http.HttpHeaders;
import java.net.http.HttpRequest;
import java.net.http.HttpResponse;
import java.net.http.HttpTimeoutException;
import java.nio.charset.StandardCharsets;
import java.time.Duration;
import java.time.ZonedDateTime;
import java.time.format.DateTimeFormatter;
import java.time.format.DateTimeParseException;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.UUID;
import java.util.concurrent.CompletableFuture;
import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.ExecutionException;
import java.util.concurrent.ThreadLocalRandom;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.function.Consumer;
import java.util.function.Function;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * The HTTP layer every resource calls: authentication, {@code Myle-API-Version}, {@code Myle-Client},
 * {@code Idempotency-Key}, {@code If-Match}, retries with backoff (honoring {@code Retry-After}), timeouts, error
 * answers thrown as typed exceptions, and the one-time {@code Deprecation} / {@code Sunset} notice. On
 * {@code java.net.http}; thread-safe, one per client.
 */
final class HttpCore {
    static final String DEFAULT_BASE_URL = "https://api.myleapp.fr";
    static final Duration DEFAULT_TIMEOUT = Duration.ofSeconds(60);
    static final int DEFAULT_MAX_RETRIES = 2;
    /** A {@code Retry-After} longer than this is not waited for: the error is thrown, with its {@code retryAfter}. */
    static final Duration MAX_RETRY_AFTER = Duration.ofSeconds(60);

    private static final Pattern LINK_DEPRECATION =
            Pattern.compile("<([^>]+)>\\s*;\\s*rel=\"?deprecation\"?", Pattern.CASE_INSENSITIVE);
    private static final System.Logger LOGGER = System.getLogger("fr.myleapp.myle");

    /** What the answer of a call holds: its JSON (or its bytes, for a file) and its response. */
    record Answer(JsonNode body, byte[] bytes, ResponseInfo info) {}

    /** What a resource method asks the client to send. */
    static final class Call {
        final String operationId;
        final String method;
        final String pathTemplate;
        final String path;
        Map<String, List<String>> query = Map.of();
        ObjectNode body;
        /** A body sent as it is (a {@code multipart/form-data} upload); {@code body} is then null. */
        byte[] rawBody;
        String contentType;
        String accept;
        boolean idempotent;
        boolean ifMatch;
        boolean retrySafe;
        boolean authenticated = true;

        /** A call of {@code method pathTemplate}, its {@code {…}} replaced by {@code ids} in order (encoded). */
        Call(String operationId, String method, String pathTemplate, String... ids) {
            this.operationId = operationId;
            this.method = method;
            this.pathTemplate = pathTemplate;
            this.path = expand(pathTemplate, ids);
        }

        private Call(Call c) {
            this.operationId = c.operationId;
            this.method = c.method;
            this.pathTemplate = c.pathTemplate;
            this.path = c.path;
            this.query = c.query;
            this.body = c.body;
            this.rawBody = c.rawBody;
            this.contentType = c.contentType;
            this.accept = c.accept;
            this.idempotent = c.idempotent;
            this.ifMatch = c.ifMatch;
            this.retrySafe = c.retrySafe;
            this.authenticated = c.authenticated;
        }

        Call query(Map<String, List<String>> query) {
            this.query = query;
            return this;
        }

        Call body(ObjectNode body, String contentType) {
            this.body = body;
            this.contentType = contentType;
            return this;
        }

        /** The body is a {@code multipart/form-data} upload: these bytes, with the Content-Type that names the boundary. */
        Call multipart(Multipart.Body body) {
            this.rawBody = body.bytes();
            this.contentType = body.contentType();
            return this;
        }

        /** The answer is a file of this type, not JSON. */
        Call accept(String accept) {
            this.accept = accept;
            return this;
        }

        /** The operation takes {@code Idempotency-Key}. */
        Call idempotent() {
            this.idempotent = true;
            return this;
        }

        /** The operation takes {@code If-Match}. */
        Call conditional() {
            this.ifMatch = true;
            return this;
        }

        Call retrySafe(boolean retrySafe) {
            this.retrySafe = retrySafe;
            return this;
        }

        /** A public operation: sent without an API key. */
        Call publicOperation() {
            this.authenticated = false;
            return this;
        }

        /** The same call for one page: {@code cursor} replaces the one the caller gave (which starts the listing). */
        Call page(String cursor) {
            if (cursor == null) {
                return this;
            }
            Call c = new Call(this);
            Map<String, List<String>> q = new LinkedHashMap<>(query);
            q.put("cursor", List.of(cursor));
            c.query = q;
            return c;
        }

        static String expand(String template, String... ids) {
            Matcher m = Pattern.compile("\\{(\\w+)\\}").matcher(template);
            StringBuilder out = new StringBuilder();
            int i = 0;
            while (m.find()) {
                if (i >= ids.length || ids[i] == null) {
                    throw new IllegalArgumentException(template + ": {" + m.group(1) + "} is required");
                }
                m.appendReplacement(out, Matcher.quoteReplacement(encode(ids[i++])));
            }
            m.appendTail(out);
            return out.toString();
        }
    }

    final String apiKey;
    final String apiVersion;
    final String baseUrl;
    final int maxRetries;
    final Duration timeout;
    final String acceptLanguage;
    final Map<String, String> defaultHeaders;
    final Consumer<DeprecationNotice> onDeprecation;
    final String myleClient;
    final HttpClient http;
    final Function<MyleApiException.Data, MyleApiException> errors;
    private final Set<String> noticed = ConcurrentHashMap.newKeySet();

    HttpCore(
            String apiKey,
            String apiVersion,
            String baseUrl,
            int maxRetries,
            Duration timeout,
            String acceptLanguage,
            Map<String, String> defaultHeaders,
            Consumer<DeprecationNotice> onDeprecation,
            String myleClient,
            HttpClient http,
            Function<MyleApiException.Data, MyleApiException> errors) {
        this.apiKey = apiKey;
        this.apiVersion = apiVersion;
        this.baseUrl = baseUrl.replaceAll("/+$", "");
        this.maxRetries = maxRetries;
        this.timeout = timeout;
        this.acceptLanguage = acceptLanguage;
        this.defaultHeaders = Map.copyOf(defaultHeaders);
        this.onDeprecation = onDeprecation;
        this.myleClient = myleClient;
        this.http = http;
        this.errors = errors;
    }

    /** The default {@code onDeprecation}: a warning through {@code System.Logger} {@code fr.myleapp.myle}. */
    static void logDeprecation(DeprecationNotice n) {
        String sunset = n.sunset() != null ? " and served until " + n.sunset() : "";
        String link = n.link() != null ? ": " + n.link() : ".";
        LOGGER.log(System.Logger.Level.WARNING, "Myle API: " + n.method() + " " + n.path() + " (" + n.operationId()
                + ") answered with the behavior of Myle-API-Version " + n.apiVersion() + ", which is deprecated"
                + sunset + ". Move to a newer apiVersion" + link);
    }

    // -- sending

    /** Sends a call, retrying what is safe to retry; answers the success, or throws the error. */
    Answer send(Call call, RequestOptions options) {
        RequestOptions o = options == null ? RequestOptions.none() : options;
        if (call.authenticated && (apiKey == null || apiKey.isEmpty())) {
            throw new MyleException(
                    "No API key: pass apiKey to MyleClient.builder() or set the MYLE_API_KEY environment variable.");
        }
        Duration attemptTimeout = o.timeout() != null ? o.timeout() : timeout;
        boolean bounded = attemptTimeout != null && !attemptTimeout.isZero() && !attemptTimeout.isNegative();
        int retries = o.maxRetries() != null ? o.maxRetries() : maxRetries;
        HttpRequest request = request(call, o, bounded ? attemptTimeout : null);
        int attempt = 0;
        while (true) {
            boolean retriesLeft = attempt < retries;
            HttpResponse<byte[]> response;
            CompletableFuture<HttpResponse<byte[]>> pending =
                    http.sendAsync(request, HttpResponse.BodyHandlers.ofByteArray());
            try {
                response = bounded ? pending.get(attemptTimeout.toNanos(), TimeUnit.NANOSECONDS) : pending.get();
            } catch (TimeoutException e) {
                pending.cancel(true);
                if (call.retrySafe && retriesLeft) {
                    sleep(backoff(attempt++));
                    continue;
                }
                throw new MyleTimeoutException(
                        "No answer to " + call.method + " " + call.pathTemplate + " within " + attemptTimeout, e);
            } catch (InterruptedException e) {
                pending.cancel(true);
                Thread.currentThread().interrupt();
                throw new MyleConnectionException(
                        "Interrupted while waiting for " + call.method + " " + call.pathTemplate, e);
            } catch (ExecutionException e) {
                Throwable cause = e.getCause() != null ? e.getCause() : e;
                if (call.retrySafe && retriesLeft) {
                    sleep(backoff(attempt++));
                    continue;
                }
                if (cause instanceof HttpTimeoutException) {
                    throw new MyleTimeoutException(
                            "No answer to " + call.method + " " + call.pathTemplate + " within " + attemptTimeout,
                            cause);
                }
                throw new MyleConnectionException(
                        "The request to " + call.method + " " + call.pathTemplate + " failed: " + describe(cause),
                        cause);
            }
            ResponseInfo info = info(response);
            notice(call, response.headers());
            if (response.statusCode() >= 200 && response.statusCode() < 300) {
                byte[] bytes = response.body() == null ? new byte[0] : response.body();
                return call.accept != null ? new Answer(null, bytes, info) : new Answer(Json.parse(bytes), null, info);
            }
            MyleApiException error = error(response);
            Duration wait = error.retryAfter().orElse(null);
            if (retryable(call, error) && retriesLeft && (wait == null || wait.compareTo(MAX_RETRY_AFTER) <= 0)) {
                sleep(wait != null ? wait : backoff(attempt));
                attempt++;
                continue;
            }
            throw error;
        }
    }

    /** Sends a call whose answer is a file: its bytes untouched, never decoded. */
    FileDownload file(Call call, RequestOptions options) {
        Answer a = send(call, options);
        HttpHeaders h = a.info().headers();
        return new FileDownload(a.bytes(), FileDownload.filenameOf(h.firstValue("Content-Disposition").orElse(null)),
                h.firstValue("Content-Type").orElse(call.accept), a.info());
    }

    private HttpRequest request(Call call, RequestOptions o, Duration attemptTimeout) {
        StringBuilder url = new StringBuilder(baseUrl).append(call.path);
        String sep = "?";
        for (Map.Entry<String, List<String>> e : call.query.entrySet()) {
            for (String v : e.getValue()) {
                url.append(sep).append(encode(e.getKey())).append('=').append(encode(v));
                sep = "&";
            }
        }
        Map<String, String> headers = new LinkedHashMap<>();
        headers.put("Accept", call.accept != null ? call.accept : "application/json");
        headers.put("Myle-API-Version", apiVersion);
        headers.put("Myle-Client", myleClient);
        headers.putAll(defaultHeaders);
        if (apiKey != null && !apiKey.isEmpty()) {
            headers.put("Authorization", "Bearer " + apiKey);
        }
        String language = o.acceptLanguage() != null ? o.acceptLanguage() : acceptLanguage;
        if (language != null) {
            headers.put("Accept-Language", language);
        }
        HttpRequest.BodyPublisher publisher = HttpRequest.BodyPublishers.noBody();
        if (call.rawBody != null) {
            publisher = HttpRequest.BodyPublishers.ofByteArray(call.rawBody);
            headers.put("Content-Type", call.contentType);
        } else if (call.body != null) {
            publisher = HttpRequest.BodyPublishers.ofByteArray(Json.write(call.body));
            headers.put("Content-Type", call.contentType != null ? call.contentType : "application/json");
        }
        if (call.idempotent) {
            // One key per call, chosen before the first attempt: every retry sends the same one.
            headers.put("Idempotency-Key", o.idempotencyKey() != null ? o.idempotencyKey() : UUID.randomUUID().toString());
        }
        if (call.ifMatch && o.ifMatch() != null) {
            headers.put("If-Match", o.ifMatch());
        }
        headers.putAll(o.extraHeaders());
        HttpRequest.Builder b = HttpRequest.newBuilder(URI.create(url.toString())).method(call.method, publisher);
        headers.forEach(b::setHeader);
        if (attemptTimeout != null) {
            b.timeout(attemptTimeout);
        }
        return b.build();
    }

    private static ResponseInfo info(HttpResponse<?> response) {
        HttpHeaders h = response.headers();
        return new ResponseInfo(
                response.statusCode(),
                h,
                h.firstValue("Myle-Request-Id").orElse(null),
                "true".equals(h.firstValue("Myle-Idempotent-Replayed").orElse(null)));
    }

    private MyleApiException error(HttpResponse<byte[]> response) {
        byte[] bytes = response.body() == null ? new byte[0] : response.body();
        String text = new String(bytes, StandardCharsets.UTF_8);
        JsonNode parsed = Json.parse(bytes);
        JsonNode envelope = parsed != null && parsed.isObject() ? parsed : null;
        String code = Json.string(envelope, "code");
        JsonNode context = Json.member(envelope, "context");
        String message = Json.string(envelope, "error");
        if (message == null) {
            message = text.length() > 500 ? text.substring(0, 500) : text;
        }
        if (message.isEmpty()) {
            message = "HTTP " + response.statusCode();
        }
        String requestId = Json.string(envelope, "request_id");
        if (requestId == null) {
            requestId = response.headers().firstValue("Myle-Request-Id").orElse(null);
        }
        MyleApiException.Data data = new MyleApiException.Data(
                response.statusCode(),
                code == null ? "" : code,
                context != null && context.isObject() ? (ObjectNode) context : Json.object(),
                message,
                requestId,
                response.headers(),
                parsed,
                text,
                retryAfter(response.headers().firstValue("Retry-After").orElse(null)));
        return errors.apply(data);
    }

    private static boolean retryable(Call call, MyleApiException error) {
        return error.status() == 429 // refused before anything ran
                || "core.idempotency-key-in-use".equals(error.code()) // the first call with this key still runs
                || (call.retrySafe && (error.status() >= 500 || error.status() == 408));
    }

    private void notice(Call call, HttpHeaders headers) {
        String deprecation = headers.firstValue("Deprecation").orElse(null);
        String sunset = headers.firstValue("Sunset").orElse(null);
        if ((deprecation == null && sunset == null) || onDeprecation == null || !noticed.add(call.operationId)) {
            return;
        }
        Matcher link = LINK_DEPRECATION.matcher(String.join(", ", headers.allValues("Link")));
        onDeprecation.accept(new DeprecationNotice(call.operationId, call.method, call.pathTemplate, apiVersion,
                deprecation, sunset, link.find() ? link.group(1) : null));
    }

    // -- helpers

    /** {@code Retry-After}: a number of seconds or an HTTP date. */
    static Duration retryAfter(String value) {
        if (value == null || value.isBlank()) {
            return null;
        }
        try {
            double seconds = Double.parseDouble(value.trim());
            return Duration.ofMillis((long) (Math.max(0.0, seconds) * 1000));
        } catch (NumberFormatException e) {
            // an HTTP date
        }
        try {
            ZonedDateTime when = ZonedDateTime.parse(value.trim(), DateTimeFormatter.RFC_1123_DATE_TIME);
            Duration d = Duration.between(ZonedDateTime.now(when.getZone()), when);
            return d.isNegative() ? Duration.ZERO : d;
        } catch (DateTimeParseException e) {
            return null;
        }
    }

    /** Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter. */
    static Duration backoff(int attempt) {
        double seconds = Math.min(8.0, 0.5 * Math.pow(2, attempt)) * (1 - ThreadLocalRandom.current().nextDouble() * 0.25);
        return Duration.ofMillis((long) (seconds * 1000));
    }

    private static void sleep(Duration d) {
        try {
            Thread.sleep(d.toMillis());
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
            throw new MyleConnectionException("Interrupted while waiting to retry", e);
        }
    }

    private static String describe(Throwable t) {
        return t.getMessage() != null ? t.getMessage() : t.getClass().getSimpleName();
    }

    /** Percent-encodes a path segment or a query component: everything but the unreserved characters. */
    static String encode(String s) {
        StringBuilder out = new StringBuilder();
        for (byte b : s.getBytes(StandardCharsets.UTF_8)) {
            char c = (char) (b & 0xff);
            if ((c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || (c >= '0' && c <= '9')
                    || c == '-' || c == '.' || c == '_' || c == '~') {
                out.append(c);
            } else {
                out.append('%').append(Character.toUpperCase(Character.forDigit((b >> 4) & 0xf, 16)))
                        .append(Character.toUpperCase(Character.forDigit(b & 0xf, 16)));
            }
        }
        return out.toString();
    }
}

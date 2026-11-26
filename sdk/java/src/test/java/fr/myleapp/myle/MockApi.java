package fr.myleapp.myle;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.sun.net.httpserver.HttpExchange;
import com.sun.net.httpserver.HttpServer;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.io.UncheckedIOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.URLDecoder;
import java.nio.charset.StandardCharsets;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Locale;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/**
 * A local mock of the Myle API for the tests: 127.0.0.1, a free port, no network. It answers each operation of
 * src/test/resources/examples.json (generated from the document by sdk/generator), or what a test's handler says.
 */
final class MockApi implements AutoCloseable {
    static final ObjectMapper MAPPER = new ObjectMapper();
    static final JsonNode FIXTURES = load();
    static final String REQUEST_ID = FIXTURES.get("requestId").asText();

    /** A request the mock received. */
    record Received(String method, String path, Map<String, List<String>> query, Map<String, String> headers, byte[] body) {
        String header(String name) {
            return headers.get(name.toLowerCase(Locale.ROOT));
        }

        String param(String name) {
            List<String> values = query.get(name);
            return values == null ? null : values.get(0);
        }

        JsonNode json() {
            try {
                return body.length == 0 ? null : MAPPER.readTree(body);
            } catch (IOException e) {
                throw new UncheckedIOException(e);
            }
        }
    }

    /** An answer: status, headers, body (JSON value, or raw bytes). */
    record Reply(int status, Map<String, String> headers, byte[] body, long delayMillis, boolean drop) {
        static Reply json(int status, Object body) {
            return json(status, Map.of(), body);
        }

        static Reply json(int status, Map<String, String> headers, Object body) {
            Map<String, String> h = new LinkedHashMap<>(headers);
            h.putIfAbsent("Content-Type", "application/json");
            try {
                return new Reply(status, h, body == null ? new byte[0] : MAPPER.writeValueAsBytes(body), 0, false);
            } catch (IOException e) {
                throw new UncheckedIOException(e);
            }
        }

        static Reply empty(int status, Map<String, String> headers) {
            return new Reply(status, headers, new byte[0], 0, false);
        }

        /** The connection is closed without an answer. */
        static Reply dropped() {
            return new Reply(0, Map.of(), new byte[0], 0, true);
        }

        Reply delayed(long millis) {
            return new Reply(status, headers, body, millis, drop);
        }
    }

    interface Handler {
        /** The answer to a request, or {@code null} for the fixture's. */
        Reply answer(Received request, int attempt);
    }

    private final HttpServer server;
    private final ExecutorService executor = Executors.newFixedThreadPool(4);
    final List<Received> received = Collections.synchronizedList(new ArrayList<>());
    private volatile Handler handler;

    MockApi() {
        try {
            server = HttpServer.create(new InetSocketAddress(InetAddress.getLoopbackAddress(), 0), 0);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
        server.createContext("/", this::handle);
        server.setExecutor(executor);
        server.start();
    }

    String baseUrl() {
        return "http://127.0.0.1:" + server.getAddress().getPort();
    }

    MockApi on(Handler handler) {
        this.handler = handler;
        received.clear();
        return this;
    }

    Received request(int i) {
        return received.get(i);
    }

    @Override
    public void close() {
        server.stop(0);
        executor.shutdownNow();
    }

    private void handle(HttpExchange exchange) throws IOException {
        Received r;
        try (InputStream in = exchange.getRequestBody()) {
            Map<String, String> headers = new LinkedHashMap<>();
            exchange.getRequestHeaders().forEach((k, v) -> headers.put(k.toLowerCase(Locale.ROOT), String.join(", ", v)));
            r = new Received(exchange.getRequestMethod(), exchange.getRequestURI().getRawPath(),
                    query(exchange.getRequestURI().getRawQuery()), headers, in.readAllBytes());
        }
        int attempt;
        synchronized (received) {
            received.add(r);
            attempt = (int) received.stream().filter(x -> x.method().equals(r.method()) && x.path().equals(r.path())).count();
        }
        Handler h = handler;
        Reply reply = h == null ? null : h.answer(r, attempt);
        if (reply == null) {
            reply = fixture(r);
        }
        if (reply.delayMillis() > 0) {
            try {
                Thread.sleep(reply.delayMillis());
            } catch (InterruptedException e) {
                Thread.currentThread().interrupt();
            }
        }
        if (reply.drop()) {
            throw new IOException("dropped by the test"); // HttpServer closes the connection without an answer
        }
        reply.headers().forEach((k, v) -> exchange.getResponseHeaders().add(k, v));
        if (!exchange.getResponseHeaders().containsKey("Myle-Request-Id")) {
            exchange.getResponseHeaders().add("Myle-Request-Id", REQUEST_ID);
        }
        byte[] body = reply.body();
        exchange.sendResponseHeaders(reply.status(), body.length == 0 ? -1 : body.length);
        try (OutputStream out = exchange.getResponseBody()) {
            out.write(body);
        }
    }

    static Map<String, List<String>> query(String raw) {
        Map<String, List<String>> out = new LinkedHashMap<>();
        if (raw == null || raw.isEmpty()) {
            return out;
        }
        for (String pair : raw.split("&")) {
            int eq = pair.indexOf('=');
            String k = URLDecoder.decode(eq < 0 ? pair : pair.substring(0, eq), StandardCharsets.UTF_8);
            String v = eq < 0 ? "" : URLDecoder.decode(pair.substring(eq + 1), StandardCharsets.UTF_8);
            out.computeIfAbsent(k, x -> new ArrayList<>()).add(v);
        }
        return out;
    }

    /** The fixture's answer to a request: the file of this method, path and Accept, else the operation's success. */
    static Reply fixture(Received r) {
        for (JsonNode file : FIXTURES.get("files")) {
            if (file.get("method").asText().equals(r.method()) && concretePath(file).equals(r.path())
                    && file.get("accept").asText().equals(r.header("accept"))) {
                JsonNode success = file.get("success");
                Map<String, String> headers = new LinkedHashMap<>();
                success.get("headers").properties().forEach(e -> headers.put(e.getKey(), e.getValue().asText()));
                return new Reply(success.get("status").asInt(), headers, fileBytes(file), 0, false);
            }
        }
        for (JsonNode op : FIXTURES.get("operations")) {
            if (!op.get("method").asText().equals(r.method()) || !concretePath(op).equals(r.path())) {
                continue;
            }
            JsonNode success = op.get("success");
            Map<String, String> headers = new LinkedHashMap<>();
            success.get("headers").properties().forEach(e -> headers.put(e.getKey(), e.getValue().asText()));
            int status = success.get("status").asInt();
            return success.has("body") ? Reply.json(status, headers, success.get("body")) : Reply.empty(status, headers);
        }
        return Reply.json(404, envelope("core.not-found", null));
    }

    /** The bytes a file fixture answers: its base64, decoded. */
    static byte[] fileBytes(JsonNode file) {
        return Base64.getDecoder().decode(file.get("success").get("base64").asText());
    }

    /** The file fixture of a file method's id ({@code getInvoicePdf}). */
    static JsonNode file(String id) {
        for (JsonNode file : FIXTURES.get("files")) {
            if (file.get("id").asText().equals(id)) {
                return file;
            }
        }
        throw new IllegalArgumentException(id);
    }

    /** The path of a fixture operation (or file), with its example ids. */
    static String concretePath(JsonNode op) {
        JsonNode params = op.get("request").get("pathParams");
        Matcher m = Pattern.compile("\\{(\\w+)\\}").matcher(op.get("path").asText());
        StringBuilder out = new StringBuilder();
        while (m.find()) {
            m.appendReplacement(out, Matcher.quoteReplacement(HttpCore.encode(params.get(m.group(1)).asText())));
        }
        m.appendTail(out);
        return out.toString();
    }

    static JsonNode operation(String id) {
        for (JsonNode op : FIXTURES.get("operations")) {
            if (op.get("id").asText().equals(id)) {
                return op;
            }
        }
        throw new IllegalArgumentException(id);
    }

    static Map<String, Object> envelope(String code, Map<String, Object> context) {
        Map<String, Object> out = new LinkedHashMap<>();
        out.put("code", code);
        out.put("context", context == null ? Map.of() : context);
        out.put("error", code + "!");
        out.put("request_id", "REQ");
        return out;
    }

    private static JsonNode load() {
        try (InputStream in = MockApi.class.getResourceAsStream("/examples.json")) {
            return MAPPER.readTree(in);
        } catch (IOException e) {
            throw new UncheckedIOException(e);
        }
    }
}

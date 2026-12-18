package fr.myleapp.myle;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

import com.fasterxml.jackson.databind.JsonNode;
import java.io.ByteArrayInputStream;
import java.io.IOException;
import java.lang.reflect.Method;
import java.nio.charset.StandardCharsets;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Base64;
import java.util.List;
import java.util.Map;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.DynamicTest;
import org.junit.jupiter.api.TestFactory;

/**
 * The operations that receive a file (multipart/form-data): the parts that reach the wire, each way to give the file,
 * the Idempotency-Key and the retries. Nothing here runs when the document has no such operation.
 */
class UploadTest {
    static final MockApi MOCK = new MockApi();

    @AfterAll
    static void stop() {
        MOCK.close();
    }

    record Part(String name, String filename, String contentType, byte[] data) {}

    static List<JsonNode> uploads() {
        return StreamSupport.stream(MockApi.FIXTURES.get("operations").spliterator(), false)
                .filter(op -> op.has("upload")).toList();
    }

    static int indexOf(byte[] hay, byte[] needle, int from) {
        outer:
        for (int i = from; i + needle.length <= hay.length; i++) {
            for (int j = 0; j < needle.length; j++) {
                if (hay[i + j] != needle[j]) {
                    continue outer;
                }
            }
            return i;
        }
        return -1;
    }

    /** The parts of a multipart body: split on the boundary line, headers then content. */
    static List<Part> parts(MockApi.Received r) {
        String contentType = r.header("Content-Type");
        assertNotNull(contentType);
        assertTrue(contentType.startsWith("multipart/form-data; boundary="), contentType);
        byte[] delimiter = ("--" + contentType.substring(contentType.indexOf('=') + 1)).getBytes(StandardCharsets.UTF_8);
        byte[] crlf2 = "\r\n\r\n".getBytes(StandardCharsets.UTF_8);
        byte[] body = r.body();
        List<Part> out = new ArrayList<>();
        int at = indexOf(body, delimiter, 0);
        while (true) {
            int after = at + delimiter.length;
            if (body[after] == '-' && body[after + 1] == '-') {
                return out;
            }
            int head = after + 2;
            int headEnd = indexOf(body, crlf2, head);
            String headers = new String(body, head, headEnd - head, StandardCharsets.UTF_8);
            int next = indexOf(body, ("\r\n--" + new String(delimiter, StandardCharsets.UTF_8).substring(2)).getBytes(StandardCharsets.UTF_8), headEnd + 4);
            byte[] data = Arrays.copyOfRange(body, headEnd + 4, next);
            String name = null;
            String filename = null;
            String type = null;
            for (String line : headers.split("\r\n")) {
                if (line.startsWith("Content-Disposition:")) {
                    for (String piece : line.split("; ")) {
                        if (piece.startsWith("name=\"")) {
                            name = piece.substring(6, piece.length() - 1);
                        } else if (piece.startsWith("filename=\"")) {
                            filename = piece.substring(10, piece.length() - 1);
                        }
                    }
                } else if (line.startsWith("Content-Type:")) {
                    type = line.substring(14);
                }
            }
            out.add(new Part(name, filename, type, data));
            at = next + 2;
        }
    }

    /** The params of an upload operation, from its fixture: the file's bytes, then each text field through its setter. */
    static Object params(Class<?> paramsClass, JsonNode upload) throws ReflectiveOperationException {
        Object builder = paramsClass.getMethod("builder").invoke(null);
        byte[] data = Base64.getDecoder().decode(upload.get("base64").asText());
        builder.getClass().getMethod("file", byte[].class, String.class).invoke(builder, data, null);
        for (Map.Entry<String, JsonNode> e : upload.get("fields").properties()) {
            Method setter = Arrays.stream(builder.getClass().getMethods())
                    .filter(m -> m.getName().equals(OperationsTest.javaName(e.getKey())) && m.getParameterCount() == 1)
                    .findFirst().orElseThrow();
            setter.invoke(builder, OperationsTest.value(setter.getGenericParameterTypes()[0], e.getValue()));
        }
        return builder.getClass().getMethod("build").invoke(builder);
    }

    static void assertUpload(MockApi.Received r, JsonNode upload) {
        List<Part> parts = parts(r);
        assertEquals(upload.get("fields").size() + 1, parts.size());
        for (Part p : parts) {
            if (p.name().equals(upload.get("fileField").asText())) {
                assertArrayEquals(Base64.getDecoder().decode(upload.get("base64").asText()), p.data());
                assertEquals(upload.get("filename").asText(), p.filename());
                assertEquals("application/octet-stream", p.contentType());
            } else {
                JsonNode want = upload.get("fields").get(p.name());
                assertNotNull(want, p.name());
                assertEquals(want.asText(), new String(p.data(), StandardCharsets.UTF_8), p.name());
                assertEquals(null, p.filename());
            }
        }
    }

    /** Calls the first upload operation's method with the given builder step. */
    static Object send(JsonNode op, java.util.function.Consumer<Object> fill, RequestOptions options) throws Throwable {
        MyleClient client = MyleClient.builder().apiKey("test-key").baseUrl(MOCK.baseUrl()).maxRetries(1).onDeprecation(null).build();
        JsonNode call = op.get("call");
        Object resource = OperationsTest.resource(client, call);
        List<Object> args = new ArrayList<>();
        call.get("ids").forEach(id -> args.add(id.asText()));
        Method m = OperationsTest.primary(resource, call.get("method").asText(), args.size());
        Class<?> paramsClass = m.getParameterTypes()[args.size()];
        Object builder = paramsClass.getMethod("builder").invoke(null);
        fill.accept(builder);
        args.add(builder.getClass().getMethod("build").invoke(builder));
        args.add(options);
        return OperationsTest.invoke(m, resource, args.toArray());
    }

    static void file(Object builder, Class<?>[] types, Object... args) {
        try {
            builder.getClass().getMethod("file", types).invoke(builder, args);
        } catch (ReflectiveOperationException e) {
            throw new AssertionError(e);
        }
    }

    @TestFactory
    Stream<DynamicTest> everyKindOfFileSendsTheSameBytes() {
        return uploads().stream().map(op -> DynamicTest.dynamicTest(op.get("id").asText(), () -> {
            byte[] data = Base64.getDecoder().decode(op.get("upload").get("base64").asText());
            Path path = Files.createTempFile("myle-upload", ".bin");
            Files.write(path, data);
            try {
                Map<String, Object[]> kinds = Map.of(
                        "path", new Object[] {path, path.getFileName().toString()},
                        "bytes", new Object[] {data, "given.bin"},
                        "nameless bytes", new Object[] {data, "file"},
                        "stream", new Object[] {new ByteArrayInputStream(data), "s.bin"});
                for (Map.Entry<String, Object[]> kind : kinds.entrySet()) {
                    MOCK.on(null);
                    Object[] k = kind.getValue();
                    send(op, b -> {
                        switch (kind.getKey()) {
                            case "path" -> file(b, new Class<?>[] {Path.class}, k[0]);
                            case "bytes" -> file(b, new Class<?>[] {byte[].class, String.class}, k[0], k[1]);
                            case "nameless bytes" -> file(b, new Class<?>[] {byte[].class, String.class}, k[0], null);
                            default -> file(b, new Class<?>[] {java.io.InputStream.class, String.class}, k[0], k[1]);
                        }
                    }, RequestOptions.none());
                    MockApi.Received r = MOCK.request(0);
                    Part sent = parts(r).stream().filter(p -> p.name().equals(op.get("upload").get("fileField").asText())).findFirst().orElseThrow();
                    assertArrayEquals(data, sent.data(), kind.getKey());
                    assertEquals(k[1], sent.filename(), kind.getKey());
                }
            } finally {
                Files.deleteIfExists(path);
            }
        }));
    }

    @TestFactory
    Stream<DynamicTest> aRetrySendsTheSameBytesAndKey() {
        return uploads().stream().map(op -> DynamicTest.dynamicTest(op.get("id").asText(), () -> {
            byte[] data = Base64.getDecoder().decode(op.get("upload").get("base64").asText());
            MOCK.on((r, attempt) -> attempt == 1
                    ? MockApi.Reply.json(503, Map.of("code", "core.unavailable", "context", Map.of(), "error", "x", "request_id", "x"))
                    : null);
            send(op, b -> file(b, new Class<?>[] {java.io.InputStream.class, String.class}, new ByteArrayInputStream(data), "r.bin"),
                    RequestOptions.none());
            assertEquals(2, MOCK.received.size());
            assertEquals(MOCK.request(0).header("Idempotency-Key"), MOCK.request(1).header("Idempotency-Key"));
            for (int i = 0; i < 2; i++) {
                assertArrayEquals(data, parts(MOCK.request(i)).stream().filter(p -> p.filename() != null).findFirst().orElseThrow().data());
            }
        }));
    }

    @TestFactory
    Stream<DynamicTest> aMissingFileIsRefusedByTheBuilder() {
        return uploads().stream().map(op -> DynamicTest.dynamicTest(op.get("id").asText(), () -> {
            MOCK.on(null);
            Throwable e = assertThrows(Throwable.class, () -> send(op, b -> { }, RequestOptions.none()));
            Throwable cause = e instanceof java.lang.reflect.InvocationTargetException i ? i.getCause() : e;
            assertTrue(cause.getMessage().contains("file is required") || cause.getCause() != null
                    && cause.getCause().getMessage().contains("file is required"), String.valueOf(cause));
            assertEquals(0, MOCK.received.size());
        }));
    }
}

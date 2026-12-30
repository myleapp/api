package fr.myleapp.myle;

import static org.junit.jupiter.api.Assertions.assertArrayEquals;
import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertInstanceOf;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;
import static org.junit.jupiter.api.Assertions.fail;

import com.fasterxml.jackson.databind.JsonNode;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.lang.reflect.Modifier;
import java.lang.reflect.ParameterizedType;
import java.lang.reflect.RecordComponent;
import java.lang.reflect.Type;
import java.time.LocalDate;
import java.time.OffsetDateTime;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Comparator;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.stream.Stream;
import java.util.stream.StreamSupport;
import org.junit.jupiter.api.AfterAll;
import org.junit.jupiter.api.DynamicTest;
import org.junit.jupiter.api.Test;
import org.junit.jupiter.api.TestFactory;

/**
 * Every operation of the document, called through the SDK against the mock: the request it sends and what it makes of
 * the answer; every error code each operation declares, thrown as its class; every file method (fixtures' `files`):
 * its request, its bytes untouched, its errors; the class tree.
 * Driven by the fixtures, through reflection: the typed builders are fed the fixtures' values.
 */
class OperationsTest {
    static final MockApi MOCK = new MockApi();

    @AfterAll
    static void stop() {
        MOCK.close();
    }

    static MyleClient client() {
        return MyleClient.builder().apiKey("test-key").baseUrl(MOCK.baseUrl()).maxRetries(0).onDeprecation(null).build();
    }

    static Stream<JsonNode> operations() {
        return StreamSupport.stream(MockApi.FIXTURES.get("operations").spliterator(), false);
    }

    /** The IR's class name (`…Error`) as the Java SDK names it (`…Exception`). */
    static String exceptionName(String irClass) {
        return (irClass.endsWith("Error") ? irClass.substring(0, irClass.length() - 5) : irClass) + "Exception";
    }

    // -- reaching and calling a method

    static Object resource(MyleClient client, JsonNode call) throws ReflectiveOperationException {
        String scope = call.get("scope").asText();
        Object node = switch (scope) {
            case "organization" -> client.organization(call.get("organizationId").asText());
            case "me" -> client.me();
            default -> client;
        };
        for (JsonNode accessor : call.get("accessors")) {
            node = node.getClass().getMethod(javaName(accessor.asText())).invoke(node);
        }
        return node;
    }

    static String javaName(String wire) {
        return switch (wire) {
            case "default", "class", "new", "package", "public", "private", "static", "import", "interface", "enum",
                    "record", "var", "yield", "switch", "case", "final", "int", "long", "boolean", "char", "byte",
                    "short", "double", "float", "void", "this", "super", "return", "throw", "throws", "try", "catch",
                    "finally", "for", "while", "do", "if", "else", "break", "continue", "goto", "const", "assert",
                    "abstract", "native", "transient", "volatile", "synchronized", "strictfp", "extends", "implements",
                    "instanceof", "protected", "true", "false", "null", "sealed", "permits" -> wire + "_";
            default -> wire;
        };
    }

    /** The full signature of a method: its ids, its parameters object if any, then RequestOptions. */
    static Method primary(Object resource, String name, int ids) {
        return Arrays.stream(resource.getClass().getMethods())
                .filter(m -> m.getName().equals(name) || m.getName().equals(name + "_"))
                .filter(m -> m.getParameterCount() > ids
                        && m.getParameterTypes()[m.getParameterCount() - 1] == RequestOptions.class)
                .max(Comparator.comparingInt(Method::getParameterCount))
                .orElseThrow(() -> new AssertionError("no method " + name));
    }

    static Object invoke(Method m, Object target, Object... args) throws Throwable {
        try {
            return m.invoke(target, args);
        } catch (InvocationTargetException e) {
            throw e.getCause();
        }
    }

    /** Calls the operation of a fixture with its example ids and body; a list answers its first page. */
    static Object call(MyleClient client, JsonNode op) throws Throwable {
        JsonNode call = op.get("call");
        Object resource = resource(client, call);
        List<Object> args = new ArrayList<>();
        call.get("ids").forEach(id -> args.add(id.asText()));
        Method m = primary(resource, call.get("method").asText(), args.size());
        if (m.getParameterCount() == args.size() + 2) {
            Class<?> paramsClass = m.getParameterTypes()[args.size()];
            JsonNode params = call.get("params");
            JsonNode upload = op.get("upload");
            if (upload != null) {
                args.add(UploadTest.params(paramsClass, upload));
            } else {
                args.add(build(paramsClass, params == null || params.isNull() ? MockApi.MAPPER.createObjectNode() : params));
            }
        }
        args.add(RequestOptions.none());
        Object result = invoke(m, resource, args.toArray());
        return result instanceof Paginator<?> p ? p.firstPage() : result;
    }

    // -- building typed values from the fixtures' JSON

    /** A parameters class or a request object, through its builder: one setter per member of the JSON. */
    static Object build(Class<?> cls, JsonNode json) throws ReflectiveOperationException {
        Object builder = cls.getMethod("builder").invoke(null);
        for (Map.Entry<String, JsonNode> e : json.properties()) {
            Method setter = Arrays.stream(builder.getClass().getMethods())
                    .filter(m -> m.getName().equals(javaName(e.getKey())) && m.getParameterCount() == 1 && !m.isVarArgs())
                    .findFirst()
                    .orElseThrow(() -> new AssertionError(cls.getSimpleName() + ": no setter " + e.getKey()));
            setter.invoke(builder, value(setter.getGenericParameterTypes()[0], e.getValue()));
        }
        return builder.getClass().getMethod("build").invoke(builder);
    }

    static Object value(Type type, JsonNode v) throws ReflectiveOperationException {
        if (v == null || v.isNull()) {
            return null;
        }
        if (type instanceof ParameterizedType p) {
            Type raw = p.getRawType();
            if (raw == List.class) {
                List<Object> out = new ArrayList<>();
                for (JsonNode item : v) {
                    out.add(value(p.getActualTypeArguments()[0], item));
                }
                return out;
            }
            if (raw == Map.class) {
                Map<String, Object> out = new LinkedHashMap<>();
                for (Map.Entry<String, JsonNode> e : v.properties()) {
                    out.put(e.getKey(), value(p.getActualTypeArguments()[1], e.getValue()));
                }
                return out;
            }
            throw new AssertionError("unexpected type " + type);
        }
        Class<?> cls = (Class<?>) type;
        if (cls == String.class) {
            return v.asText();
        }
        if (cls == LocalDate.class) {
            return LocalDate.parse(v.asText());
        }
        if (cls == OffsetDateTime.class) {
            return OffsetDateTime.parse(v.asText());
        }
        if (cls == Long.class || cls == long.class) {
            return v.asLong();
        }
        if (cls == Integer.class || cls == int.class) {
            return v.asInt();
        }
        if (cls == Double.class || cls == double.class) {
            return v.asDouble();
        }
        if (cls == Boolean.class || cls == boolean.class) {
            return v.asBoolean();
        }
        if (JsonNode.class.isAssignableFrom(cls)) {
            return v;
        }
        if (MyleEnum.class.isAssignableFrom(cls)) {
            return cls.getMethod("of", String.class).invoke(null, v.asText());
        }
        if (cls.isRecord()) {
            RecordComponent[] all = cls.getRecordComponents();
            RecordComponent[] comps = Arrays.copyOf(all, all.length - 1); // without meta
            Object[] args = new Object[comps.length];
            Class<?>[] types = new Class<?>[comps.length];
            for (int i = 0; i < comps.length; i++) {
                types[i] = comps[i].getType();
                args[i] = value(comps[i].getGenericType(), v.get(wireName(comps[i].getName())));
            }
            return cls.getConstructor(types).newInstance(args);
        }
        return build(cls, v);
    }

    static String wireName(String javaName) {
        return javaName.endsWith("_") ? javaName.substring(0, javaName.length() - 1) : javaName;
    }

    // -- checking a decoded value against its JSON, member by member

    static void assertDecoded(Object value, JsonNode json, String where) throws ReflectiveOperationException {
        if (json == null || json.isNull()) {
            assertNull(value, where);
            return;
        }
        assertNotNull(value, where);
        if (value instanceof Record r) {
            assertInstanceOf(MyleObject.class, r, where);
            for (RecordComponent c : r.getClass().getRecordComponents()) {
                if (c.getName().equals("meta")) {
                    continue;
                }
                assertDecoded(c.getAccessor().invoke(r), json.get(wireName(c.getName())), where + "." + c.getName());
            }
        } else if (value instanceof List<?> list) {
            assertEquals(json.size(), list.size(), where);
            for (int i = 0; i < list.size(); i++) {
                assertDecoded(list.get(i), json.get(i), where + "[" + i + "]");
            }
        } else if (value instanceof Map<?, ?> map) {
            assertEquals(json.size(), map.size(), where);
            for (Map.Entry<?, ?> e : map.entrySet()) {
                assertDecoded(e.getValue(), json.get((String) e.getKey()), where + "." + e.getKey());
            }
        } else if (value instanceof MyleEnum e) {
            assertEquals(json.asText(), e.value(), where);
            assertTrue(e.isKnown(), where);
        } else if (value instanceof OffsetDateTime t) {
            assertEquals(OffsetDateTime.parse(json.asText()), t, where);
        } else if (value instanceof LocalDate d) {
            assertEquals(LocalDate.parse(json.asText()), d, where);
        } else if (value instanceof JsonNode n) {
            assertEquals(json, n, where);
        } else if (value instanceof Number n) {
            assertEquals(json.asDouble(), n.doubleValue(), where);
        } else if (value instanceof Boolean b) {
            assertEquals(json.asBoolean(), b, where);
        } else {
            assertEquals(json.asText(), value, where);
        }
    }

    static void checkRequest(JsonNode op) {
        assertEquals(1, MOCK.received.size(), "one request");
        MockApi.Received r = MOCK.request(0);
        assertEquals(op.get("method").asText(), r.method());
        assertEquals(MockApi.concretePath(op), r.path());
        assertEquals("Bearer test-key", r.header("Authorization"));
        assertEquals(MockApi.FIXTURES.get("apiVersion").asText(), r.header("Myle-API-Version"));
        assertEquals("sdk-java/" + MyleClient.VERSION, r.header("Myle-Client"));
        JsonNode body = op.get("request").get("body");
        if (op.has("upload")) {
            UploadTest.assertUpload(r, op.get("upload"));
            assertNotNull(r.header("Idempotency-Key"));
        } else if (body == null || body.isNull()) {
            assertNull(r.json(), "no body");
            assertNull(r.header("Content-Type"));
        } else {
            assertEquals(body, r.json());
        }
    }

    static void checkResult(Object result, JsonNode op) throws ReflectiveOperationException {
        String kind = op.get("call").get("kind").asText();
        JsonNode success = op.get("success");
        switch (kind) {
            case "single" -> {
                MyleObject object = assertInstanceOf(MyleObject.class, result);
                assertEquals(success.get("body"), object.toJson());
                assertEquals(success.get("headers").path("ETag").textValue(), object.etag());
                assertEquals(MockApi.REQUEST_ID, object.lastResponse().requestId());
                assertDecoded(result, success.get("body"), op.get("id").asText());
            }
            case "list" -> {
                Page<?> page = assertInstanceOf(Page.class, result);
                JsonNode expected = success.get("body").get("data");
                assertEquals(expected.size(), page.data().size());
                for (int i = 0; i < expected.size(); i++) {
                    Object item = page.data().get(i);
                    if (item instanceof MyleObject o) {
                        assertEquals(expected.get(i), o.toJson());
                    }
                    assertDecoded(item, expected.get(i), op.get("id").asText() + "[" + i + "]");
                }
                assertFalse(page.hasMore());
            }
            default -> assertNull(result);
        }
    }

    @TestFactory
    Stream<DynamicTest> everyOperation() {
        return operations().map(op -> DynamicTest.dynamicTest(
                op.get("id").asText() + ": " + op.get("method").asText() + " " + op.get("path").asText(), () -> {
                    MOCK.on(null);
                    Object result = call(client(), op);
                    checkRequest(op);
                    checkResult(result, op);
                }));
    }

    @TestFactory
    Stream<DynamicTest> everyDeclaredErrorIsThrownAsItsClass() {
        return operations().map(op -> DynamicTest.dynamicTest(op.get("id").asText(), () -> {
            for (JsonNode error : op.get("errors")) {
                JsonNode body = error.get("body");
                MOCK.on((r, a) -> MockApi.Reply.json(error.get("status").asInt(), body));
                MyleApiException e = assertThrows(MyleApiException.class, () -> call(client(), op));
                String expected = exceptionName(error.get("class").asText());
                assertEquals(expected, e.getClass().getSimpleName(), op.get("id").asText() + ": " + error.get("code"));
                assertEquals(error.get("status").asInt(), e.status());
                assertEquals(error.get("code").asText(), e.code());
                assertEquals(body.get("context"), e.rawContext());
                assertEquals(body.get("error").asText(), e.apiMessage());
                assertEquals(body.get("request_id").asText(), e.requestId());
                Optional<Method> context = Arrays.stream(e.getClass().getDeclaredMethods())
                        .filter(m -> m.getName().equals("context") && m.getParameterCount() == 0).findFirst();
                if (context.isPresent()) {
                    Object typed = context.get().invoke(e);
                    assertEquals(body.get("context"), ((MyleObject) typed).toJson());
                    assertDecoded(typed, body.get("context"), error.get("code").asText());
                }
            }
        }));
    }

    static Stream<JsonNode> files() {
        return StreamSupport.stream(MockApi.FIXTURES.get("files").spliterator(), false);
    }

    @TestFactory
    Stream<DynamicTest> everyFileMethod() {
        return files().map(file -> DynamicTest.dynamicTest(
                file.get("id").asText() + ": " + file.get("call").get("method").asText() + " (" + file.get("accept").asText()
                        + ")", () -> {
                    MOCK.on(null);
                    FileDownload f = assertInstanceOf(FileDownload.class, call(client(), file));
                    assertEquals(1, MOCK.received.size(), "one request");
                    MockApi.Received r = MOCK.request(0);
                    assertEquals(file.get("method").asText(), r.method());
                    assertEquals(MockApi.concretePath(file), r.path());
                    assertEquals(file.get("accept").asText(), r.header("Accept"));
                    assertEquals("Bearer test-key", r.header("Authorization"));
                    assertNull(r.header("If-Match"));
                    assertNull(r.header("Idempotency-Key"));
                    assertEquals(0, r.body().length);
                    Map<String, List<String>> query = new LinkedHashMap<>();
                    file.get("request").get("query").properties().forEach(e -> query.put(e.getKey(), List.of(e.getValue().asText())));
                    assertEquals(query, r.query());
                    assertArrayEquals(MockApi.fileBytes(file), f.data(), "the bytes, untouched");
                    assertEquals(file.get("success").get("headers").get("Content-Type").asText(), f.contentType());
                    assertEquals(file.get("filename").textValue(), f.filename());
                    assertEquals(file.get("success").get("status").asInt(), f.lastResponse().status());
                    assertEquals(MockApi.REQUEST_ID, f.lastResponse().requestId());

                    // Every declared error: JSON, thrown as its class.
                    for (JsonNode error : file.get("errors")) {
                        JsonNode body = error.get("body");
                        MOCK.on((req, a) -> MockApi.Reply.json(error.get("status").asInt(), body));
                        MyleApiException e = assertThrows(MyleApiException.class, () -> call(client(), file));
                        assertEquals(exceptionName(error.get("class").asText()), e.getClass().getSimpleName(),
                                file.get("id").asText() + ": " + error.get("code"));
                        assertEquals(error.get("status").asInt(), e.status());
                        assertEquals(error.get("code").asText(), e.code());
                        assertEquals(body.get("request_id").asText(), e.requestId());
                    }
                }));
    }

    @Test
    void everyErrorCodeHasItsClassExtendingItsStatusClass() throws ReflectiveOperationException {
        JsonNode classes = MockApi.FIXTURES.get("errorClasses");
        assertEquals(classes.size(), ErrorCodes.CLASSES.size());
        for (Map.Entry<String, JsonNode> e : classes.properties()) {
            Class<? extends MyleApiException> cls = ErrorCodes.CLASSES.get(e.getKey());
            assertNotNull(cls, e.getKey());
            assertEquals(exceptionName(e.getValue().asText()), cls.getSimpleName());
            assertTrue(Modifier.isFinal(cls.getModifiers()), cls.getSimpleName());
            assertEquals(e.getKey(), cls.getField("CODE").get(null));
            Integer status = Arrays.stream(cls.getFields()).anyMatch(f -> f.getName().equals("STATUS"))
                    ? (Integer) cls.getField("STATUS").get(null) : null;
            // A status without a class of its own (410) extends MyleApiException.
            Class<?> byStatus = status == null ? null : StatusExceptions.classOf(status);
            Class<?> parent = byStatus == null ? MyleApiException.class : byStatus;
            assertNotNull(parent, cls.getSimpleName());
            if (status == null) {
                assertSame(MyleApiException.class, cls.getSuperclass(), cls.getSimpleName());
            } else {
                assertTrue(parent.isAssignableFrom(cls), cls.getSimpleName() + " extends " + parent.getSimpleName());
            }
            // The table builds the class of the code.
            MyleApiException built = ErrorCodes.of(new MyleApiException.Data(status == null ? 503 : status, e.getKey(),
                    MockApi.MAPPER.createObjectNode(), "m", null, null, null, "", null));
            assertSame(cls, built.getClass());
        }
        assertTrue(MyleException.class.isSealed());
        assertTrue(RuntimeException.class.isAssignableFrom(MyleException.class), "unchecked");
        if (!MyleApiException.class.getSuperclass().equals(MyleException.class)) {
            fail("MyleApiException extends MyleException");
        }
        assertTrue(InternalServerException.class.isAssignableFrom(ServiceUnavailableException.class));
    }
}

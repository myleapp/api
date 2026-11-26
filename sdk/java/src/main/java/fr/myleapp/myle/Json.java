// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/Json.java: edit the template.
package fr.myleapp.myle;

import com.fasterxml.jackson.core.JsonProcessingException;
import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.ObjectMapper;
import com.fasterxml.jackson.databind.node.ArrayNode;
import com.fasterxml.jackson.databind.node.JsonNodeFactory;
import com.fasterxml.jackson.databind.node.NullNode;
import com.fasterxml.jackson.databind.node.ObjectNode;
import java.nio.charset.StandardCharsets;
import java.time.LocalDate;
import java.time.OffsetDateTime;
import java.time.format.DateTimeFormatter;
import java.time.format.DateTimeParseException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.function.Function;

/**
 * The JSON of the wire, both ways: what the generated models and parameters call to read a response member by member
 * and to write a request. Reading is tolerant (a member missing or of an unexpected type reads as {@code null}),
 * never reflective: every model decodes itself with these helpers.
 */
final class Json {
    static final ObjectMapper MAPPER = new ObjectMapper();
    private static final JsonNodeFactory NODES = JsonNodeFactory.instance;

    private Json() {}

    // -- parsing and writing

    /** The JSON of a body, {@code null} when it is empty or not JSON. */
    static JsonNode parse(byte[] body) {
        if (body == null || body.length == 0) {
            return null;
        }
        try {
            return MAPPER.readTree(body);
        } catch (java.io.IOException e) {
            return null;
        }
    }

    static byte[] write(JsonNode node) {
        try {
            return MAPPER.writeValueAsString(node).getBytes(StandardCharsets.UTF_8);
        } catch (JsonProcessingException e) {
            throw new MyleException("Could not write the request body: " + e.getMessage(), e);
        }
    }

    static ObjectNode object() {
        return NODES.objectNode();
    }

    // -- reading a response member by member

    static JsonNode member(JsonNode node, String name) {
        if (node == null || !node.isObject()) {
            return null;
        }
        JsonNode value = node.get(name);
        return value == null || value.isNull() ? null : value;
    }

    static String string(JsonNode node, String name) {
        return asString(member(node, name));
    }

    static String asString(JsonNode value) {
        if (value == null || value.isNull() || value.isContainerNode()) {
            return null;
        }
        return value.asText();
    }

    static Long int64(JsonNode node, String name) {
        JsonNode value = member(node, name);
        return value != null && value.canConvertToLong() ? value.asLong() : null;
    }

    static Integer int32(JsonNode node, String name) {
        JsonNode value = member(node, name);
        return value != null && value.canConvertToInt() ? value.asInt() : null;
    }

    static long int64OrZero(JsonNode node, String name) {
        Long value = int64(node, name);
        return value == null ? 0L : value;
    }

    static int int32OrZero(JsonNode node, String name) {
        Integer value = int32(node, name);
        return value == null ? 0 : value;
    }

    static Double number(JsonNode node, String name) {
        JsonNode value = member(node, name);
        return value != null && value.isNumber() ? value.asDouble() : null;
    }

    static double numberOrZero(JsonNode node, String name) {
        Double value = number(node, name);
        return value == null ? 0.0 : value;
    }

    static Boolean bool(JsonNode node, String name) {
        JsonNode value = member(node, name);
        return value != null && value.isBoolean() ? value.asBoolean() : null;
    }

    static boolean boolOrFalse(JsonNode node, String name) {
        return Boolean.TRUE.equals(bool(node, name));
    }

    static OffsetDateTime dateTime(JsonNode node, String name) {
        String value = string(node, name);
        if (value == null) {
            return null;
        }
        try {
            return OffsetDateTime.parse(value);
        } catch (DateTimeParseException e) {
            return null;
        }
    }

    static LocalDate date(JsonNode node, String name) {
        String value = string(node, name);
        if (value == null) {
            return null;
        }
        try {
            return LocalDate.parse(value);
        } catch (DateTimeParseException e) {
            return null;
        }
    }

    /** Any JSON value, as it is ({@code null} for JSON {@code null}). */
    static JsonNode any(JsonNode node, String name) {
        JsonNode value = member(node, name);
        return value == null ? null : value.deepCopy();
    }

    static <T> T model(JsonNode node, String name, Function<JsonNode, T> decode) {
        JsonNode value = member(node, name);
        return value != null && value.isObject() ? decode.apply(value) : null;
    }

    /** A list member: unmodifiable, {@code null} when absent or {@code null}; an element of another type is null. */
    static <T> List<T> list(JsonNode node, String name, Function<JsonNode, T> decode) {
        return asList(member(node, name), decode);
    }

    static <T> List<T> asList(JsonNode value, Function<JsonNode, T> decode) {
        if (value == null || !value.isArray()) {
            return null;
        }
        List<T> out = new ArrayList<>(value.size());
        for (JsonNode item : value) {
            out.add(item == null || item.isNull() ? null : decode.apply(item));
        }
        return Collections.unmodifiableList(out);
    }

    static <T> Map<String, T> map(JsonNode node, String name, Function<JsonNode, T> decode) {
        return asMap(member(node, name), decode);
    }

    static <T> Map<String, T> asMap(JsonNode value, Function<JsonNode, T> decode) {
        if (value == null || !value.isObject()) {
            return null;
        }
        Map<String, T> out = new LinkedHashMap<>();
        for (Map.Entry<String, JsonNode> e : value.properties()) {
            out.put(e.getKey(), e.getValue().isNull() ? null : decode.apply(e.getValue()));
        }
        return Collections.unmodifiableMap(out);
    }

    // Element decoders, for lists and maps.

    static String stringOf(JsonNode value) {
        return asString(value);
    }

    static Long int64Of(JsonNode value) {
        return value.canConvertToLong() ? value.asLong() : null;
    }

    static Integer int32Of(JsonNode value) {
        return value.canConvertToInt() ? value.asInt() : null;
    }

    static Double numberOf(JsonNode value) {
        return value.isNumber() ? value.asDouble() : null;
    }

    static Boolean boolOf(JsonNode value) {
        return value.isBoolean() ? value.asBoolean() : null;
    }

    static OffsetDateTime dateTimeOf(JsonNode value) {
        try {
            return OffsetDateTime.parse(value.asText());
        } catch (DateTimeParseException e) {
            return null;
        }
    }

    static LocalDate dateOf(JsonNode value) {
        try {
            return LocalDate.parse(value.asText());
        } catch (DateTimeParseException e) {
            return null;
        }
    }

    static JsonNode anyOf(JsonNode value) {
        return value.deepCopy();
    }

    // -- writing a request: null is JSON null (in a merge patch, it clears the member)

    static JsonNode of(String value) {
        return value == null ? NullNode.instance : NODES.textNode(value);
    }

    static JsonNode of(Boolean value) {
        return value == null ? NullNode.instance : NODES.booleanNode(value);
    }

    static JsonNode of(Long value) {
        return value == null ? NullNode.instance : NODES.numberNode(value);
    }

    static JsonNode of(Integer value) {
        return value == null ? NullNode.instance : NODES.numberNode(value);
    }

    static JsonNode of(Double value) {
        return value == null ? NullNode.instance : NODES.numberNode(value);
    }

    static JsonNode of(LocalDate value) {
        return value == null ? NullNode.instance : NODES.textNode(value.toString());
    }

    static JsonNode of(OffsetDateTime value) {
        return value == null ? NullNode.instance : NODES.textNode(DateTimeFormatter.ISO_OFFSET_DATE_TIME.format(value));
    }

    static JsonNode of(MyleEnum value) {
        return value == null ? NullNode.instance : NODES.textNode(value.value());
    }

    static JsonNode of(JsonNode value) {
        return value == null ? NullNode.instance : value.deepCopy();
    }

    static <T> JsonNode model(T value, Function<T, JsonNode> encode) {
        return value == null ? NullNode.instance : encode.apply(value);
    }

    static <T> JsonNode list(List<T> values, Function<T, JsonNode> encode) {
        if (values == null) {
            return NullNode.instance;
        }
        ArrayNode out = NODES.arrayNode();
        for (T v : values) {
            out.add(v == null ? NullNode.instance : encode.apply(v));
        }
        return out;
    }

    static <T> JsonNode map(Map<String, T> values, Function<T, JsonNode> encode) {
        if (values == null) {
            return NullNode.instance;
        }
        ObjectNode out = NODES.objectNode();
        values.forEach((k, v) -> out.set(k, v == null ? NullNode.instance : encode.apply(v)));
        return out;
    }

    // -- query parameters: every value as a string, a list repeated

    static String query(Object value) {
        if (value instanceof MyleEnum e) {
            return e.value();
        }
        if (value instanceof OffsetDateTime t) {
            return DateTimeFormatter.ISO_OFFSET_DATE_TIME.format(t);
        }
        return String.valueOf(value);
    }

    static void query(Map<String, List<String>> into, String name, Object value) {
        if (value == null) {
            into.remove(name);
        } else if (value instanceof List<?> values) {
            List<String> out = new ArrayList<>();
            for (Object v : values) {
                if (v != null) {
                    out.add(query(v));
                }
            }
            if (out.isEmpty()) {
                into.remove(name);
            } else {
                into.put(name, List.copyOf(out));
            }
        } else {
            into.put(name, List.of(query(value)));
        }
    }

    /** Fails when a required member of a request was not given. */
    static void require(ObjectNode body, String owner, String... names) {
        for (String name : names) {
            if (!body.has(name)) {
                throw new IllegalStateException(owner + ": " + name + " is required");
            }
        }
    }
}

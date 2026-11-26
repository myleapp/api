// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleApiException.java: edit the template.
package fr.myleapp.myle;

import com.fasterxml.jackson.databind.JsonNode;
import com.fasterxml.jackson.databind.node.ObjectNode;
import java.net.http.HttpHeaders;
import java.time.Duration;
import java.util.Optional;

/**
 * An error answered by the Myle API.
 *
 * <p>Catch the class of a code ({@code ProductBarcodeDuplicateException}) or of a status ({@code ConflictException}),
 * or branch on {@link #code()}; the class of a code with a detail has a typed {@code context()}. Show
 * {@link #apiMessage()} to a person (French or English, from {@code acceptLanguage}): never parse it. Give
 * {@link #requestId()} to Myle's support.
 *
 * <pre>{@code
 * try {
 *     org.products().barcodes().create("product_…", ProductBarcodeCreateParams.builder()
 *         .value("3017620422003").format(BarcodeFormat.EAN_13).build());
 * } catch (ProductBarcodeDuplicateException e) {
 *     System.out.println("already there: " + e.context().value());
 * } catch (MyleApiException e) {
 *     System.out.println(e.status() + " " + e.code() + " " + e.apiMessage() + " " + e.requestId());
 * }
 * }</pre>
 */
public non-sealed class MyleApiException extends MyleException {
    private static final long serialVersionUID = 1L;

    /** What an error answer said: the generated classes are built from it. */
    record Data(
            int status,
            String code,
            ObjectNode context,
            String message,
            String requestId,
            HttpHeaders headers,
            JsonNode body,
            String rawBody,
            Duration retryAfter) {}

    private final transient Data data;

    MyleApiException(Data data) {
        super(data.code().isEmpty()
                ? data.status() + ": " + data.message()
                : data.status() + " " + data.code() + ": " + data.message());
        this.data = data;
    }

    /**
     * The HTTP status: 404, 409…
     *
     * @return the status
     */
    public int status() {
        return data.status();
    }

    /**
     * The error code, {@code <module>.<area>.<reason>}: {@code products.barcode.duplicate}. Stable: branch on it.
     *
     * @return the code, empty when the answer carried none
     */
    public String code() {
        return data.code();
    }

    /**
     * The detail of the error as received; the class of a code with a detail also has a typed {@code context()}.
     *
     * @return the context object, empty when the code has no detail
     */
    public ObjectNode rawContext() {
        return data.context().deepCopy();
    }

    /**
     * The human sentence ({@code error}), in French or English: never parse it.
     *
     * @return the sentence
     */
    public String apiMessage() {
        return data.message();
    }

    /**
     * The request's id in Myle's logs ({@code request_id}, also {@code Myle-Request-Id}): give it to support.
     *
     * @return the request id, or {@code null}
     */
    public String requestId() {
        return data.requestId();
    }

    /**
     * The headers of the answer.
     *
     * @return the headers
     */
    public HttpHeaders headers() {
        return data.headers();
    }

    /**
     * The body of the answer as JSON.
     *
     * @return the JSON body, or {@code null} when it was not JSON
     */
    public JsonNode body() {
        return data.body() == null ? null : data.body().deepCopy();
    }

    /**
     * The body of the answer as text.
     *
     * @return the body
     */
    public String rawBody() {
        return data.rawBody();
    }

    /**
     * {@code Retry-After}, when the API sent one (429, 503, 409 core.idempotency-key-in-use). A wait longer than a
     * minute is never waited for by the SDK: the error is thrown with it.
     *
     * @return how long to wait before trying again
     */
    public Optional<Duration> retryAfter() {
        return Optional.ofNullable(data.retryAfter());
    }

    Data data() {
        return data;
    }
}

// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/RequestOptions.java: edit the template.
package fr.myleapp.myle;

import java.time.Duration;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;

/**
 * The options of one call, the last argument of every method: what overrides the client's settings, and the
 * {@code If-Match} / {@code Idempotency-Key} of the operations that take them.
 *
 * <pre>{@code
 * Product product = products.get("product_…");
 * products.update(product.id(), ProductUpdateParams.builder().name("Foin de luzerne").build(),
 *     RequestOptions.builder().ifMatch(product).build());
 * }</pre>
 */
public final class RequestOptions {
    private static final RequestOptions NONE = new Builder().build();

    private final Duration timeout;
    private final Integer maxRetries;
    private final Map<String, String> extraHeaders;
    private final String acceptLanguage;
    private final String idempotencyKey;
    private final String ifMatch;

    private RequestOptions(Builder b) {
        this.timeout = b.timeout;
        this.maxRetries = b.maxRetries;
        this.extraHeaders = Collections.unmodifiableMap(new LinkedHashMap<>(b.extraHeaders));
        this.acceptLanguage = b.acceptLanguage;
        this.idempotencyKey = b.idempotencyKey;
        this.ifMatch = b.ifMatch;
    }

    /**
     * No option: the client's settings.
     *
     * @return the empty options
     */
    public static RequestOptions none() {
        return NONE;
    }

    /**
     * A builder of options.
     *
     * @return a new builder
     */
    public static Builder builder() {
        return new Builder();
    }

    /**
     * The timeout of each attempt, the client's when {@code null}.
     *
     * @return the timeout
     */
    public Duration timeout() {
        return timeout;
    }

    /**
     * How many times to retry, the client's when {@code null}.
     *
     * @return the retries
     */
    public Integer maxRetries() {
        return maxRetries;
    }

    /**
     * The headers added to this call.
     *
     * @return the headers
     */
    public Map<String, String> extraHeaders() {
        return extraHeaders;
    }

    /**
     * The language of the error message of this call, the client's when {@code null}.
     *
     * @return the language
     */
    public String acceptLanguage() {
        return acceptLanguage;
    }

    /**
     * The {@code Idempotency-Key} to send, generated when {@code null}.
     *
     * @return the key
     */
    public String idempotencyKey() {
        return idempotencyKey;
    }

    /**
     * The {@code If-Match} to send.
     *
     * @return the etag, or {@code null}
     */
    public String ifMatch() {
        return ifMatch;
    }

    /** Builds {@link RequestOptions}. */
    public static final class Builder {
        private Duration timeout;
        private Integer maxRetries;
        private final Map<String, String> extraHeaders = new LinkedHashMap<>();
        private String acceptLanguage;
        private String idempotencyKey;
        private String ifMatch;

        private Builder() {}

        /**
         * The timeout of each attempt of this call (connection, request and the whole answer); {@link Duration#ZERO}
         * for none.
         *
         * @param timeout the timeout
         * @return this builder
         */
        public Builder timeout(Duration timeout) {
            this.timeout = timeout;
            return this;
        }

        /**
         * How many times to retry this call (network errors, 429, 5xx when safe to repeat).
         *
         * @param maxRetries the retries, 0 for none
         * @return this builder
         */
        public Builder maxRetries(int maxRetries) {
            if (maxRetries < 0) {
                throw new IllegalArgumentException("maxRetries must be positive or 0");
            }
            this.maxRetries = maxRetries;
            return this;
        }

        /**
         * A header added to this call ({@code traceparent}…); it replaces one the SDK would send.
         *
         * @param name the header's name
         * @param value its value
         * @return this builder
         */
        public Builder header(String name, String value) {
            this.extraHeaders.put(name, value);
            return this;
        }

        /**
         * Headers added to this call.
         *
         * @param headers the headers
         * @return this builder
         */
        public Builder headers(Map<String, String> headers) {
            this.extraHeaders.putAll(headers);
            return this;
        }

        /**
         * The language of the error message of this call: {@code fr} or {@code en}.
         *
         * @param acceptLanguage the language
         * @return this builder
         */
        public Builder acceptLanguage(String acceptLanguage) {
            this.acceptLanguage = acceptLanguage;
            return this;
        }

        /**
         * The {@code Idempotency-Key} of a create or another operation that takes one (ignored by the others). One
         * is generated per call when not given, and reused by the call's retries.
         *
         * @param idempotencyKey your key: an order number, a UUID…
         * @return this builder
         */
        public Builder idempotencyKey(String idempotencyKey) {
            this.idempotencyKey = idempotencyKey;
            return this;
        }

        /**
         * The version you read, as its etag, for an update or a delete (ignored by the operations that take no
         * {@code If-Match}): if the resource changed since, the call throws {@code CorePreconditionFailedException}
         * (412) and changes nothing.
         *
         * @param etag the {@code ETag} you read ({@code "\"3\""})
         * @return this builder
         */
        public Builder ifMatch(String etag) {
            this.ifMatch = etag;
            return this;
        }

        /**
         * The version you read, as the resource a call returned (its {@link MyleObject#etag()}).
         *
         * @param resource the resource you read
         * @return this builder
         */
        public Builder ifMatch(MyleObject resource) {
            this.ifMatch = resource == null ? null : resource.etag();
            return this;
        }

        /**
         * The options.
         *
         * @return the options
         */
        public RequestOptions build() {
            return new RequestOptions(this);
        }
    }
}

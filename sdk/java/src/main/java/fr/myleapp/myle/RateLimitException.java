// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/RateLimitException.java: edit the template.
package fr.myleapp.myle;

/** 429: a rate limit of the API key is reached; already retried after {@code Retry-After} up to {@code maxRetries}. The classes of its error codes extend it. */
public class RateLimitException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    RateLimitException(Data data) {
        super(data);
    }
}

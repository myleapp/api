// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleException.java: edit the template.
package fr.myleapp.myle;

/**
 * Every error this SDK throws (unchecked).
 *
 * <pre>
 * MyleException                       a call that cannot be made (no API key, a malformed apiVersion…)
 * ├── MyleConnectionException         the request got no answer (network, DNS, TLS)
 * │   └── MyleTimeoutException        no answer within the timeout
 * └── MyleApiException                the API answered an error: status, code, context, request id
 *     ├── BadRequestException (400), AuthenticationException (401), PaymentRequiredException (402),
 *     │   PermissionDeniedException (403), NotFoundException (404), ConflictException (409),
 *     │   PreconditionFailedException (412), UnprocessableEntityException (422), RateLimitException (429)…
 *     │   └── one class per error code: CoreNotFoundException, ArticleBarcodeDuplicateException…
 *     └── InternalServerException (500), BadGatewayException (502), ServiceUnavailableException (503)
 * </pre>
 */
public sealed class MyleException extends RuntimeException permits MyleApiException, MyleConnectionException {
    private static final long serialVersionUID = 1L;

    /**
     * An error of the SDK itself.
     *
     * @param message what went wrong
     */
    public MyleException(String message) {
        super(message);
    }

    /**
     * An error of the SDK itself, caused by another.
     *
     * @param message what went wrong
     * @param cause the error behind it
     */
    public MyleException(String message, Throwable cause) {
        super(message, cause);
    }
}

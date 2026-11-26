// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/DeprecationNotice.java: edit the template.
package fr.myleapp.myle;

/**
 * What {@code onDeprecation} receives when an operation is answered with an older behavior: time to move
 * {@code apiVersion}.
 *
 * @param operationId the operation: {@code getMe}
 * @param method the HTTP method
 * @param path the path template: {@code /organizations/{id}/products}
 * @param apiVersion the {@code Myle-API-Version} the client sent
 * @param deprecation the {@code Deprecation} header (RFC 9745, {@code @<unix seconds>}), or {@code null}
 * @param sunset the {@code Sunset} header (RFC 8594): when the behavior stops being served, or {@code null}
 * @param link the changelog page of the change ({@code Link: <…>; rel="deprecation"}), or {@code null}
 */
public record DeprecationNotice(
        String operationId,
        String method,
        String path,
        String apiVersion,
        String deprecation,
        String sunset,
        String link) {}

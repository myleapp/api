// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/ResponseInfo.java: edit the template.
package fr.myleapp.myle;

import java.net.http.HttpHeaders;

/**
 * What the HTTP response of a call said, besides its body.
 *
 * @param status the HTTP status
 * @param headers the response headers
 * @param requestId {@code Myle-Request-Id}: the request's id in Myle's logs, or {@code null}
 * @param idempotentReplayed {@code Myle-Idempotent-Replayed: true}: the answer replays an earlier call with the same
 *     idempotency key
 */
public record ResponseInfo(int status, HttpHeaders headers, String requestId, boolean idempotentReplayed) {}

// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleConnectionException.java: edit the template.
package fr.myleapp.myle;

/** The request got no answer: the network, DNS or TLS failed. Retried when the call is safe to repeat. */
public sealed class MyleConnectionException extends MyleException permits MyleTimeoutException {
    private static final long serialVersionUID = 1L;

    /**
     * A request that got no answer.
     *
     * @param message what failed
     * @param cause the I/O error behind it
     */
    public MyleConnectionException(String message, Throwable cause) {
        super(message, cause);
    }
}

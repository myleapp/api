// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MyleTimeoutException.java: edit the template.
package fr.myleapp.myle;

/** No answer arrived within the {@code timeout} of the client or of the call. */
public final class MyleTimeoutException extends MyleConnectionException {
    private static final long serialVersionUID = 1L;

    /**
     * A request that timed out.
     *
     * @param message what timed out
     * @param cause the timeout behind it
     */
    public MyleTimeoutException(String message, Throwable cause) {
        super(message, cause);
    }
}

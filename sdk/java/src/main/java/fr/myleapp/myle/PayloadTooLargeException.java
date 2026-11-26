// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/PayloadTooLargeException.java: edit the template.
package fr.myleapp.myle;

/** 413: the body is too large. The classes of its error codes extend it. */
public class PayloadTooLargeException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    PayloadTooLargeException(Data data) {
        super(data);
    }
}

// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/PaymentRequiredException.java: edit the template.
package fr.myleapp.myle;

/** 402: the organization's plan lacks a module, a subscription or room under a limit. The classes of its error codes extend it. */
public class PaymentRequiredException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    PaymentRequiredException(Data data) {
        super(data);
    }
}

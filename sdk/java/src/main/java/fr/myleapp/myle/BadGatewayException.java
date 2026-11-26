// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/BadGatewayException.java: edit the template.
package fr.myleapp.myle;

/** 502: a service the API relies on refused (the e-invoicing platform, Stripe…). The classes of its error codes extend it. */
public class BadGatewayException extends InternalServerException {
    private static final long serialVersionUID = 1L;

    BadGatewayException(Data data) {
        super(data);
    }
}

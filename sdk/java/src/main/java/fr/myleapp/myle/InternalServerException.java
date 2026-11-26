// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/InternalServerException.java: edit the template.
package fr.myleapp.myle;

/** 500 and any other 5xx: the API failed; already retried when the call is safe to repeat. The classes of its error codes extend it. */
public class InternalServerException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    InternalServerException(Data data) {
        super(data);
    }
}

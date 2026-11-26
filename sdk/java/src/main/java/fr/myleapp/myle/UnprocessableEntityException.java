// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/UnprocessableEntityException.java: edit the template.
package fr.myleapp.myle;

/** 422: fields of the request are invalid, or an idempotency key was reused with another body. The classes of its error codes extend it. */
public class UnprocessableEntityException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    UnprocessableEntityException(Data data) {
        super(data);
    }
}

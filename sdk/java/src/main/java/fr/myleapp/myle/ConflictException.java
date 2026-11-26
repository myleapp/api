// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/ConflictException.java: edit the template.
package fr.myleapp.myle;

/** 409: the request conflicts with the current state (a number taken, a request still running…). The classes of its error codes extend it. */
public class ConflictException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    ConflictException(Data data) {
        super(data);
    }
}

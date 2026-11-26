// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/BadRequestException.java: edit the template.
package fr.myleapp.myle;

/** 400: the request cannot be read (unreadable JSON, malformed parameter). The classes of its error codes extend it. */
public class BadRequestException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    BadRequestException(Data data) {
        super(data);
    }
}

// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/NotFoundException.java: edit the template.
package fr.myleapp.myle;

/** 404: what the path names does not exist, or the caller cannot see it. The classes of its error codes extend it. */
public class NotFoundException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    NotFoundException(Data data) {
        super(data);
    }
}

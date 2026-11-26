// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/NotAcceptableException.java: edit the template.
package fr.myleapp.myle;

/** 406: no representation for the {@code Accept} sent. The classes of its error codes extend it. */
public class NotAcceptableException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    NotAcceptableException(Data data) {
        super(data);
    }
}

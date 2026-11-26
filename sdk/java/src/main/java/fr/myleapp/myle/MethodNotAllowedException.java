// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/MethodNotAllowedException.java: edit the template.
package fr.myleapp.myle;

/** 405: the path does not accept this method. The classes of its error codes extend it. */
public class MethodNotAllowedException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    MethodNotAllowedException(Data data) {
        super(data);
    }
}

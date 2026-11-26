// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/UnsupportedMediaTypeException.java: edit the template.
package fr.myleapp.myle;

/** 415: the body's media type is not accepted. The classes of its error codes extend it. */
public class UnsupportedMediaTypeException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    UnsupportedMediaTypeException(Data data) {
        super(data);
    }
}

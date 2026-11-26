// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/ServiceUnavailableException.java: edit the template.
package fr.myleapp.myle;

/** 503: the API or a service it relies on is unavailable. The classes of its error codes extend it. */
public class ServiceUnavailableException extends InternalServerException {
    private static final long serialVersionUID = 1L;

    ServiceUnavailableException(Data data) {
        super(data);
    }
}

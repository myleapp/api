// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/AuthenticationException.java: edit the template.
package fr.myleapp.myle;

/** 401: no credential, or one that is invalid, expired or revoked. The classes of its error codes extend it. */
public class AuthenticationException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    AuthenticationException(Data data) {
        super(data);
    }
}

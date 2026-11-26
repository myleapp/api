// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/PermissionDeniedException.java: edit the template.
package fr.myleapp.myle;

/** 403: the caller may not do this (a right, a session-only operation…). The classes of its error codes extend it. */
public class PermissionDeniedException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    PermissionDeniedException(Data data) {
        super(data);
    }
}

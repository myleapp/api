// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/PreconditionFailedException.java: edit the template.
package fr.myleapp.myle;

/** 412: the {@code ifMatch} sent is stale: read the resource again, then retry with its new etag. The classes of its error codes extend it. */
public class PreconditionFailedException extends MyleApiException {
    private static final long serialVersionUID = 1L;

    PreconditionFailedException(Data data) {
        super(data);
    }
}

// Copied by sdk/generator from sdk/generator/templates/java/src/main/java/fr/myleapp/myle/StatusExceptions.java: edit the template.
package fr.myleapp.myle;

/** The class of an error answer whose code this SDK does not know: its status's, else {@link MyleApiException}. */
final class StatusExceptions {
    private StatusExceptions() {}

    static MyleApiException of(MyleApiException.Data data) {
        return switch (data.status()) {
            case 400 -> new BadRequestException(data);
            case 401 -> new AuthenticationException(data);
            case 402 -> new PaymentRequiredException(data);
            case 403 -> new PermissionDeniedException(data);
            case 404 -> new NotFoundException(data);
            case 405 -> new MethodNotAllowedException(data);
            case 406 -> new NotAcceptableException(data);
            case 409 -> new ConflictException(data);
            case 412 -> new PreconditionFailedException(data);
            case 413 -> new PayloadTooLargeException(data);
            case 415 -> new UnsupportedMediaTypeException(data);
            case 422 -> new UnprocessableEntityException(data);
            case 429 -> new RateLimitException(data);
            case 500 -> new InternalServerException(data);
            case 502 -> new BadGatewayException(data);
            case 503 -> new ServiceUnavailableException(data);
            default -> data.status() >= 500 ? new InternalServerException(data) : new MyleApiException(data);
        };
    }

    /** The status class of a status, for the tests and the catalogue: {@code null} when none. */
    static Class<? extends MyleApiException> classOf(int status) {
        return switch (status) {
            case 400 -> BadRequestException.class;
            case 401 -> AuthenticationException.class;
            case 402 -> PaymentRequiredException.class;
            case 403 -> PermissionDeniedException.class;
            case 404 -> NotFoundException.class;
            case 405 -> MethodNotAllowedException.class;
            case 406 -> NotAcceptableException.class;
            case 409 -> ConflictException.class;
            case 412 -> PreconditionFailedException.class;
            case 413 -> PayloadTooLargeException.class;
            case 415 -> UnsupportedMediaTypeException.class;
            case 422 -> UnprocessableEntityException.class;
            case 429 -> RateLimitException.class;
            case 500 -> InternalServerException.class;
            case 502 -> BadGatewayException.class;
            case 503 -> ServiceUnavailableException.class;
            default -> null;
        };
    }
}

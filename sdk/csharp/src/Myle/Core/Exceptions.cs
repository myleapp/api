// Copied by sdk/generator from sdk/generator/templates/csharp/Core/Exceptions.cs: edit the template.

#nullable enable

using System;
using System.Text.Json;
using System.Text.Json.Serialization.Metadata;

namespace Myle;

// The exceptions every call can throw. The classes of the error codes (ArticleBarcodeDuplicateException…) are
// generated in Exceptions.cs and extend the class of their HTTP status here.
//
// MyleException
// ├── MyleConnectionException            the request got no answer (network, DNS, TLS, a body cut short)
// │   └── MyleTimeoutException           no answer within Timeout
// └── MyleApiException                   the API answered an error: Status, Code, Context, Message, RequestId
//     ├── BadRequestException (400), AuthenticationException (401), PaymentRequiredException (402),
//     │   PermissionDeniedException (403), NotFoundException (404), ConflictException (409),
//     │   PreconditionFailedException (412), UnprocessableEntityException (422), RateLimitException (429)…
//     │   └── one class per error code: CoreNotFoundException, ArticleBarcodeDuplicateException…
//     └── InternalServerErrorException (500 and any other 5xx)
//         └── BadGatewayException (502), ServiceUnavailableException (503)

/// <summary>Every exception this SDK throws (a canceled call throws <see cref="OperationCanceledException"/> as usual).</summary>
public class MyleException : Exception
{
    /// <summary>An exception with this message.</summary>
    public MyleException(string message) : base(message) { }

    /// <summary>An exception with this message and cause.</summary>
    public MyleException(string message, Exception? innerException) : base(message, innerException) { }
}

/// <summary>The request got no answer: the network, DNS or TLS failed, or the body was cut short. Retried automatically when the call is safe to repeat.</summary>
public class MyleConnectionException : MyleException
{
    /// <summary>An exception with this message and cause.</summary>
    public MyleConnectionException(string message, Exception? innerException = null) : base(message, innerException) { }
}

/// <summary>No answer arrived within the <c>Timeout</c> of the client or of the call.</summary>
public class MyleTimeoutException : MyleConnectionException
{
    /// <summary>An exception with this message and cause.</summary>
    public MyleTimeoutException(string message, Exception? innerException = null) : base(message, innerException) { }
}

/// <summary>An error answer of the Myle API (<c>{code, context, error, request_id}</c>) with its HTTP response: what every <see cref="MyleApiException"/> is built from.</summary>
public sealed class MyleApiErrorDetails
{
    /// <summary>The HTTP status.</summary>
    public required int Status { get; init; }

    /// <summary>The error code (<c>code</c>); empty when the body carried none.</summary>
    public required string Code { get; init; }

    /// <summary>The <c>context</c> object, as received (an empty object when absent).</summary>
    public required JsonElement Context { get; init; }

    /// <summary>The <c>error</c> sentence.</summary>
    public required string Message { get; init; }

    /// <summary>The request's id (<c>request_id</c>, else the <c>Myle-Request-Id</c> header).</summary>
    public string? RequestId { get; init; }

    /// <summary>The response's headers.</summary>
    public required ResponseHeaders Headers { get; init; }

    /// <summary>The response's body, as received.</summary>
    public string Body { get; init; } = "";

    /// <summary><c>Retry-After</c>, when the API sent one.</summary>
    public TimeSpan? RetryAfter { get; init; }
}

/// <summary>
/// An error answered by the Myle API. Catch the code's class (<c>ArticleBarcodeDuplicateException</c>) or its status's
/// (<see cref="ConflictException"/>), or branch on <see cref="Code"/>; read <c>Context</c>, typed on a code's class;
/// show <see cref="Exception.Message"/> to a person (French or English, from <c>AcceptLanguage</c>), never parse it.
/// Give <see cref="RequestId"/> to Myle's support.
/// </summary>
/// <example>
/// <code>
/// try
/// {
///     await org.Articles.Barcodes.CreateAsync("article_…", new ArticleBarcodeCreateParams { Value = "3017620422003", Format = BarcodeFormat.Ean13 });
/// }
/// catch (ArticleBarcodeDuplicateException e)
/// {
///     Console.WriteLine($"already there: {e.Context.Value}");
/// }
/// catch (MyleApiException e)
/// {
///     Console.WriteLine($"{e.Status} {e.Code} {e.Message} {e.RequestId}");
/// }
/// </code>
/// </example>
public class MyleApiException : MyleException
{
    /// <summary>An exception from an error answer.</summary>
    public MyleApiException(MyleApiErrorDetails details) : base(Require(details).Message)
    {
        Status = details.Status;
        Code = details.Code;
        Context = details.Context;
        RequestId = details.RequestId;
        Headers = details.Headers;
        Body = details.Body;
        RetryAfter = details.RetryAfter;
    }

    /// <summary>The HTTP status: 404, 409…</summary>
    public int Status { get; }

    /// <summary>The error code, <c>&lt;module&gt;.&lt;area&gt;.&lt;reason&gt;</c>: <c>articles.barcode.duplicate</c>. Stable: branch on it.</summary>
    public string Code { get; }

    /// <summary>The detail of the error as received (<c>{}</c> when it has none); a code's class also offers it typed.</summary>
    public JsonElement Context { get; }

    /// <summary>The request's id in Myle's logs (<c>request_id</c>, also the <c>Myle-Request-Id</c> header): give it to support.</summary>
    public string? RequestId { get; }

    /// <summary>The response's headers.</summary>
    public ResponseHeaders Headers { get; }

    /// <summary>The response's body, as received.</summary>
    public string Body { get; }

    /// <summary><c>Retry-After</c>, when the API sent one (429, 503, 409 <c>core.idempotency-key-in-use</c>).</summary>
    public TimeSpan? RetryAfter { get; }

    /// <summary>The context read as <typeparamref name="T"/>; a context that does not fit gives an empty one.</summary>
    protected static T ReadContext<T>(JsonElement context, JsonTypeInfo<T> type) where T : new()
    {
        ArgumentNullException.ThrowIfNull(type);
        if (context.ValueKind != JsonValueKind.Object) return new T();
        try
        {
            return context.Deserialize(type) ?? new T();
        }
        catch (JsonException)
        {
            return new T();
        }
    }

    private static MyleApiErrorDetails Require(MyleApiErrorDetails details)
    {
        ArgumentNullException.ThrowIfNull(details);
        return details;
    }
}

/// <summary>400: the request cannot be read (unreadable JSON, malformed parameter).</summary>
public class BadRequestException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public BadRequestException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>401: no credential, or one that is invalid, expired or revoked.</summary>
public class AuthenticationException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public AuthenticationException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>402: the organization's plan lacks a module, a subscription or room under a limit.</summary>
public class PaymentRequiredException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public PaymentRequiredException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>403: the caller may not do this (a right, a session-only operation…).</summary>
public class PermissionDeniedException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public PermissionDeniedException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>404: what the path names does not exist, or the caller cannot see it.</summary>
public class NotFoundException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public NotFoundException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>405: the path does not accept this method.</summary>
public class MethodNotAllowedException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public MethodNotAllowedException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>406: no representation for the <c>Accept</c> sent.</summary>
public class NotAcceptableException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public NotAcceptableException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>409: the request conflicts with the current state (a number taken, a request still running…).</summary>
public class ConflictException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public ConflictException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>412: the <c>IfMatch</c> sent is stale: read the resource again, then retry with its new <c>ETag</c>.</summary>
public class PreconditionFailedException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public PreconditionFailedException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>413: the body is too large.</summary>
public class PayloadTooLargeException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public PayloadTooLargeException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>415: the body's media type is not accepted.</summary>
public class UnsupportedMediaTypeException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public UnsupportedMediaTypeException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>422: fields of the request are invalid, or an idempotency key was reused with another body.</summary>
public class UnprocessableEntityException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public UnprocessableEntityException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>429: a rate limit of the API key is reached; already retried after <c>Retry-After</c> up to <c>MaxRetries</c>.</summary>
public class RateLimitException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public RateLimitException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>500 and any other 5xx: the API failed; already retried up to <c>MaxRetries</c> when the call is safe to repeat.</summary>
public class InternalServerErrorException : MyleApiException
{
    /// <summary>An exception from an error answer.</summary>
    public InternalServerErrorException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>502: a service the API relies on refused (the e-invoicing platform, Stripe…).</summary>
public class BadGatewayException : InternalServerErrorException
{
    /// <summary>An exception from an error answer.</summary>
    public BadGatewayException(MyleApiErrorDetails details) : base(details) { }
}

/// <summary>503: the API or a service it relies on is unavailable.</summary>
public class ServiceUnavailableException : InternalServerErrorException
{
    /// <summary>An exception from an error answer.</summary>
    public ServiceUnavailableException(MyleApiErrorDetails details) : base(details) { }
}

internal static class StatusExceptions
{
    /// <summary>The exception of an error answer whose code this SDK does not know: its status's class, else <see cref="MyleApiException"/>.</summary>
    public static MyleApiException For(MyleApiErrorDetails details) => details.Status switch
    {
        400 => new BadRequestException(details),
        401 => new AuthenticationException(details),
        402 => new PaymentRequiredException(details),
        403 => new PermissionDeniedException(details),
        404 => new NotFoundException(details),
        405 => new MethodNotAllowedException(details),
        406 => new NotAcceptableException(details),
        409 => new ConflictException(details),
        412 => new PreconditionFailedException(details),
        413 => new PayloadTooLargeException(details),
        415 => new UnsupportedMediaTypeException(details),
        422 => new UnprocessableEntityException(details),
        429 => new RateLimitException(details),
        502 => new BadGatewayException(details),
        503 => new ServiceUnavailableException(details),
        >= 500 => new InternalServerErrorException(details),
        _ => new MyleApiException(details),
    };
}

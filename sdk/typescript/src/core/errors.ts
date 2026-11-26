// Copied by sdk/generator from sdk/generator/templates/typescript/src/core/errors.ts: edit the template.

/**
 * The errors every call can throw. The classes of the error codes (`ProductBarcodeDuplicateError`…) are generated
 * in `../errors.ts` and extend the class of their HTTP status here.
 *
 * ```
 * MyleError
 * ├── MyleConnectionError            the request did not get an answer (network, DNS, TLS)
 * │   └── MyleTimeoutError           no answer within `timeout`
 * └── MyleApiError                   the API answered an error: status, code, context, message, requestId
 *     ├── BadRequestError (400), AuthenticationError (401), PaymentRequiredError (402),
 *     │   PermissionDeniedError (403), NotFoundError (404), ConflictError (409),
 *     │   PreconditionFailedError (412), UnprocessableEntityError (422), RateLimitError (429)…
 *     │   └── one class per error code: CoreNotFoundError, ProductBarcodeDuplicateError…
 *     └── InternalServerError (500), BadGatewayError (502), ServiceUnavailableError (503)
 * ```
 */

/** Every error this SDK throws. */
export class MyleError extends Error {
  constructor(message: string, options?: { cause?: unknown }) {
    super(message, options);
    this.name = new.target.name;
  }
}

/** The request got no answer: the network, DNS or TLS failed. Retried automatically when the call is safe to repeat. */
export class MyleConnectionError extends MyleError {}

/** No answer arrived within the `timeout` of the client or of the call. */
export class MyleTimeoutError extends MyleConnectionError {}

/** The members of an error answer of the Myle API (`{code, context, error, request_id}`) and of its HTTP response. */
export interface MyleApiErrorInit<Code extends string, Context extends object> {
  status: number;
  code: Code;
  context: Context;
  message: string;
  requestId: string | null;
  headers: Headers;
  body: unknown;
  retryAfter: number | null;
}

/**
 * An error answered by the Myle API. Branch on `code` (or catch the code's class), read `context` with that code's
 * type, show `message` to a person (French or English, from `acceptLanguage`): never parse it. Give `requestId` to
 * Myle's support.
 *
 * @example
 * ```ts
 * try {
 *   await org.products.barcodes.create('product_…', { value: '3017620422003', format: 'EAN_13' });
 * } catch (e) {
 *   if (e instanceof ProductBarcodeDuplicateError) console.log(`already there: ${e.context.value}`);
 *   else if (e instanceof MyleApiError) console.log(e.status, e.code, e.message, e.requestId);
 *   else throw e;
 * }
 * ```
 */
export class MyleApiError<Code extends string = string, Context extends object = Record<string, unknown>> extends MyleError {
  /** The HTTP status: 404, 409… */
  readonly status: number;
  /** The error code, `<module>.<area>.<reason>`: `products.barcode.duplicate`. Stable: branch on it. */
  readonly code: Code;
  /** The detail of the error, whose shape the code fixes (`{}` when it has none). */
  readonly context: Context;
  /** The request's id in Myle's logs (`request_id`, also the `Myle-Request-Id` header): give it to support. */
  readonly requestId: string | null;
  /** The response's headers. */
  readonly headers: Headers;
  /** The response's body, as received. */
  readonly body: unknown;
  /** `Retry-After`, in seconds, when the API sent one (429, 503, 409 core.idempotency-key-in-use). */
  readonly retryAfter: number | null;

  constructor(init: MyleApiErrorInit<Code, Context>) {
    super(init.message);
    this.status = init.status;
    this.code = init.code;
    this.context = init.context;
    this.requestId = init.requestId;
    this.headers = init.headers;
    this.body = init.body;
    this.retryAfter = init.retryAfter;
  }
}

/** 400: the request cannot be read (unreadable JSON, malformed parameter). */
export class BadRequestError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 401: no credential, or one that is invalid, expired or revoked. */
export class AuthenticationError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 402: the organization's plan lacks a module, a subscription or room under a limit. */
export class PaymentRequiredError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 403: the caller may not do this (a right, a session-only operation…). */
export class PermissionDeniedError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 404: what the path names does not exist, or the caller cannot see it. */
export class NotFoundError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 405: the path does not accept this method. */
export class MethodNotAllowedError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 406: no representation for the `Accept` sent. */
export class NotAcceptableError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 409: the request conflicts with the current state (a number taken, a request still running…). */
export class ConflictError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 412: the `ifMatch` sent is stale: read the resource again, then retry with its new `etag`. */
export class PreconditionFailedError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 413: the body is too large. */
export class PayloadTooLargeError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 415: the body's media type is not accepted. */
export class UnsupportedMediaTypeError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 422: fields of the request are invalid, or an idempotency key was reused with another body. */
export class UnprocessableEntityError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 429: a rate limit of the API key is reached; already retried after `Retry-After` up to `maxRetries`. */
export class RateLimitError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 500 and any other 5xx: the API failed; already retried up to `maxRetries` when the call is safe to repeat. */
export class InternalServerError<C extends string = string, X extends object = Record<string, unknown>> extends MyleApiError<C, X> {}
/** 502: a service the API relies on refused (the e-invoicing platform, Stripe…). */
export class BadGatewayError<C extends string = string, X extends object = Record<string, unknown>> extends InternalServerError<C, X> {}
/** 503: the API or a service it relies on is unavailable. */
export class ServiceUnavailableError<C extends string = string, X extends object = Record<string, unknown>> extends InternalServerError<C, X> {}

// `any`: each code's class narrows its init to its own code and context, which a registry cannot name.
// eslint-disable-next-line @typescript-eslint/no-explicit-any
type ErrorClass = new (init: MyleApiErrorInit<any, any>) => MyleApiError<string, object>;

const STATUS_CLASSES: Record<number, ErrorClass> = {
  400: BadRequestError,
  401: AuthenticationError,
  402: PaymentRequiredError,
  403: PermissionDeniedError,
  404: NotFoundError,
  405: MethodNotAllowedError,
  406: NotAcceptableError,
  409: ConflictError,
  412: PreconditionFailedError,
  413: PayloadTooLargeError,
  415: UnsupportedMediaTypeError,
  422: UnprocessableEntityError,
  429: RateLimitError,
  500: InternalServerError,
  502: BadGatewayError,
  503: ServiceUnavailableError,
};

/** The class of an error answer: its code's class when the SDK knows the code, else its status's, else `MyleApiError`. */
export function errorClassFor(status: number, code: string, byCode: Readonly<Record<string, ErrorClass>>): ErrorClass {
  return byCode[code] ?? STATUS_CLASSES[status] ?? (status >= 500 ? InternalServerError : MyleApiError);
}

export type { ErrorClass };

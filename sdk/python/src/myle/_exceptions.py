# Copied by sdk/generator from sdk/generator/templates/python/myle/_exceptions.py: edit the template.
"""The errors every call can raise. The classes of the error codes (``ArticleBarcodeDuplicateError``…) are generated
in ``myle.errors`` and extend the class of their HTTP status here::

    MyleError
    ├── MyleConnectionError            the request got no answer (network, DNS, TLS)
    │   └── MyleTimeoutError           no answer within ``timeout``
    └── MyleApiError                   the API answered an error: status, code, context, message, request_id
        ├── BadRequestError (400), AuthenticationError (401), PaymentRequiredError (402),
        │   PermissionDeniedError (403), NotFoundError (404), ConflictError (409),
        │   PreconditionFailedError (412), UnprocessableEntityError (422), RateLimitError (429)…
        │   └── one class per error code: CoreNotFoundError, ArticleBarcodeDuplicateError…
        └── InternalServerError (500), BadGatewayError (502), ServiceUnavailableError (503)
"""

from __future__ import annotations

from typing import Any, ClassVar

import httpx


class MyleError(Exception):
    """Every error this SDK raises."""


class MyleConnectionError(MyleError):
    """The request got no answer: the network, DNS or TLS failed. Retried when the call is safe to repeat."""


class MyleTimeoutError(MyleConnectionError):
    """No answer arrived within the ``timeout`` of the client or of the call."""


class MyleApiError(MyleError):
    """An error answered by the Myle API.

    Branch on ``code`` (or catch the code's class), read ``context`` with that code's type, show ``message`` to a
    person (French or English, from ``accept_language``): never parse it. Give ``request_id`` to Myle's support.

    Example:
        ```python
        try:
            org.articles.barcodes.create("article_…", value="3017620422003", format="EAN_13")
        except ArticleBarcodeDuplicateError as e:
            print("already there:", e.context.value)
        except MyleApiError as e:
            print(e.status, e.code, e.message, e.request_id)
        ```
    """

    CODE: ClassVar[str | None] = None
    STATUS: ClassVar[int | None] = None
    _context_type: ClassVar[Any] = None

    status: int
    """The HTTP status: 404, 409…"""
    code: str
    """The error code, ``<module>.<area>.<reason>``: ``articles.barcode.duplicate``. Stable: branch on it."""
    context: Any
    """The detail of the error, typed by the code (a dict for a code this SDK does not know)."""
    raw_context: dict[str, Any]
    """The context as received."""
    message: str
    """The human sentence (``error``), in French or English: never parse it."""
    request_id: str | None
    """The request's id in Myle's logs (``request_id``, also ``Myle-Request-Id``): give it to support."""
    headers: httpx.Headers
    body: object
    retry_after: float | None
    """``Retry-After``, in seconds, when the API sent one (429, 503, 409 core.idempotency-key-in-use)."""

    def __init__(
        self,
        *,
        status: int,
        code: str,
        context: dict[str, Any],
        message: str,
        request_id: str | None,
        headers: httpx.Headers,
        body: object,
        retry_after: float | None,
    ) -> None:
        super().__init__(message)
        self.status = status
        self.code = code
        self.raw_context = context
        context_type = type(self)._context_type
        self.context = context_type.from_dict(context) if context_type is not None else context
        self.message = message
        self.request_id = request_id
        self.headers = headers
        self.body = body
        self.retry_after = retry_after

    def __str__(self) -> str:
        return f"{self.status} {self.code}: {self.message}" if self.code else f"{self.status}: {self.message}"


class BadRequestError(MyleApiError):
    """400: the request cannot be read (unreadable JSON, malformed parameter)."""


class AuthenticationError(MyleApiError):
    """401: no credential, or one that is invalid, expired or revoked."""


class PaymentRequiredError(MyleApiError):
    """402: the organization's plan lacks a module, a subscription or room under a limit."""


class PermissionDeniedError(MyleApiError):
    """403: the caller may not do this (a right, a session-only operation…)."""


class NotFoundError(MyleApiError):
    """404: what the path names does not exist, or the caller cannot see it."""


class MethodNotAllowedError(MyleApiError):
    """405: the path does not accept this method."""


class NotAcceptableError(MyleApiError):
    """406: no representation for the ``Accept`` sent."""


class ConflictError(MyleApiError):
    """409: the request conflicts with the current state (a number taken, a request still running…)."""


class PreconditionFailedError(MyleApiError):
    """412: the ``if_match`` sent is stale: read the resource again, then retry with its new ``etag``."""


class PayloadTooLargeError(MyleApiError):
    """413: the body is too large."""


class UnsupportedMediaTypeError(MyleApiError):
    """415: the body's media type is not accepted."""


class UnprocessableEntityError(MyleApiError):
    """422: fields of the request are invalid, or an idempotency key was reused with another body."""


class RateLimitError(MyleApiError):
    """429: a rate limit of the API key is reached; already retried after ``Retry-After`` up to ``max_retries``."""


class InternalServerError(MyleApiError):
    """500 and any other 5xx: the API failed; already retried when the call is safe to repeat."""


class BadGatewayError(InternalServerError):
    """502: a service the API relies on refused (the e-invoicing platform, Stripe…)."""


class ServiceUnavailableError(InternalServerError):
    """503: the API or a service it relies on is unavailable."""


STATUS_CLASSES: dict[int, type[MyleApiError]] = {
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
}


def error_class_for(status: int, code: str, by_code: dict[str, type[MyleApiError]]) -> type[MyleApiError]:
    """The class of an error answer: its code's when the SDK knows the code, else its status's, else MyleApiError."""
    known = by_code.get(code)
    if known is not None:
        return known
    if status in STATUS_CLASSES:
        return STATUS_CLASSES[status]
    return InternalServerError if status >= 500 else MyleApiError

# Copied by sdk/generator from sdk/generator/templates/python/myle/_core.py: edit the template.
"""The HTTP layer every resource calls, sync and async: authentication, ``Myle-API-Version``, ``Myle-Client``,
``Idempotency-Key``, ``If-Match``, retries with backoff (honoring ``Retry-After``), timeouts, error answers raised as
typed errors, the one-time ``Deprecation`` / ``Sunset`` notice, and the list paginators. On ``httpx``.
"""

from __future__ import annotations

import asyncio
import email.utils
import json
import os
import random
import re
import time
import urllib.parse
import uuid
import warnings
from collections.abc import AsyncIterator, Awaitable, Callable, Iterator, Mapping, Sequence
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Generic, Literal, TypedDict, TypeVar

import httpx

from ._exceptions import (
    MyleApiError,
    MyleConnectionError,
    MyleError,
    MyleTimeoutError,
    error_class_for,
)

T = TypeVar("T")

DEFAULT_BASE_URL = "https://api.myleapp.fr"
DEFAULT_TIMEOUT = 60.0
DEFAULT_MAX_RETRIES = 2
MAX_RETRY_AFTER_SECONDS = 60.0
"""A ``Retry-After`` longer than this is not waited for: the error is raised, with its ``retry_after``."""


class NotGiven:
    """The default of an optional parameter: left out of the request. ``None`` is sent as ``null`` (it clears)."""

    _instance: NotGiven | None = None

    def __new__(cls) -> NotGiven:
        if cls._instance is None:
            cls._instance = super().__new__(cls)
        return cls._instance

    def __bool__(self) -> Literal[False]:
        return False

    def __repr__(self) -> str:
        return "NOT_GIVEN"


NOT_GIVEN = NotGiven()


class RequestOptions(TypedDict, total=False):
    """The options every call takes, as keyword arguments."""

    timeout: float
    """The httpx timeout of an attempt, in seconds: for each phase (connect, each read, write); the client's by default."""
    max_retries: int
    """How many times to retry; the client's by default."""
    extra_headers: Mapping[str, str]
    """More headers for this call (``traceparent``…)."""
    accept_language: str
    """The language of the error message of this call: ``fr`` or ``en``."""


@dataclass(frozen=True)
class ResponseInfo:
    """What the HTTP response of a call said, besides its body."""

    status: int
    headers: httpx.Headers
    request_id: str | None
    """``Myle-Request-Id``: the request's id in Myle's logs."""
    idempotent_replayed: bool
    """``Myle-Idempotent-Replayed: true``: the answer replays an earlier call with the same idempotency key."""


@dataclass(frozen=True)
class DeprecationNotice:
    """What ``on_deprecation`` receives when an operation is answered with an older behavior."""

    operation_id: str
    method: str
    path: str
    """The path template: ``/organizations/{id}/articles``."""
    api_version: str
    """The ``Myle-API-Version`` the client sent."""
    deprecation: str | None
    """The ``Deprecation`` header (RFC 9745, ``@<unix seconds>``)."""
    sunset: str | None
    """The ``Sunset`` header (RFC 8594): when the behavior stops being served, if set."""
    link: str | None
    """The changelog page of the change (``Link: <…>; rel="deprecation"``)."""


@dataclass(frozen=True)
class FileDownload:
    """A file a call answered (``invoices.download_pdf``): its bytes, its name and its media type, never parsed.

    Example::

        pdf = myle.organization("organization_…").invoices.download_pdf("invoice_…")
        pdf.save(pdf.filename or "invoice.pdf")
    """

    content: bytes
    """The file's bytes."""
    filename: str | None
    """Its name, from ``Content-Disposition`` (``F-2026-0001.pdf``); None when the API sent none."""
    content_type: str
    """Its media type, from ``Content-Type`` (``application/pdf``)."""
    last_response: ResponseInfo
    """The HTTP response it came in."""

    def save(self, path: str | os.PathLike[str]) -> Path:
        """Writes the bytes to ``path`` (replacing the file) and answers the path."""
        target = Path(path)
        target.write_bytes(self.content)
        return target


def filename_of(header: str | None) -> str | None:
    """The file name of a ``Content-Disposition`` header (RFC 6266): ``filename*=UTF-8''…`` when sent, else
    ``filename``; only the last path segment is kept, so it never names another directory."""
    if header is None:
        return None
    name: str | None = None
    extended = re.search(r"filename\*\s*=\s*([^']*)'[^']*'([^;]+)", header, re.I)
    if extended:
        try:
            name = urllib.parse.unquote(extended.group(2).strip(), encoding=extended.group(1) or "utf-8", errors="strict")
        except (LookupError, UnicodeDecodeError):
            name = None
    if name is None:
        plain = re.search(r'filename\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^;]+))', header, re.I)
        if plain:
            name = re.sub(r"\\(.)", r"\1", plain.group(1)) if plain.group(1) is not None else plain.group(2).strip()
    base = re.split(r"[\\/]", name or "")[-1].strip()
    return None if base in ("", ".", "..") else base


class MyleDeprecationWarning(FutureWarning):
    """The default notice of a deprecated behavior (a warning shown by default): time to move ``api_version``."""


class MyleObject:
    """A resource or a detail as the API returned it: typed attributes (snake_case), plus ``to_dict()`` (the JSON as
    received, unknown members included), ``etag`` (its version, for ``if_match``) and ``last_response``."""

    _raw: dict[str, Any]
    _etag: str | None
    _response: ResponseInfo | None

    @property
    def etag(self) -> str | None:
        """The ``ETag`` of this version of the resource, for ``if_match``; None when the API sent none."""
        return self.__dict__.get("_etag")

    @property
    def last_response(self) -> ResponseInfo | None:
        """The HTTP response this resource came in (None for a nested object)."""
        return self.__dict__.get("_response")

    def to_dict(self) -> dict[str, Any]:
        """The JSON object as received (camelCase members, unknown ones included)."""
        return dict(self.__dict__.get("_raw", {}))

    def _keep(self, raw: Mapping[str, Any]) -> None:
        self.__dict__["_raw"] = dict(raw)


IfMatch = str | MyleObject
"""The version you read: its ``etag``, or the resource itself as a call returned it."""


def model(cls: Any, value: Any) -> Any:
    """``cls.from_dict(value)``, None for None."""
    return None if value is None else cls.from_dict(value)


def models(cls: Any, value: Any) -> Any:
    return None if value is None else [model(cls, v) for v in value]


def encode(value: Any, encoder: Callable[[Any], Any] | None = None) -> Any:
    """A parameter as sent: a returned resource as its JSON, a typed dict through its encoder."""
    if value is None or isinstance(value, NotGiven):
        return value
    if isinstance(value, MyleObject):
        return value.to_dict()
    if encoder is not None:
        return encoder(value)
    return value


def encode_list(value: Any, encoder: Callable[[Any], Any] | None = None) -> Any:
    if value is None or isinstance(value, NotGiven):
        return value
    return [encode(v, encoder) for v in value]


def given(pairs: Mapping[str, Any]) -> dict[str, Any]:
    """The members actually given: NOT_GIVEN ones left out, None kept (sent as null)."""
    return {k: v for k, v in pairs.items() if not isinstance(v, NotGiven)}


def parse_retry_after(value: str | None) -> float | None:
    """``Retry-After`` in seconds: a number of seconds or an HTTP date."""
    if value is None:
        return None
    try:
        return max(0.0, float(value))
    except ValueError:
        pass
    try:
        when = email.utils.parsedate_to_datetime(value)
    except (TypeError, ValueError):
        return None
    return max(0.0, when.timestamp() - time.time())


def backoff_seconds(attempt: int) -> float:
    """Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter."""
    return float(min(8.0, 0.5 * 2**attempt) * (1 - random.random() * 0.25))


def _env(name: str) -> str | None:
    return os.environ.get(name) or None


def _default_deprecation(notice: DeprecationNotice) -> None:
    sunset = f" and served until {notice.sunset}" if notice.sunset else ""
    link = f": {notice.link}" if notice.link else "."
    warnings.warn(
        f"Myle API: {notice.method} {notice.path} ({notice.operation_id}) answered with the behavior of "
        f"Myle-API-Version {notice.api_version}, which is deprecated{sunset}. Move to a newer api_version{link}",
        MyleDeprecationWarning,
        stacklevel=4,
    )


class _Default:
    pass


DEFAULT = _Default()


@dataclass
class Request:
    """What a resource method asks the client to send."""

    operation_id: str
    method: str
    path_template: str
    path: str
    query: Mapping[str, Any] | None = None
    body: Any = None
    content_type: str | None = None
    form: Mapping[str, str] | None = None
    """The text fields of a ``multipart/form-data`` body (a file upload, see ``_upload.py``)."""
    files: Mapping[str, Any] | None = None
    """The file parts of that body, as httpx takes them: ``{name: (filename, bytes, media type)}``."""
    accept: str | None = None
    """The ``Accept`` header: ``application/json`` unless the call asks for a file (``application/pdf``)."""
    idempotent: bool = False
    retry_safe: bool = False
    authenticated: bool = True
    idempotency_key: str | None = None
    if_match: IfMatch | None = None
    options: RequestOptions | None = None


def _query(query: Mapping[str, Any] | None) -> list[tuple[str, str | int | float | bool | None]]:
    out: list[tuple[str, str | int | float | bool | None]] = []
    for key, value in (query or {}).items():
        if value is None or isinstance(value, NotGiven):
            continue
        values = value if isinstance(value, Sequence) and not isinstance(value, str) else [value]
        for one in values:
            if one is not None:
                out.append((key, "true" if one is True else "false" if one is False else str(one)))
    return out


class _BaseClient:
    def __init__(
        self,
        *,
        api_key: str | None,
        api_version: str,
        base_url: str | None,
        max_retries: int,
        timeout: float,
        accept_language: str | None,
        default_headers: Mapping[str, str] | None,
        on_deprecation: Callable[[DeprecationNotice], None] | None | _Default,
        myle_client: str,
        error_classes: dict[str, type[MyleApiError]],
    ) -> None:
        self.api_key = api_key or _env("MYLE_API_KEY")
        self.api_version = api_version
        if not re.fullmatch(r"\d{4}-\d{2}-\d{2}", api_version):
            raise MyleError(f"api_version must be a date, YYYY-MM-DD: {api_version}")
        self.base_url = (base_url or _env("MYLE_BASE_URL") or DEFAULT_BASE_URL).rstrip("/")
        self.max_retries = max_retries
        self.timeout = timeout
        self.accept_language = accept_language
        self.default_headers = dict(default_headers or {})
        self.on_deprecation = _default_deprecation if isinstance(on_deprecation, _Default) else on_deprecation
        self.myle_client = myle_client
        self.error_classes = error_classes
        self._warned: set[str] = set()

    def _prepare(self, r: Request) -> tuple[dict[str, str], bytes | None]:
        if r.authenticated and not self.api_key:
            raise MyleError("No API key: pass api_key to the client or set the MYLE_API_KEY environment variable.")
        options = r.options or {}
        headers = {
            "Accept": r.accept or "application/json",
            "Myle-API-Version": self.api_version,
            "Myle-Client": self.myle_client,
            **self.default_headers,
        }
        if self.api_key:
            headers["Authorization"] = f"Bearer {self.api_key}"
        language = options.get("accept_language") or self.accept_language
        if language:
            headers["Accept-Language"] = language
        content = None
        if r.body is not None:
            content = json.dumps(r.body, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
            headers["Content-Type"] = r.content_type or "application/json"
        if r.idempotent:
            # One key per call, chosen before the first attempt: every retry sends the same one.
            headers["Idempotency-Key"] = r.idempotency_key or str(uuid.uuid4())
        if r.if_match is not None:
            etag = r.if_match.etag if isinstance(r.if_match, MyleObject) else r.if_match
            if etag is not None:
                headers["If-Match"] = etag
        headers.update(options.get("extra_headers") or {})
        return headers, content

    def _info(self, response: httpx.Response) -> ResponseInfo:
        return ResponseInfo(
            status=response.status_code,
            headers=response.headers,
            request_id=response.headers.get("Myle-Request-Id"),
            idempotent_replayed=response.headers.get("Myle-Idempotent-Replayed") == "true",
        )

    def _error(self, response: httpx.Response) -> MyleApiError:
        try:
            parsed: Any = response.json()
        except ValueError:
            parsed = None
        envelope: dict[str, Any] = parsed if isinstance(parsed, dict) else {}
        code_value, context_value, error_value = envelope.get("code"), envelope.get("context"), envelope.get("error")
        code: str = code_value if isinstance(code_value, str) else ""
        context: dict[str, Any] = context_value if isinstance(context_value, dict) else {}
        message: str = error_value if isinstance(error_value, str) else response.text[:500]
        request_id = envelope.get("request_id")
        cls = error_class_for(response.status_code, code, self.error_classes)
        return cls(
            status=response.status_code,
            code=code,
            context=context,
            message=message or f"HTTP {response.status_code}",
            request_id=request_id if isinstance(request_id, str) else response.headers.get("Myle-Request-Id"),
            headers=response.headers,
            body=parsed if parsed is not None else response.text,
            retry_after=parse_retry_after(response.headers.get("Retry-After")),
        )

    @staticmethod
    def _retryable(r: Request, error: MyleApiError) -> bool:
        return (
            error.status == 429  # refused before anything ran
            or error.code == "core.idempotency-key-in-use"  # the first call with this key still runs
            or (r.retry_safe and (error.status >= 500 or error.status == 408))
        )

    def _notice(self, r: Request, response: httpx.Response) -> None:
        deprecation = response.headers.get("Deprecation")
        sunset = response.headers.get("Sunset")
        if (deprecation is None and sunset is None) or self.on_deprecation is None:
            return
        if r.operation_id in self._warned:
            return
        self._warned.add(r.operation_id)
        found = re.search(r'<([^>]+)>\s*;\s*rel="?deprecation"?', response.headers.get("Link", ""), re.I)
        self.on_deprecation(
            DeprecationNotice(
                operation_id=r.operation_id,
                method=r.method,
                path=r.path_template,
                api_version=self.api_version,
                deprecation=deprecation,
                sunset=sunset,
                link=found.group(1) if found else None,
            )
        )

    def _file(self, r: Request, response: httpx.Response) -> FileDownload:
        return FileDownload(
            content=response.content,
            filename=filename_of(response.headers.get("Content-Disposition")),
            content_type=response.headers.get("Content-Type") or r.accept or "application/octet-stream",
            last_response=self._info(response),
        )

    @staticmethod
    def _parse(response: httpx.Response) -> Any:
        if not response.content:
            return None
        try:
            return response.json()
        except ValueError:
            return None


class SyncClient(_BaseClient):
    """The sync HTTP core."""

    def __init__(self, *, http_client: httpx.Client | None, **kwargs: Any) -> None:
        super().__init__(**kwargs)
        self._owns_http = http_client is None
        self.http = http_client or httpx.Client()

    def close(self) -> None:
        if self._owns_http:
            self.http.close()

    def request(self, r: Request) -> tuple[Any, ResponseInfo]:
        response = self._send(r)
        return self._parse(response), self._info(response)

    def request_file(self, r: Request) -> FileDownload:
        """A call answering a file: its bytes as received, its name (``Content-Disposition``) and media type."""
        return self._file(r, self._send(r))

    def _send(self, r: Request) -> httpx.Response:
        headers, content = self._prepare(r)
        options = r.options or {}
        max_retries = options.get("max_retries", self.max_retries)
        timeout = options.get("timeout", self.timeout)
        url = self.base_url + r.path
        params = _query(r.query)
        attempt = 0
        while True:
            retries_left = attempt < max_retries
            try:
                response = self.http.request(
                    r.method, url, params=params, headers=headers, content=content, data=r.form, files=r.files,
                    timeout=timeout,
                )
            except httpx.TimeoutException as e:
                if r.retry_safe and retries_left:
                    time.sleep(backoff_seconds(attempt))
                    attempt += 1
                    continue
                raise MyleTimeoutError(f"No answer to {r.method} {r.path_template} within {timeout} s") from e
            except httpx.TransportError as e:
                if r.retry_safe and retries_left:
                    time.sleep(backoff_seconds(attempt))
                    attempt += 1
                    continue
                raise MyleConnectionError(f"The request to {r.method} {r.path_template} failed: {e}") from e
            self._notice(r, response)
            if response.is_success:
                return response
            error = self._error(response)
            wait = error.retry_after
            if self._retryable(r, error) and retries_left and (wait is None or wait <= MAX_RETRY_AFTER_SECONDS):
                time.sleep(wait if wait is not None else backoff_seconds(attempt))
                attempt += 1
                continue
            raise error


class AsyncClient(_BaseClient):
    """The async HTTP core."""

    def __init__(self, *, http_client: httpx.AsyncClient | None, **kwargs: Any) -> None:
        super().__init__(**kwargs)
        self._owns_http = http_client is None
        self.http = http_client or httpx.AsyncClient()

    async def close(self) -> None:
        if self._owns_http:
            await self.http.aclose()

    async def request(self, r: Request) -> tuple[Any, ResponseInfo]:
        response = await self._send(r)
        return self._parse(response), self._info(response)

    async def request_file(self, r: Request) -> FileDownload:
        """A call answering a file: its bytes as received, its name (``Content-Disposition``) and media type."""
        return self._file(r, await self._send(r))

    async def _send(self, r: Request) -> httpx.Response:
        headers, content = self._prepare(r)
        options = r.options or {}
        max_retries = options.get("max_retries", self.max_retries)
        timeout = options.get("timeout", self.timeout)
        url = self.base_url + r.path
        params = _query(r.query)
        attempt = 0
        while True:
            retries_left = attempt < max_retries
            try:
                response = await self.http.request(
                    r.method, url, params=params, headers=headers, content=content, data=r.form, files=r.files,
                    timeout=timeout,
                )
            except httpx.TimeoutException as e:
                if r.retry_safe and retries_left:
                    await asyncio.sleep(backoff_seconds(attempt))
                    attempt += 1
                    continue
                raise MyleTimeoutError(f"No answer to {r.method} {r.path_template} within {timeout} s") from e
            except httpx.TransportError as e:
                if r.retry_safe and retries_left:
                    await asyncio.sleep(backoff_seconds(attempt))
                    attempt += 1
                    continue
                raise MyleConnectionError(f"The request to {r.method} {r.path_template} failed: {e}") from e
            self._notice(r, response)
            if response.is_success:
                return response
            error = self._error(response)
            wait = error.retry_after
            if self._retryable(r, error) and retries_left and (wait is None or wait <= MAX_RETRY_AFTER_SECONDS):
                await asyncio.sleep(wait if wait is not None else backoff_seconds(attempt))
                attempt += 1
                continue
            raise error


def with_response(obj: T, info: ResponseInfo) -> T:
    """Attaches ``etag`` and ``last_response`` to a returned resource."""
    if isinstance(obj, MyleObject):
        obj.__dict__["_etag"] = info.headers.get("ETag")
        obj.__dict__["_response"] = info
    return obj


# -- lists


@dataclass(frozen=True)
class Page(Generic[T]):
    """One page of a list."""

    data: list[T]
    """The items of this page."""
    next_cursor: str | None
    """The cursor of the next page, or None on the last one."""
    last_response: ResponseInfo
    _next: Callable[[str], Page[T]] | None = None

    @property
    def has_more(self) -> bool:
        return self.next_cursor is not None

    def next_page(self) -> Page[T] | None:
        """The next page, or None on the last one."""
        if self.next_cursor is None or self._next is None:
            return None
        return self._next(self.next_cursor)


@dataclass(frozen=True)
class AsyncPage(Generic[T]):
    """One page of a list (async)."""

    data: list[T]
    next_cursor: str | None
    last_response: ResponseInfo
    _next: Callable[[str], Awaitable[AsyncPage[T]]] | None = None

    @property
    def has_more(self) -> bool:
        return self.next_cursor is not None

    async def next_page(self) -> AsyncPage[T] | None:
        if self.next_cursor is None or self._next is None:
            return None
        return await self._next(self.next_cursor)


class Paginator(Generic[T]):
    """The items of a list, fetched a page at a time as you iterate: ``for item in …list()`` follows
    ``nextCursor``; ``first_page()`` takes one page."""

    def __init__(
        self,
        fetch: Callable[[str | None], tuple[Any, ResponseInfo]],
        parse: Callable[[Any], T],
        follows_cursor: bool,
    ) -> None:
        self._fetch = fetch
        self._parse = parse
        self._follows_cursor = follows_cursor

    def _page(self, cursor: str | None) -> Page[T]:
        data, info = self._fetch(cursor)
        data = data or {}
        nxt = data.get("nextCursor") if self._follows_cursor else None
        return Page([self._parse(x) for x in data.get("data") or []], nxt, info, self._page)

    def first_page(self) -> Page[T]:
        """The first page."""
        return self._page(None)

    def pages(self) -> Iterator[Page[T]]:
        """The pages, one after the other."""
        page: Page[T] | None = self.first_page()
        while page is not None:
            yield page
            page = page.next_page()

    def __iter__(self) -> Iterator[T]:
        for page in self.pages():
            yield from page.data

    def to_list(self, max: int | None = None) -> list[T]:
        """The items in a list: every one, or the first ``max``."""
        out: list[T] = []
        if max is not None and max <= 0:
            return out
        for item in self:
            out.append(item)
            if max is not None and len(out) >= max:
                break
        return out


class AsyncPaginator(Generic[T]):
    """The items of a list (async): ``async for item in …list()``; ``await …list().first_page()``."""

    def __init__(
        self,
        fetch: Callable[[str | None], Awaitable[tuple[Any, ResponseInfo]]],
        parse: Callable[[Any], T],
        follows_cursor: bool,
    ) -> None:
        self._fetch = fetch
        self._parse = parse
        self._follows_cursor = follows_cursor

    async def _page(self, cursor: str | None) -> AsyncPage[T]:
        data, info = await self._fetch(cursor)
        data = data or {}
        nxt = data.get("nextCursor") if self._follows_cursor else None
        return AsyncPage([self._parse(x) for x in data.get("data") or []], nxt, info, self._page)

    async def first_page(self) -> AsyncPage[T]:
        return await self._page(None)

    async def pages(self) -> AsyncIterator[AsyncPage[T]]:
        page: AsyncPage[T] | None = await self.first_page()
        while page is not None:
            yield page
            page = await page.next_page()

    async def __aiter__(self) -> AsyncIterator[T]:
        async for page in self.pages():
            for item in page.data:
                yield item

    async def to_list(self, max: int | None = None) -> list[T]:
        out: list[T] = []
        if max is not None and max <= 0:
            return out
        async for item in self:
            out.append(item)
            if max is not None and len(out) >= max:
                break
        return out


def path(template: str, **ids: str) -> str:
    """``/organizations/{id}/articles`` with each id percent-encoded."""
    from urllib.parse import quote

    return re.sub(r"\{(\w+)\}", lambda m: quote(str(ids[m.group(1)]), safe=""), template)

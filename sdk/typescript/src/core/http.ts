// Copied by sdk/generator from sdk/generator/templates/typescript/src/core/http.ts: edit the template.

/**
 * The HTTP layer every resource calls: authentication, `Myle-API-Version`, `Myle-Client`, `Idempotency-Key`,
 * `If-Match`, retries with backoff (honoring `Retry-After`), timeouts, error answers turned into typed errors, and
 * the one-time `Deprecation` / `Sunset` notice. Node ≥ 20's `fetch`, no dependency.
 */

import {
  type ErrorClass,
  MyleApiError,
  MyleConnectionError,
  MyleError,
  MyleTimeoutError,
  errorClassFor,
} from './errors.js';

/** The options of a client. */
export interface ClientOptions {
  /**
   * An API key (`Authorization: Bearer <key>`), user or organization: read from the `MYLE_API_KEY` environment
   * variable when absent. Treated as an opaque string. Only the public operations (`rights.list()`) work without one.
   */
  apiKey?: string | null | undefined;
  /**
   * The contract date to send as `Myle-API-Version` (`YYYY-MM-DD`): the API answers with the behavior of that date.
   * Defaults to the date of the document this SDK was generated from, so an API change never breaks this code.
   */
  apiVersion?: string | undefined;
  /** The API's address: `MYLE_BASE_URL`, else `https://api.myleapp.fr`. */
  baseUrl?: string | undefined;
  /** How many times a failed call is retried (network error, 429, 5xx when safe to repeat). 2 by default. */
  maxRetries?: number | undefined;
  /** The time an attempt may take (request and body), in milliseconds. 60 000 by default; `Infinity` for none. */
  timeout?: number | undefined;
  /** The language of error messages (`message`): `fr` or `en` (the API's default). */
  acceptLanguage?: 'fr' | 'en' | (string & {}) | undefined;
  /** Headers sent with every request. */
  defaultHeaders?: Record<string, string> | undefined;
  /** Another `fetch` (a proxy agent, a test double). The global `fetch` by default. */
  fetch?: typeof fetch | undefined;
  /**
   * Called once per operation when the API answers it with an older behavior (`Deprecation`, `Sunset`): time to
   * move to a newer `apiVersion`. By default a Node warning (`process.emitWarning`); `null` to stay silent.
   */
  onDeprecation?: ((notice: DeprecationNotice) => void) | null | undefined;
  /** The `Myle-Client` header (`<platform>/<version>`), for a program built on this SDK. `sdk-typescript/<version>` by default. */
  myleClient?: string | undefined;
}

/** What `onDeprecation` receives. */
export interface DeprecationNotice {
  /** The operation answered with an older behavior: `listArticles`. */
  operationId: string;
  method: string;
  /** The path template: `/organizations/{id}/articles`. */
  path: string;
  /** The `Myle-API-Version` the client sent. */
  apiVersion: string;
  /** The `Deprecation` header (RFC 9745, `@<unix seconds>`): when the behavior was superseded. */
  deprecation: string | null;
  /** The `Sunset` header (RFC 8594, an HTTP date): when the behavior stops being served, if set. */
  sunset: string | null;
  /** The changelog page of the change (`Link: <…>; rel="deprecation"`). */
  link: string | null;
}

/** The options every call takes, last. */
export interface RequestOptions {
  /** The time an attempt may take, in milliseconds; the client's by default. */
  timeout?: number | undefined;
  /** How many times to retry; the client's by default. */
  maxRetries?: number | undefined;
  /** Cancels the call. */
  signal?: AbortSignal | undefined;
  /** More headers for this call. */
  headers?: Record<string, string> | undefined;
  /** The language of the error message of this call. */
  acceptLanguage?: 'fr' | 'en' | (string & {}) | undefined;
}

/** The options of a call that accepts `Idempotency-Key`. */
export interface IdempotencyOptions {
  /**
   * The `Idempotency-Key` (1 to 255 visible ASCII characters, kept 24 hours by the API). One is generated per call
   * and reused by its retries; give your own to make a call safe to repeat across runs (an order number).
   */
  idempotencyKey?: string | undefined;
}

/** The `ETag` of the version you read: the string, or the resource itself as a call returned it. */
export type IfMatch = string | { readonly etag: string | null };

/** The options of a call that accepts `If-Match`. */
export interface ConditionalOptions {
  /**
   * Only if the resource is still at this version (`If-Match`): pass the resource you read, or its `etag`. When it
   * changed since, the call fails with `CorePreconditionFailedError` (412) and changes nothing.
   */
  ifMatch?: IfMatch | undefined;
}

/** What the HTTP response of a call said, besides its body. */
export interface ResponseInfo {
  status: number;
  headers: Headers;
  /** `Myle-Request-Id`: the request's id in Myle's logs. */
  requestId: string | null;
  /** `Myle-Idempotent-Replayed: true`: the answer is the replay of an earlier call with the same idempotency key. */
  idempotentReplayed: boolean;
}

/**
 * A resource as a call returns it: its members, plus `etag` (its version, for `ifMatch`) and `lastResponse`. Both
 * are non-enumerable: `JSON.stringify` and spreading see the resource only.
 */
export type WithResponse<T> = T & {
  /** The `ETag` of this version of the resource, for `ifMatch`; null when the API sent none. */
  readonly etag: string | null;
  /** The HTTP response this resource came in. */
  readonly lastResponse: ResponseInfo;
};

/**
 * A file a call answered (`invoices.downloadPdf`): its bytes, its name and its media type, never parsed.
 *
 * ```ts
 * import { writeFile } from 'node:fs/promises';
 * const pdf = await myle.organization('organization_…').invoices.downloadPdf('invoice_…');
 * await writeFile(pdf.filename ?? 'invoice.pdf', pdf.data);
 * ```
 */
export interface FileDownload {
  /** The file's bytes. */
  readonly data: Uint8Array;
  /** Its name, from `Content-Disposition` (`F-2026-0001.pdf`); null when the API sent none. */
  readonly filename: string | null;
  /** Its media type, from `Content-Type` (`application/pdf`). */
  readonly contentType: string;
  /** The HTTP response it came in. */
  readonly lastResponse: ResponseInfo;
}

/** @internal What a resource method asks the client to send. */
export interface RequestSpec {
  operationId: string;
  method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE';
  /** The path template, for notices: `/organizations/{id}/articles/{articleId}`. */
  pathTemplate: string;
  /** The path, ids encoded. */
  path: string;
  query?: Record<string, unknown> | undefined;
  body?: unknown;
  /** A `multipart/form-data` body (a file upload, see `upload.ts`): sent as it is, `fetch` sets the `Content-Type`. */
  form?: FormData | undefined;
  contentType?: string | undefined;
  /** The `Accept` header: `application/json` unless the call asks for a file (`application/pdf`). */
  accept?: string | undefined;
  /** Accepts `Idempotency-Key`. */
  idempotent: boolean;
  /** Safe to send twice: GET, PUT, DELETE, or a write with an idempotency key. */
  retrySafe: boolean;
  /** Needs a credential (false for the public operations). */
  authenticated: boolean;
  options?: (RequestOptions & IdempotencyOptions & ConditionalOptions) | undefined;
}

/** @internal */
export interface Answer<T> {
  data: T;
  response: ResponseInfo;
}

const DEFAULT_BASE_URL = 'https://api.myleapp.fr';
const DEFAULT_TIMEOUT = 60_000;
const DEFAULT_MAX_RETRIES = 2;
/** A `Retry-After` longer than this is not waited for: the error is thrown, with its `retryAfter`. */
const MAX_RETRY_AFTER_SECONDS = 60;

function env(name: string): string | undefined {
  const proc = (globalThis as { process?: { env?: Record<string, string | undefined> } }).process;
  const value = proc?.env?.[name];
  return value === undefined || value === '' ? undefined : value;
}

/** `Retry-After`, in seconds: a number of seconds or an HTTP date. */
export function parseRetryAfter(value: string | null): number | null {
  if (value === null) return null;
  const seconds = Number(value);
  if (value.trim() !== '' && Number.isFinite(seconds)) return Math.max(0, seconds);
  const date = Date.parse(value);
  return Number.isNaN(date) ? null : Math.max(0, (date - Date.now()) / 1000);
}

/** Exponential backoff with jitter: about 0.5 s, 1 s, 2 s… up to 8 s, each shortened by up to a quarter at random. */
export function backoffSeconds(attempt: number): number {
  return Math.min(8, 0.5 * 2 ** attempt) * (1 - Math.random() * 0.25);
}

function sleep(seconds: number, signal?: AbortSignal): Promise<void> {
  return new Promise((resolve, reject) => {
    if (signal?.aborted) return reject(signal.reason);
    const timer = setTimeout(() => {
      signal?.removeEventListener('abort', onAbort);
      resolve();
    }, seconds * 1000);
    const onAbort = (): void => {
      clearTimeout(timer);
      reject(signal?.reason);
    };
    signal?.addEventListener('abort', onAbort, { once: true });
  });
}

function etagOf(ifMatch: IfMatch): string | null {
  return typeof ifMatch === 'string' ? ifMatch : ifMatch.etag;
}

function queryString(query: Record<string, unknown> | undefined): string {
  if (!query) return '';
  const params = new URLSearchParams();
  for (const [key, value] of Object.entries(query)) {
    if (value === undefined || value === null) continue;
    for (const one of Array.isArray(value) ? value : [value]) {
      if (one !== undefined && one !== null) params.append(key, String(one));
    }
  }
  const s = params.toString();
  return s ? `?${s}` : '';
}

/** @internal The client's HTTP core; resources call `request`. */
export class ApiClient {
  readonly apiKey: string | null;
  readonly apiVersion: string;
  readonly baseUrl: string;
  readonly maxRetries: number;
  readonly timeout: number;
  readonly acceptLanguage: string | undefined;
  private readonly defaultHeaders: Record<string, string>;
  private readonly fetchImpl: typeof fetch;
  private readonly onDeprecation: ((notice: DeprecationNotice) => void) | null;
  private readonly myleClient: string;
  private readonly warned = new Set<string>();

  constructor(
    options: ClientOptions,
    private readonly errorClasses: Readonly<Record<string, ErrorClass>>,
    defaults: { apiVersion: string; myleClient: string },
  ) {
    this.apiKey = options.apiKey ?? env('MYLE_API_KEY') ?? null;
    this.apiVersion = options.apiVersion ?? defaults.apiVersion;
    this.baseUrl = (options.baseUrl ?? env('MYLE_BASE_URL') ?? DEFAULT_BASE_URL).replace(/\/+$/, '');
    this.maxRetries = options.maxRetries ?? DEFAULT_MAX_RETRIES;
    this.timeout = options.timeout ?? DEFAULT_TIMEOUT;
    this.acceptLanguage = options.acceptLanguage;
    this.defaultHeaders = { ...(options.defaultHeaders ?? {}) };
    const f = options.fetch ?? globalThis.fetch;
    if (typeof f !== 'function') throw new MyleError('No fetch available: use Node 20 or later, or pass `fetch`.');
    this.fetchImpl = f;
    this.onDeprecation = options.onDeprecation === undefined ? defaultDeprecationHandler : options.onDeprecation;
    this.myleClient = options.myleClient ?? defaults.myleClient;
    if (!/^\d{4}-\d{2}-\d{2}$/.test(this.apiVersion)) {
      throw new MyleError(`apiVersion must be a date, YYYY-MM-DD: ${this.apiVersion}`);
    }
  }

  async request<T>(spec: RequestSpec): Promise<Answer<T>> {
    const { bytes, response } = await this.send(spec);
    return { data: parseJson(decodeText(bytes)) as T, response };
  }

  /** A call answering a file: its bytes as received, its name (`Content-Disposition`) and media type. */
  async requestFile(spec: RequestSpec): Promise<FileDownload> {
    const { bytes, response } = await this.send(spec);
    return {
      data: bytes,
      filename: filenameOf(response.headers.get('Content-Disposition')),
      contentType: response.headers.get('Content-Type') ?? spec.accept ?? 'application/octet-stream',
      lastResponse: response,
    };
  }

  private async send(spec: RequestSpec): Promise<{ bytes: Uint8Array; response: ResponseInfo }> {
    const options = spec.options ?? {};
    if (spec.authenticated && !this.apiKey) {
      throw new MyleError('No API key: pass `apiKey` to the client or set the MYLE_API_KEY environment variable.');
    }
    const headers: Record<string, string> = {
      Accept: spec.accept ?? 'application/json',
      'Myle-API-Version': this.apiVersion,
      'Myle-Client': this.myleClient,
      ...this.defaultHeaders,
    };
    if (this.apiKey) headers['Authorization'] = `Bearer ${this.apiKey}`;
    const language = options.acceptLanguage ?? this.acceptLanguage;
    if (language) headers['Accept-Language'] = language;
    let body: string | FormData | undefined;
    if (spec.form !== undefined) {
      body = spec.form;
    } else if (spec.body !== undefined) {
      body = JSON.stringify(spec.body);
      headers['Content-Type'] = spec.contentType ?? 'application/json';
    }
    // One key per call, generated before the first attempt: every retry sends the same one.
    const idempotencyKey = spec.idempotent ? (options.idempotencyKey ?? globalThis.crypto.randomUUID()) : undefined;
    if (idempotencyKey !== undefined) headers['Idempotency-Key'] = idempotencyKey;
    if (options.ifMatch !== undefined) {
      const etag = etagOf(options.ifMatch);
      if (etag !== null) headers['If-Match'] = etag;
    }
    Object.assign(headers, options.headers ?? {});

    const url = `${this.baseUrl}${spec.path}${queryString(spec.query)}`;
    const maxRetries = options.maxRetries ?? this.maxRetries;
    const timeout = options.timeout ?? this.timeout;
    for (let attempt = 0; ; attempt++) {
      const retriesLeft = attempt < maxRetries;
      if (options.signal?.aborted) throw options.signal.reason;
      let response: Response;
      let bytes: Uint8Array;
      const controller = new AbortController();
      // setTimeout takes at most 2^31-1 ms (a larger delay fires at once); Infinity means no timeout.
      const timer = Number.isFinite(timeout)
        ? setTimeout(
            () => controller.abort(new MyleTimeoutError(`No answer within ${timeout} ms`)),
            Math.min(Math.max(timeout, 0), 2 ** 31 - 1),
          )
        : undefined;
      const onAbort = (): void => controller.abort(options.signal?.reason);
      options.signal?.addEventListener('abort', onAbort, { once: true });
      try {
        const init: RequestInit = { method: spec.method, headers, signal: controller.signal };
        if (body !== undefined) init.body = body;
        response = await this.fetchImpl(url, init);
        // The body is part of the attempt: a reset or the timeout while reading it is a connection failure too.
        bytes = new Uint8Array(await response.arrayBuffer());
      } catch (cause) {
        if (options.signal?.aborted) throw options.signal.reason;
        const error =
          controller.signal.reason instanceof MyleTimeoutError
            ? controller.signal.reason
            : new MyleConnectionError(`The request to ${spec.method} ${spec.pathTemplate} failed: ${String(cause)}`, {
                cause,
              });
        if (spec.retrySafe && retriesLeft) {
          await sleep(backoffSeconds(attempt), options.signal);
          continue;
        }
        throw error;
      } finally {
        clearTimeout(timer);
        options.signal?.removeEventListener('abort', onAbort);
      }
      this.noticeDeprecation(spec, response);
      const info: ResponseInfo = {
        status: response.status,
        headers: response.headers,
        requestId: response.headers.get('Myle-Request-Id'),
        idempotentReplayed: response.headers.get('Myle-Idempotent-Replayed') === 'true',
      };
      if (response.ok) return { bytes, response: info };

      const text = decodeText(bytes);
      const parsed = parseJson(text);
      const error = this.errorFrom(response, info, parsed, text);
      const retryAfter = error.retryAfter;
      const retryable =
        response.status === 429 || // refused before anything ran
        error.code === 'core.idempotency-key-in-use' || // the first call with this key still runs
        (spec.retrySafe && (response.status >= 500 || response.status === 408));
      if (retryable && retriesLeft && (retryAfter === null || retryAfter <= MAX_RETRY_AFTER_SECONDS)) {
        await sleep(retryAfter ?? backoffSeconds(attempt), options.signal);
        continue;
      }
      throw error;
    }
  }

  private errorFrom(response: Response, info: ResponseInfo, parsed: unknown, text: string): MyleApiError<string, object> {
    const envelope = (typeof parsed === 'object' && parsed !== null ? parsed : {}) as Record<string, unknown>;
    const code = typeof envelope['code'] === 'string' ? envelope['code'] : '';
    const context =
      typeof envelope['context'] === 'object' && envelope['context'] !== null ? (envelope['context'] as object) : {};
    const sentence = typeof envelope['error'] === 'string' ? envelope['error'] : text.slice(0, 500) || response.statusText;
    const requestId = typeof envelope['request_id'] === 'string' ? envelope['request_id'] : info.requestId;
    const Class = errorClassFor(response.status, code, this.errorClasses);
    return new Class({
      status: response.status,
      code,
      context,
      message: sentence || `HTTP ${response.status}`,
      requestId,
      headers: response.headers,
      body: parsed ?? text,
      retryAfter: parseRetryAfter(response.headers.get('Retry-After')),
    });
  }

  private noticeDeprecation(spec: RequestSpec, response: Response): void {
    const deprecation = response.headers.get('Deprecation');
    const sunset = response.headers.get('Sunset');
    if ((deprecation === null && sunset === null) || this.onDeprecation === null) return;
    if (this.warned.has(spec.operationId)) return;
    this.warned.add(spec.operationId);
    const link = /<([^>]+)>\s*;\s*rel="?deprecation"?/i.exec(response.headers.get('Link') ?? '')?.[1] ?? null;
    this.onDeprecation({
      operationId: spec.operationId,
      method: spec.method,
      path: spec.pathTemplate,
      apiVersion: this.apiVersion,
      deprecation,
      sunset,
      link,
    });
  }
}

function decodeText(bytes: Uint8Array): string {
  return new TextDecoder().decode(bytes);
}

/**
 * The file name of a `Content-Disposition` header (RFC 6266): `filename*=UTF-8''…` when sent, else `filename`;
 * only the last path segment is kept, so it never names another directory.
 */
export function filenameOf(header: string | null): string | null {
  if (header === null) return null;
  let name: string | null = null;
  const extended = /filename\*\s*=\s*([^']*)'[^']*'([^;]+)/i.exec(header);
  if (extended?.[2]) {
    try {
      name = decodeURIComponent(extended[2].trim());
    } catch {
      name = null;
    }
  }
  if (name === null) {
    const plain = /filename\s*=\s*(?:"((?:[^"\\]|\\.)*)"|([^;]+))/i.exec(header);
    name = plain ? (plain[1]?.replace(/\\(.)/g, '$1') ?? plain[2]?.trim() ?? null) : null;
  }
  const base = name?.split(/[\\/]/).pop()?.trim() ?? '';
  return base === '' || base === '.' || base === '..' ? null : base;
}

function parseJson(text: string): unknown {
  if (text === '') return undefined;
  try {
    return JSON.parse(text);
  } catch {
    return undefined;
  }
}

function defaultDeprecationHandler(notice: DeprecationNotice): void {
  const message =
    `Myle API: ${notice.method} ${notice.path} (${notice.operationId}) answered with the behavior of ` +
    `Myle-API-Version ${notice.apiVersion}, which is deprecated` +
    (notice.sunset ? ` and served until ${notice.sunset}` : '') +
    `. Move to a newer apiVersion${notice.link ? `: ${notice.link}` : '.'}`;
  const proc = (globalThis as { process?: { emitWarning?: (m: string, o: object) => void } }).process;
  if (typeof proc?.emitWarning === 'function') proc.emitWarning(message, { type: 'DeprecationWarning', code: 'MYLE_API_DEPRECATION' });
  else console.warn(message);
}

/** @internal Attaches `etag` and `lastResponse` to a resource, non-enumerable. */
export function withResponse<T>(data: T, response: ResponseInfo): WithResponse<T> {
  const target = (typeof data === 'object' && data !== null ? data : {}) as object;
  Object.defineProperty(target, 'etag', { value: response.headers.get('ETag'), enumerable: false });
  Object.defineProperty(target, 'lastResponse', { value: response, enumerable: false });
  return target as WithResponse<T>;
}

/** @internal `/organizations/${id}`: each id encoded. */
export function encodePath(strings: TemplateStringsArray, ...ids: string[]): string {
  return strings.reduce((path, part, i) => path + part + (i < ids.length ? encodeURIComponent(String(ids[i])) : ''), '');
}

/** @internal Splits a call's params into its query and its body. */
export function split(
  params: Record<string, unknown> | undefined,
  queryNames: readonly string[],
): { query: Record<string, unknown>; body: Record<string, unknown> } {
  const query: Record<string, unknown> = {};
  const body: Record<string, unknown> = {};
  for (const [key, value] of Object.entries(params ?? {})) {
    if (queryNames.includes(key)) query[key] = value;
    else body[key] = value;
  }
  return { query, body };
}

// Copied by sdk/generator from sdk/generator/templates/typescript/src/core/upload.ts: edit the template.

/**
 * The files a call can send (`multipart/form-data`): what a `file` parameter takes, and the form it becomes. Node ≥ 20:
 * `FormData`, `Blob` and `fetch` are the runtime's own; a path is read lazily (`fs.openAsBlob`), not loaded in memory.
 */

/**
 * A file to send: a `Blob` (or `File`), the bytes (`Uint8Array`, `Buffer`, `ArrayBuffer`), a stream of bytes (a Node
 * `Readable`, a web `ReadableStream`; read to the end before sending: a call is retried with the same bytes), or a
 * path on disk (`{ path: './report.pdf' }`).
 */
export type FileInput =
  | Blob
  | ArrayBuffer
  | ArrayBufferView
  | ReadableStream<Uint8Array>
  | AsyncIterable<Uint8Array>
  | { readonly path: string };

const OCTET_STREAM = 'application/octet-stream';

/** What a `Blob` is built from (the runtime's own type: no DOM library here). */
type BlobPart = NonNullable<ConstructorParameters<typeof Blob>[0]>[number];

function isPath(file: FileInput): file is { readonly path: string } {
  return typeof file === 'object' && file !== null && 'path' in file && typeof (file as { path: unknown }).path === 'string';
}

async function chunks(source: ReadableStream<Uint8Array> | AsyncIterable<Uint8Array>): Promise<BlobPart[]> {
  const parts: BlobPart[] = [];
  if ('getReader' in source) {
    const reader = source.getReader();
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      parts.push(value as BlobPart);
    }
  } else {
    for await (const chunk of source) parts.push(chunk as BlobPart);
  }
  return parts;
}

/** The file as a `Blob` and the name it carries when the call gives none. */
async function toBlob(file: FileInput): Promise<{ blob: Blob; name: string }> {
  if (isPath(file)) {
    const { openAsBlob } = await import('node:fs');
    const blob = await openAsBlob(file.path, { type: OCTET_STREAM });
    return { blob, name: file.path.split(/[\\/]/).pop() || 'file' };
  }
  if (file instanceof Blob) {
    const name = typeof File !== 'undefined' && file instanceof File ? file.name : 'file';
    return { blob: file.type ? file : file.slice(0, file.size, OCTET_STREAM), name };
  }
  if (file instanceof ArrayBuffer) return { blob: new Blob([file], { type: OCTET_STREAM }), name: 'file' };
  if (ArrayBuffer.isView(file)) return { blob: new Blob([file as BlobPart], { type: OCTET_STREAM }), name: 'file' };
  return { blob: new Blob(await chunks(file), { type: OCTET_STREAM }), name: 'file' };
}

/**
 * @internal The form of a call that sends a file: each simple field as a text part (`null` and `undefined` are left
 * out), then the file as the `fileField` part. The file part's name is the `filename` field when the call gives one,
 * else the file's own name (a `File`'s, a path's), else `file`.
 */
export async function multipartForm(
  fileField: string,
  file: FileInput | undefined,
  fields: Record<string, unknown>,
): Promise<FormData> {
  const form = new FormData();
  for (const [name, value] of Object.entries(fields)) {
    if (value !== undefined && value !== null) form.append(name, String(value));
  }
  if (file !== undefined) {
    const { blob, name } = await toBlob(file);
    const given = fields['filename'];
    form.append(fileField, blob, typeof given === 'string' && given !== '' ? given : name);
  }
  return form;
}

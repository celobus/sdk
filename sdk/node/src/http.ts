// Raw endpoints: the HTTP request a raw handler gets as it came (`HttpRequest`) and the HTTP response it answers
// (`HttpResponse`). Typed endpoints take JSON (or a form the platform turns into their request message) and answer
// JSON; a raw endpoint reads the method, the URL, the headers and the body bytes itself, and answers any status,
// headers and body: webhooks with their providers' signatures, URL confirmation challenges, a browser form that must
// land on a page (`HttpResponse.redirect`).
import { stringify } from "./codec.js";
import { RpcError, invalid } from "./errors.js";

/** One header, as the request has it (its name lower-cased) or as the response sends it. */
export interface HttpHeader {
  name: string;
  value: string;
}

/**
 * The fields of a form body: an urlencoded body (`application/x-www-form-urlencoded`), or the plain parts of a
 * multipart body (`multipart/form-data`; its file parts are left out). A name may repeat (`tag=a&tag=b`).
 */
export interface Form {
  /** The first value of the field, or `undefined` when the form has none. */
  get(name: string): string | undefined;
  /** Every value of the field, in order (empty when the form has none). */
  getAll(name: string): string[];
}

/** The headers `HttpRequest.test` takes: an object, or name–value pairs (a name may repeat). */
export type TestHeaders = Readonly<Record<string, string>> | readonly (readonly [string, string])[];

/** What else `HttpRequest.test` may set: the public URL (its query becomes `query`) and the client's address. */
export interface TestRequestOptions {
  /** Default `https://example.com/`. */
  url?: string;
  /** Default `203.0.113.7`. */
  clientAddress?: string;
}

const STRICT_UTF8 = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true });

/** The longest form a request's `form()` reads: fields, a field's value and a part's headers. */
const FORM_MAX_FIELDS = 1000;
const FORM_MAX_VALUE = 64 * 1024;
const FORM_MAX_PART_HEADERS = 8 * 1024;

/**
 * The HTTP request a raw endpoint's handler gets, as the caller sent it: `method`, the public `url` and its `query`,
 * the `headers` (names lower-cased, in order; never the caller's credentials, cookies or forwarding headers),
 * `body` bytes untouched (sign or verify them as they are), and `clientAddress`, the caller's address as the
 * platform saw it (the only one to trust: a caller's own forwarding headers never arrive).
 */
export class HttpRequest {
  /** Upper-case: `GET`, `POST`, … (one of the methods the endpoint declares). */
  readonly method: string;
  /** The public URL the request was made to (scheme, host, path, query); empty for a call from another plugin. */
  readonly url: string;
  /** The query string, without `?` (empty when none): `new URLSearchParams(req.query).get('challenge')`. */
  readonly query: string;
  /** Every header, in order, its name lower-cased; a name may repeat. */
  readonly headers: readonly HttpHeader[];
  /** The body as it came. */
  readonly body: Uint8Array;
  /** The caller's address (IPv4 or IPv6); empty for a call from another plugin. */
  readonly clientAddress: string;

  /** @internal Built by the SDK for each request, or by `HttpRequest.test` in unit tests. */
  constructor(init: {
    method: string;
    url: string;
    query: string;
    headers: readonly HttpHeader[];
    body: Uint8Array;
    clientAddress: string;
  }) {
    this.method = (init.method || "POST").toUpperCase();
    this.url = init.url;
    this.query = init.query.startsWith("?") ? init.query.slice(1) : init.query;
    this.headers = Object.freeze(init.headers.map((h) => Object.freeze({ name: h.name.toLowerCase(), value: h.value })));
    this.body = init.body;
    this.clientAddress = init.clientAddress;
  }

  /**
   * A request for a unit test of a raw handler: `HttpRequest.test('POST', { 'content-type': 'application/json',
   * 'x-signature': sig }, body)`. `options` sets the public URL (its query becomes `query`) and the client's address.
   */
  static test(method: string, headers: TestHeaders = {}, body: Uint8Array | string = "", options: TestRequestOptions = {}): HttpRequest {
    const pairs = Array.isArray(headers) ? (headers as readonly (readonly [string, string])[]) : Object.entries(headers);
    const url = options.url ?? "https://example.com/";
    const at = url.indexOf("?");
    return new HttpRequest({
      method,
      url,
      query: at < 0 ? "" : url.slice(at + 1).split("#")[0]!,
      headers: pairs.map(([name, value]) => ({ name, value })),
      body: typeof body === "string" ? new TextEncoder().encode(body) : body,
      clientAddress: options.clientAddress ?? "203.0.113.7",
    });
  }

  /** The first value of the header (any case of `name`), or `undefined` when the request has none. */
  header(name: string): string | undefined {
    const n = name.toLowerCase();
    return this.headers.find((h) => h.name === n)?.value;
  }

  /** The first value of the query parameter `name`, decoded (`hub.challenge` of a URL check), or `undefined`. */
  queryValue(name: string): string | undefined {
    return new URLSearchParams(this.query).get(name) ?? undefined;
  }

  /** The body as UTF-8 text; a body that is not UTF-8 throws 400 `invalid`. */
  text(): string {
    try {
      return STRICT_UTF8.decode(this.body);
    } catch {
      throw invalid("the body is not UTF-8 text");
    }
  }

  /** The body parsed as JSON; a body that is not JSON throws 400 `invalid`. */
  json<T = unknown>(): T {
    try {
      return JSON.parse(STRICT_UTF8.decode(this.body)) as T;
    } catch {
      throw invalid("the body is not JSON");
    }
  }

  /**
   * The body's form fields: an urlencoded body, or the plain parts of a multipart one (file parts are left out). A
   * body of another type throws 415 `unsupported_media_type`; a multipart body without its boundary or that does not
   * parse, or a form past the limits (1,000 fields, 64 KiB a value, 8 KiB of a part's headers), 400 `invalid`.
   */
  form(): Form {
    const contentType = this.header("content-type") ?? "";
    const type = contentType.split(";")[0]!.trim().toLowerCase();
    let fields: [string, string][];
    if (type === "application/x-www-form-urlencoded") {
      // read as text lossily, as a form's fields are
      fields = [...new URLSearchParams(Buffer.from(this.body.buffer, this.body.byteOffset, this.body.byteLength).toString("utf8"))];
    } else if (type === "multipart/form-data") {
      const boundary = param(contentType, "boundary");
      if (!boundary) throw invalid("the multipart body names no boundary");
      fields = multipartFields(Buffer.from(this.body.buffer, this.body.byteOffset, this.body.byteLength), boundary);
    } else {
      throw new RpcError(415, "unsupported_media_type",
        `${type || "a body without a content type"} is not a form: send application/x-www-form-urlencoded or multipart/form-data`);
    }
    if (fields.length > FORM_MAX_FIELDS) throw invalid(`the form has more than ${FORM_MAX_FIELDS} fields`);
    for (const [name, value] of fields) {
      if (Buffer.byteLength(value) > FORM_MAX_VALUE) throw invalid(`the form field ${name} is longer than 64 KiB`);
    }
    return formOf(fields);
  }
}

function formOf(fields: readonly [string, string][]): Form {
  return Object.freeze({
    get: (name: string) => fields.find(([n]) => n === name)?.[1],
    getAll: (name: string) => fields.filter(([n]) => n === name).map(([, v]) => v),
  });
}

/** A parameter of a header value (`boundary` of `multipart/form-data; boundary="x"`), unquoted. */
function param(value: string, name: string): string | undefined {
  for (const part of value.split(";").slice(1)) {
    const eq = part.indexOf("=");
    if (eq < 0 || part.slice(0, eq).trim().toLowerCase() !== name) continue;
    const v = part.slice(eq + 1).trim();
    return v.startsWith('"') && v.endsWith('"') && v.length >= 2 ? v.slice(1, -1).replace(/\\(.)/g, "$1") : v;
  }
  return undefined;
}

/** The plain parts of a multipart body, in order: each part with a name and no file name. */
function multipartFields(body: Buffer, boundary: string): [string, string][] {
  const delimiter = Buffer.from(`--${boundary}`);
  const fields: [string, string][] = [];
  let at = body.indexOf(delimiter);
  if (at < 0) throw invalid("the multipart body has no part");
  for (;;) {
    at += delimiter.length;
    // the closing delimiter: `--boundary--`
    if (body[at] === 0x2d && body[at + 1] === 0x2d) return fields;
    // the rest of the delimiter's line (transport padding, then CRLF)
    const lineEnd = body.indexOf("\r\n", at);
    if (lineEnd < 0) throw invalid("the multipart body ends inside a part");
    const start = lineEnd + 2;
    const next = body.indexOf(Buffer.concat([Buffer.from("\r\n"), delimiter]), start);
    if (next < 0) throw invalid("the multipart body is not closed");
    const part = body.subarray(start, next);
    // a part without headers starts with its blank line
    const headLen = part[0] === 0x0d && part[1] === 0x0a ? 0 : part.indexOf("\r\n\r\n");
    if (headLen < 0) throw invalid("a part of the multipart body has no end of its headers");
    if (headLen > FORM_MAX_PART_HEADERS) throw invalid("a part's headers are longer than 8 KiB");
    const head = part.subarray(0, headLen).toString("utf8");
    const content = part.subarray(headLen === 0 ? 2 : headLen + 4);
    let disposition = "";
    for (const line of head.split("\r\n")) {
      const colon = line.indexOf(":");
      if (colon > 0 && line.slice(0, colon).trim().toLowerCase() === "content-disposition") disposition = line.slice(colon + 1).trim();
    }
    const name = param(disposition, "name");
    const isFile = param(disposition, "filename") !== undefined || param(disposition, "filename*") !== undefined;
    if (name !== undefined && !isFile) fields.push([name, content.toString("utf8")]);
    if (fields.length > FORM_MAX_FIELDS) throw invalid(`the form has more than ${FORM_MAX_FIELDS} fields`);
    at = next + 2;
  }
}

/**
 * The HTTP response a raw endpoint's handler answers, built in a chain:
 *
 *   return HttpResponse.ok();                                       // 200, no body
 *   return HttpResponse.status(400).text('bad signature');
 *   return HttpResponse.ok().json({ received: true });
 *   return HttpResponse.redirect('https://example.com/thanks');     // 303 to a page
 *   return HttpResponse.ok().header('cache-control', 'no-store').html('<p>Thank you</p>');
 *
 * Each call returns a new response. The platform sends only the headers a response on a shared address may carry
 * (`content-*`, `cache-control`, `etag`, `last-modified`, `expires`, `vary`, `location`, `retry-after`,
 * `www-authenticate`, `access-control-*`, `x-*`) and drops the rest, `set-cookie` among them; it adds
 * `x-content-type-options: nosniff`, and `content-security-policy: sandbox` on a body that is not JSON (an HTML page
 * shows, its scripts do not run). A redirect goes to an absolute `https://` URL or a path of the same endpoint. The
 * answer to a caller without a token is at most 1 MiB.
 */
export class HttpResponse {
  private constructor(
    /** The status, 200 … 599. */
    readonly status: number,
    /** The headers, in order; a name may repeat. */
    readonly headers: readonly HttpHeader[],
    /** The body. */
    readonly bytes: Uint8Array,
  ) {}

  /** 200 with no body. */
  static ok(): HttpResponse {
    return new HttpResponse(200, [], new Uint8Array());
  }

  /** The status (an integer, 200 … 599) with no body; anything else throws. */
  static status(code: number): HttpResponse {
    if (!Number.isInteger(code) || code < 200 || code > 599) throw new RangeError(`HttpResponse.status: ${code} is not a status of 200 … 599`);
    return new HttpResponse(code, [], new Uint8Array());
  }

  /** 303 See Other to `url` (an absolute `https://` URL, or a path of the same endpoint): where a form lands. */
  static redirect(url: string): HttpResponse {
    return new HttpResponse(303, [{ name: "location", value: url }], new Uint8Array());
  }

  /** Adds a header, its name lower-cased (after the ones it has; a name may repeat). */
  header(name: string, value: string): HttpResponse {
    return new HttpResponse(this.status, [...this.headers, { name: name.toLowerCase(), value }], this.bytes);
  }

  /** The body as text, `content-type: text/plain; charset=utf-8`. */
  text(s: string): HttpResponse {
    return this.body("text/plain; charset=utf-8", s);
  }

  /** The body as JSON (a bigint as a string), `content-type: application/json`. */
  json(value: unknown): HttpResponse {
    return this.body("application/json", stringify(value));
  }

  /** The body as HTML, `content-type: text/html; charset=utf-8`. */
  html(s: string): HttpResponse {
    return this.body("text/html; charset=utf-8", s);
  }

  /** The body (bytes, or text as UTF-8) and its content type, in place of any earlier body and content type. */
  body(contentType: string, bytes: Uint8Array | string): HttpResponse {
    const headers = this.headers.filter((h) => h.name !== "content-type");
    headers.push({ name: "content-type", value: contentType });
    return new HttpResponse(this.status, headers, typeof bytes === "string" ? new TextEncoder().encode(bytes) : bytes);
  }
}

// Webhook signatures: the HMAC a sender computes over the exact body with a shared secret, checked in constant time.
import { createHmac, timingSafeEqual } from "node:crypto";

/** The hash of the HMAC. */
export type HmacAlg = "sha1" | "sha256" | "sha512";
/** How the signature is written. */
export type SigEncoding = "hex" | "base64";

export interface VerifyHmacOptions {
  /** Default `sha256`. */
  alg?: HmacAlg;
  /** The shared secret (text as UTF-8, or bytes). */
  secret: string | Uint8Array;
  /** The signed bytes, exactly as they came (`req.body`), or text as UTF-8. */
  body: Uint8Array | string;
  /** The signature the sender sent (`req.header('x-signature')`); missing is never valid. */
  signature: string | undefined | null;
  /** Default `hex` (either case); `base64` with or without its padding. */
  encoding?: SigEncoding;
  /** A prefix the sender writes before the signature (`sha256=`), taken off before comparing; without it, invalid. */
  prefix?: string;
}

const HEX = /^(?:[0-9a-fA-F]{2})+$/;
const BASE64 = /^[A-Za-z0-9+/]+={0,2}$/;

/**
 * Whether `signature` is the HMAC of `body` under `secret`, compared in constant time: a webhook's handler checks it
 * before it trusts the body. Never throws: a missing, malformed or wrong signature is `false`.
 *
 *   const ok = verifyHmac({ secret: paymentSecret.expose(), body: req.body,
 *     signature: req.header('x-signature'), prefix: 'sha256=' });
 *   if (!ok) return HttpResponse.status(400).text('bad signature');
 */
export function verifyHmac(options: VerifyHmacOptions): boolean {
  const { secret, body, prefix } = options;
  const alg = options.alg ?? "sha256";
  const encoding = options.encoding ?? "hex";
  if (alg !== "sha1" && alg !== "sha256" && alg !== "sha512") return false;
  let signature = options.signature;
  if (typeof signature !== "string") return false;
  signature = signature.trim();
  if (prefix) {
    if (!signature.startsWith(prefix)) return false;
    signature = signature.slice(prefix.length);
  }
  let given: Buffer;
  if (encoding === "hex") {
    if (!HEX.test(signature)) return false;
    given = Buffer.from(signature, "hex");
  } else if (encoding === "base64") {
    // at most the padding the data needs (none past a full group)
    const data = signature.replace(/=+$/, "");
    if (!BASE64.test(signature) || data.length % 4 === 1 || signature.length - data.length > (4 - (data.length % 4)) % 4) return false;
    given = Buffer.from(data, "base64");
    // the canonical encoding only: no stray bits in the last symbol
    if (given.toString("base64").replace(/=+$/, "") !== data) return false;
  } else {
    return false;
  }
  let expected: Buffer;
  try {
    expected = createHmac(alg, typeof secret === "string" ? Buffer.from(secret, "utf8") : secret)
      .update(typeof body === "string" ? Buffer.from(body, "utf8") : body)
      .digest();
  } catch {
    return false;
  }
  return given.length === expected.length && timingSafeEqual(given, expected);
}

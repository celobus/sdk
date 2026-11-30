// Public endpoints: raw endpoints (descriptor, dispatch, HttpRequest and its form, HttpResponse), public typed
// endpoints (descriptor and checks), the anonymous caller, the request facts and verifyHmac (RFC 4231, RFC 2202).
import assert from "node:assert/strict";
import { createHmac } from "node:crypto";
import { test } from "node:test";
import { HttpRequest, HttpResponse, endpoint, plugin, raw, role, t, testCtx, verifyHmac } from "../dist/index.js";
import { dispatch } from "../dist/serve.js";
import { createLogger, sink } from "../dist/log.js";

sink.write = () => {};

const seen = [];
const paymentHook = raw({
  auth: "public",
  methods: ["POST", "GET"],
  description: "Payment events from the provider.",
  timeout: "5s",
  async handler(ctx, req) {
    seen.push({ ctx, req });
    if (req.method === "GET") return HttpResponse.ok().text(new URLSearchParams(req.query).get("challenge") ?? "");
    if (!verifyHmac({ secret: "s3cret", body: req.body, signature: req.header("X-Signature"), prefix: "sha256=" })) {
      return HttpResponse.status(400).text("bad signature");
    }
    const ev = req.json();
    if (ev.redirect) return HttpResponse.redirect("https://example.com/thanks");
    if (ev.crash) throw new Error("boom");
    if (ev.notResponse) return { status: 200 };
    return HttpResponse.ok().header("x-trace", "a").header("x-trace", "b").json({ received: ev.id });
  },
});
const signup = raw({ async handler(_ctx, req) { return HttpResponse.ok().json(req.form().getAll("tag")); } });

const shop = plugin({
  id: "shop",
  version: "1.0.0",
  endpoints: {
    subscribe: endpoint({
      input: { email: t.text(), consent: t.bool() },
      output: { ok: t.bool(), anonymous: t.bool(), format: t.text(), address: t.text(), url: t.text() },
      auth: "public",
      handler: (ctx) => ({
        ok: true,
        anonymous: ctx.caller.kind === "anonymous" && ctx.caller.isAnonymous && !ctx.caller.isPerson,
        format: ctx.bodyFormat,
        address: ctx.clientAddress,
        url: ctx.requestUrl,
      }),
    }),
  },
  raw: { paymentHook, signup },
});

test("the descriptor writes contract 2, raw endpoints after the typed ones, public endpoints without scopes", () => {
  const d = shop.describe();
  assert.equal(d.contract, 2);
  assert.deepEqual(d.endpoints, [
    { name: "Subscribe", input: "SubscribeRequest", output: "SubscribeReply", description: "", auth: "public", roles: [], scopes: [], idempotency: "off", timeout_ms: 30000 },
    { name: "PaymentHook", input: "", output: "", description: "Payment events from the provider.", auth: "public", roles: [], scopes: [], idempotency: "off", timeout_ms: 5000, raw: true, methods: ["POST", "GET"] },
    // just POST is written as no list; a raw endpoint that is not public keeps the default scope
    { name: "Signup", input: "", output: "", description: "", auth: "user", roles: [], scopes: ["write"], idempotency: "off", timeout_ms: 30000, raw: true },
  ]);
  assert.equal("raw" in d.endpoints[0] || "methods" in d.endpoints[0], false, "a typed endpoint writes neither");
  assert.deepEqual(shop.check(), []);
});

test("declaration checks: public access, public files, raw shape, names", () => {
  const clerk = role({});
  const codes = (p) => p.check().map((e) => `${e.code} ${e.path}`);
  assert.deepEqual(codes(plugin({
    id: "shop", version: "1.0.0", roles: { clerk },
    endpoints: {
      a: endpoint({ input: {}, output: {}, auth: "public", roles: [clerk], handler: () => ({}) }),
      b: endpoint({ input: {}, output: {}, auth: "public", scopes: ["read"], handler: () => ({}) }),
      c: endpoint({ input: { doc: t.file() }, output: {}, auth: "public", handler: () => ({}) }),
      d: endpoint({ input: { inner: t.message("Inner", { doc: t.file() }) }, output: {}, auth: "public", handler: () => ({}) }),
      e: endpoint({ input: { doc: t.file() }, output: {}, handler: () => ({}) }),
      f: endpoint({ input: {}, output: {}, auth: "public", readOnly: true, handler: () => ({}) }),
      k: endpoint({ input: {}, output: {}, auth: "public", scopes: [], handler: () => ({}) }),
    },
    raw: {
      g: raw({ auth: "public", roles: [clerk], handler: () => HttpResponse.ok() }),
      h: raw({ methods: [], handler: () => HttpResponse.ok() }),
      i: raw({ methods: ["post", "TRACE", "GET", "GET"], handler: () => HttpResponse.ok() }),
      a: raw({ handler: () => HttpResponse.ok() }),
      j: raw({ handler: () => HttpResponse.ok(), input: {} }),
    },
  })), [
    "E_ENDPOINT_PUBLIC_ACCESS endpoints.a.roles",
    "E_ENDPOINT_PUBLIC_ACCESS endpoints.b.scopes",
    "E_ENDPOINT_PUBLIC_ACCESS endpoints.k.scopes",
    "E_ENDPOINT_PUBLIC_FILES endpoints.c.input",
    "E_ENDPOINT_PUBLIC_FILES endpoints.d.input",
    "E_ENDPOINT_PUBLIC_ACCESS raw.g.roles",
    "E_ENDPOINT_RAW_SHAPE raw.h.methods",
    "E_ENDPOINT_RAW_SHAPE raw.i.methods[0]",
    "E_ENDPOINT_RAW_SHAPE raw.i.methods[1]",
    "E_ENDPOINT_DUP raw.a",
    "E_OPTION_UNKNOWN raw.j.input",
  ]);
  assert.deepEqual(codes(plugin({ id: "shop", version: "1.0.0", raw: { x: { handler: () => HttpResponse.ok() } } })), ["E_SCHEMA raw.x"]);
});

test("a method named twice is taken once, in the declared order; a raw endpoint that is not public carries roles and scopes", () => {
  const clerk = role({});
  const p = plugin({
    id: "shop", version: "1.0.0", roles: { clerk },
    raw: {
      hook: raw({ methods: ["GET", "POST", "GET", "POST"], handler: () => HttpResponse.ok() }),
      post: raw({ methods: ["POST", "POST"], handler: () => HttpResponse.ok() }),
      guarded: raw({ roles: [clerk], scopes: ["read"], handler: () => HttpResponse.ok() }),
    },
  });
  assert.deepEqual(p.check(), []);
  const [hook, post, guarded] = p.describe().endpoints;
  assert.deepEqual(hook.methods, ["GET", "POST"]);
  assert.equal("methods" in post, false, "POST alone is the default, written as no list");
  assert.deepEqual([guarded.roles, guarded.scopes], [["clerk"], ["read"]]);
});

const model = { id: "shop", version: "1.0.0", depends: [], resolved: shop.model(), log: createLogger({ plugin: "shop" }) };
const routes = new Map(model.resolved.endpoints.map((ep) => [`/shop.v1.Shop/${ep.name}`, ep]));
const session = { syscall: async () => { throw new Error("unexpected syscall"); }, invalidate: () => {} };
const anonymous = { userId: "", kind: "ANONYMOUS", displayName: "", roles: [], groups: [], scopes: [] };

const send = (name, { method = "POST", headers = [], body = "", query = "", url = "", principal = anonymous, ...rest } = {}) =>
  dispatch(model, routes, session, {
    id: "7", method, path: `/shop.v1.Shop/${name}`, query, headers, body: Buffer.from(body), principal,
    clientAddress: "198.51.100.4", url, ...rest,
  });

const sign = (body) => "sha256=" + createHmac("sha256", "s3cret").update(body).digest("hex");

test("a raw POST: the handler gets the request as it came and its response goes out as built", async () => {
  seen.length = 0;
  const body = '{"id":"evt_1"}';
  const r = await send("PaymentHook", {
    headers: [{ name: "Content-Type", value: "application/json" }, { name: "X-Signature", value: sign(body) }, { name: "accept", value: "a" }, { name: "accept", value: "b" }],
    body,
    url: "https://hooks.example.com/w/acme/p/shop/shop.v1.Shop/PaymentHook?x=1",
    query: "x=1",
  });
  assert.equal(r.status, 200);
  assert.deepEqual(r.headers, [{ name: "x-trace", value: "a" }, { name: "x-trace", value: "b" }, { name: "content-type", value: "application/json" }]);
  assert.deepEqual(JSON.parse(r.body.toString()), { received: "evt_1" });
  const { ctx, req } = seen[0];
  assert.equal(req.method, "POST");
  assert.equal(req.url, "https://hooks.example.com/w/acme/p/shop/shop.v1.Shop/PaymentHook?x=1");
  assert.equal(req.query, "x=1");
  assert.equal(req.clientAddress, "198.51.100.4");
  assert.equal(req.header("content-type"), "application/json");
  assert.deepEqual(req.headers.filter((h) => h.name === "accept").map((h) => h.value), ["a", "b"]);
  assert.equal(req.text(), body);
  assert.ok(req.body instanceof Uint8Array);
  // the anonymous caller: never the system context
  assert.equal(ctx.caller.kind, "anonymous");
  assert.equal(ctx.caller.isAnonymous, true);
  assert.equal(ctx.caller.userId, undefined);
  assert.throws(() => ctx.caller.user(), { code: "unauthenticated" });
  assert.equal(ctx.clientAddress, "198.51.100.4");
  assert.equal(ctx.requestUrl, "https://hooks.example.com/w/acme/p/shop/shop.v1.Shop/PaymentHook?x=1");
  assert.equal(ctx.bodyFormat, "unspecified");

  const bad = await send("PaymentHook", { headers: [{ name: "x-signature", value: "sha256=00" }], body });
  assert.equal(bad.status, 400);
  assert.equal(bad.body.toString(), "bad signature");
  assert.deepEqual(bad.headers, [{ name: "content-type", value: "text/plain; charset=utf-8" }]);

  const redirect = await send("PaymentHook", { headers: [{ name: "x-signature", value: sign('{"redirect":true}') }], body: '{"redirect":true}' });
  assert.equal(redirect.status, 303);
  assert.deepEqual(redirect.headers, [{ name: "location", value: "https://example.com/thanks" }]);
});

test("a raw GET echoes a challenge; a method it does not take is 405 with allow", async () => {
  const r = await send("PaymentHook", { method: "GET", query: "challenge=abc123" });
  assert.equal(r.status, 200);
  assert.equal(r.body.toString(), "abc123");
  const put = await send("PaymentHook", { method: "PUT" });
  assert.equal(put.status, 405);
  assert.deepEqual(put.headers.find((h) => h.name === "allow"), { name: "allow", value: "POST, GET" });
  assert.equal((await send("Signup", { method: "GET" })).status, 405);
});

test("a raw handler's errors answer as a typed endpoint's; an answer that is not an HttpResponse is 500", async () => {
  const crash = await send("PaymentHook", { headers: [{ name: "x-signature", value: sign('{"crash":1}') }], body: '{"crash":1}' });
  assert.equal(crash.status, 500);
  assert.equal(JSON.parse(crash.body.toString()).code, "internal");
  const notJson = await send("PaymentHook", { headers: [{ name: "x-signature", value: sign("{oops") }], body: "{oops" });
  assert.equal(notJson.status, 400);
  assert.equal(JSON.parse(notJson.body.toString()).code, "invalid");
  const plain = await send("PaymentHook", { headers: [{ name: "x-signature", value: sign('{"notResponse":1}') }], body: '{"notResponse":1}' });
  assert.equal(plain.status, 500);
});

test("a public typed endpoint: the anonymous caller, the body format and the request facts", async () => {
  const r = await send("Subscribe", {
    headers: [{ name: "content-type", value: "application/json" }],
    body: '{"email":"a@example.com","consent":true}',
    bodyFormat: "FORM_URLENCODED",
    url: "https://api.example.com/w/acme/p/shop/shop.v1.Shop/Subscribe",
  });
  assert.equal(r.status, 200);
  assert.deepEqual(JSON.parse(r.body.toString()), {
    ok: true, anonymous: true, format: "form-urlencoded", address: "198.51.100.4", url: "https://api.example.com/w/acme/p/shop/shop.v1.Shop/Subscribe",
  });
  const member = { userId: "u1", kind: "PERSON", displayName: "Sarah", roles: ["workspace.member"], groups: [], scopes: [] };
  const signedIn = JSON.parse((await send("Subscribe", { body: "{}", principal: member, bodyFormat: "JSON" })).body.toString());
  assert.equal(signedIn.anonymous, false);
  assert.equal(signedIn.format, "json");
  // typed endpoints stay POST and JSON
  assert.equal((await send("Subscribe", { method: "GET" })).status, 405);
  assert.equal((await send("Subscribe", { headers: [{ name: "content-type", value: "application/x-www-form-urlencoded" }], body: "email=a" })).status, 415);
});

test("HttpRequest.form(): urlencoded, multipart plain parts (files left out), anything else is invalid", async () => {
  const url = HttpRequest.test("POST", { "content-type": "application/x-www-form-urlencoded; charset=utf-8" }, "tag=a&tag=b+c&email=x%40example.com&empty=");
  const f = url.form();
  assert.deepEqual(f.getAll("tag"), ["a", "b c"]);
  assert.equal(f.get("email"), "x@example.com");
  assert.equal(f.get("empty"), "");
  assert.equal(f.get("nope"), undefined);
  assert.deepEqual(f.getAll("nope"), []);

  const body = [
    "preamble",
    "--XyZ",
    'Content-Disposition: form-data; name="email"',
    "",
    "a@example.com",
    "--XyZ",
    'Content-Disposition: form-data; name="doc"; filename="a.txt"',
    "Content-Type: text/plain",
    "",
    "file bytes",
    "--XyZ",
    'content-disposition: form-data; name="note"',
    "",
    "two\r\nlines",
    "--XyZ",
    'Content-Disposition: form-data; name="tag"',
    "",
    "x",
    "--XyZ",
    'Content-Disposition: form-data; name="tag"',
    "",
    "y",
    "--XyZ--",
    "",
  ].join("\r\n");
  const multi = HttpRequest.test("POST", [["Content-Type", 'multipart/form-data; boundary="XyZ"']], body).form();
  assert.equal(multi.get("email"), "a@example.com");
  assert.equal(multi.get("doc"), undefined);
  assert.equal(multi.get("note"), "two\r\nlines");
  assert.deepEqual(multi.getAll("tag"), ["x", "y"]);

  assert.throws(() => HttpRequest.test("POST", { "content-type": "application/json" }, "{}").form(), { code: "unsupported_media_type", status: 415 });
  assert.throws(() => HttpRequest.test("POST", {}, "a=1").form(), { code: "unsupported_media_type" });
  assert.throws(() => HttpRequest.test("POST", { "content-type": "multipart/form-data" }, body).form(), { code: "invalid" });
  assert.throws(() => HttpRequest.test("POST", { "content-type": "multipart/form-data; boundary=XyZ" }, "--XyZ\r\nname: a\r\n").form(), { code: "invalid" });
  const many = Array.from({ length: 1001 }, (_, i) => `f${i}=1`).join("&");
  assert.throws(() => HttpRequest.test("POST", { "content-type": "application/x-www-form-urlencoded" }, many).form(), { code: "invalid" });

  // through dispatch: a raw endpoint parses its own form
  const r = await send("Signup", {
    headers: [{ name: "content-type", value: "application/x-www-form-urlencoded" }],
    body: "tag=1&tag=2",
    principal: { userId: "u1", kind: "PERSON", displayName: "Sarah", roles: [], groups: [], scopes: [] },
  });
  assert.deepEqual(JSON.parse(r.body.toString()), ["1", "2"]);
});

test("HttpRequest.test: method, headers, body, the URL's query and the client address", () => {
  const req = HttpRequest.test("get", { "X-Token": "t" }, new Uint8Array([1, 2]), { url: "https://example.com/hook?challenge=c1", clientAddress: "2001:db8::1" });
  assert.equal(req.method, "GET");
  assert.equal(req.header("x-token"), "t");
  assert.equal(req.header("X-TOKEN"), "t");
  assert.deepEqual(req.headers, [{ name: "x-token", value: "t" }]);
  assert.deepEqual([...req.body], [1, 2]);
  assert.equal(req.query, "challenge=c1");
  assert.equal(req.clientAddress, "2001:db8::1");
  assert.equal(HttpRequest.test("POST").clientAddress, "203.0.113.7");
  assert.deepEqual(HttpRequest.test("POST", {}, '{"a":1}').json(), { a: 1 });
  const check = HttpRequest.test("GET", {}, "", { url: "https://example.com/hook?hub.challenge=a%20b+c&x=1#top" });
  assert.equal(check.queryValue("hub.challenge"), "a b c");
  assert.equal(check.queryValue("nope"), undefined);
  // a body that is not UTF-8 is not text
  const bytes = HttpRequest.test("POST", {}, new Uint8Array([0xff, 0xfe]));
  assert.throws(() => bytes.text(), { code: "invalid", status: 400 });
  assert.throws(() => bytes.json(), { code: "invalid" });
});

test("HttpResponse builders: each call returns a new response; body replaces the content type", () => {
  const base = HttpResponse.status(201);
  const withHeader = base.header("Cache-Control", "no-store");
  assert.notEqual(base, withHeader);
  assert.deepEqual(base.headers, []);
  const html = withHeader.html("<p>Thanks</p>");
  assert.equal(html.status, 201);
  assert.deepEqual(html.headers, [{ name: "cache-control", value: "no-store" }, { name: "content-type", value: "text/html; charset=utf-8" }]);
  const bytes = html.body("application/octet-stream", new Uint8Array([9]));
  assert.deepEqual(bytes.headers.map((h) => h.value), ["no-store", "application/octet-stream"]);
  assert.deepEqual([...bytes.bytes], [9]);
  assert.equal(Buffer.from(HttpResponse.ok().json({ n: 5n }).bytes).toString(), '{"n":"5"}');
  assert.equal(HttpResponse.ok().status, 200);
  assert.equal(HttpResponse.ok().bytes.length, 0);
  assert.throws(() => HttpResponse.status(102), RangeError);
  assert.throws(() => HttpResponse.status(600), RangeError);
  assert.throws(() => HttpResponse.status(200.5), RangeError);
});

test("testCtx: an anonymous caller and the request facts", () => {
  const ctx = testCtx(shop, { caller: "anonymous", clientAddress: "192.0.2.1", requestUrl: "https://x.example/h", bodyFormat: "form-multipart" });
  assert.equal(ctx.caller.kind, "anonymous");
  assert.equal(ctx.caller.isAnonymous, true);
  assert.deepEqual(ctx.caller.roles, []);
  assert.equal(ctx.clientAddress, "192.0.2.1");
  assert.equal(ctx.requestUrl, "https://x.example/h");
  assert.equal(ctx.bodyFormat, "form-multipart");
  const system = testCtx(shop);
  assert.equal(system.caller.kind, "system");
  assert.equal(system.caller.isAnonymous, false);
  assert.equal(system.clientAddress, "");
  assert.equal(system.requestUrl, "");
  assert.equal(system.bodyFormat, "unspecified");
});

// RFC 4231 (HMAC-SHA-256, HMAC-SHA-512) and RFC 2202 (HMAC-SHA-1) test cases
const hex = (s) => Buffer.from(s, "hex");
const VECTORS = [
  // RFC 4231 case 1
  { key: hex("0b".repeat(20)), data: Buffer.from("Hi There"),
    sha256: "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7",
    sha512: "87aa7cdea5ef619d4ff0b4241a1d6cb02379f4e2ce4ec2787ad0b30545e17cdedaa833b7d6b8a702038b274eaea3f4e4be9d914eeb61f1702e696c203a126854" },
  // RFC 4231 case 2
  { key: Buffer.from("Jefe"), data: Buffer.from("what do ya want for nothing?"),
    sha256: "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843",
    sha512: "164b7a7bfcf819e2e395fbe73b56e0a387bd64222e831fd610270cd7ea2505549758bf75c05a994a6d034f65f8f0e6fdcaeab1a34d4a6b4b636e070a38bce737" },
  // RFC 4231 case 3
  { key: hex("aa".repeat(20)), data: hex("dd".repeat(50)),
    sha256: "773ea91e36800e46854db8ebd09181a72959098b3ef8c122d9635514ced565fe",
    sha512: "fa73b0089d56a284efb0f0756c890be9b1b5dbdd8ee81a3655f83e33b2279d39bf3e848279a722c806b485a47e67c807b946a337bee8942674278859e13292fb" },
  // RFC 4231 case 6: a key longer than the block
  { key: hex("aa".repeat(131)), data: Buffer.from("Test Using Larger Than Block-Size Key - Hash Key First"),
    sha256: "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54",
    sha512: "80b24263c7c1a3ebb71493c1dd7be8b49b46d1f41b4aeec1121b013783f8f3526b56d037e05f2598bd0fd2215d6a1e5295e64f73f63f0aec8b915a985d786598" },
];
const SHA1 = [
  // RFC 2202 cases 1 and 2
  { key: hex("0b".repeat(20)), data: Buffer.from("Hi There"), mac: "b617318655057264e28bc0b6fb378c8ef146be00" },
  { key: Buffer.from("Jefe"), data: Buffer.from("what do ya want for nothing?"), mac: "effcdf6ae5eb2fa2d27416d5f184df9c259a7c79" },
];

test("verifyHmac: the RFC 4231 and RFC 2202 vectors, in hex and base64, with a prefix", () => {
  for (const [i, v] of VECTORS.entries()) {
    assert.equal(verifyHmac({ secret: v.key, body: v.data, signature: v.sha256 }), true, `sha256 case ${i}`);
    assert.equal(verifyHmac({ alg: "sha256", secret: v.key, body: v.data, signature: v.sha256.toUpperCase(), encoding: "hex" }), true);
    assert.equal(verifyHmac({ alg: "sha512", secret: v.key, body: v.data, signature: v.sha512 }), true, `sha512 case ${i}`);
    assert.equal(verifyHmac({ alg: "sha512", secret: v.key, body: v.data, signature: hex(v.sha512).toString("base64"), encoding: "base64" }), true);
    assert.equal(verifyHmac({ alg: "sha512", secret: v.key, body: v.data, signature: hex(v.sha512).toString("base64").replace(/=+$/, ""), encoding: "base64" }), true, "unpadded");
    assert.equal(verifyHmac({ secret: v.key, body: v.data, signature: ` ${v.sha256}\n` }), true, "trimmed");
    assert.equal(verifyHmac({ alg: "sha256", secret: v.key, body: v.data, signature: `sha256=${v.sha256}`, prefix: "sha256=" }), true);
    // the wrong hash, a changed body, a flipped digit
    assert.equal(verifyHmac({ alg: "sha512", secret: v.key, body: v.data, signature: v.sha256 }), false);
    assert.equal(verifyHmac({ secret: v.key, body: Buffer.concat([v.data, Buffer.from("x")]), signature: v.sha256 }), false);
    const flipped = (v.sha256[0] === "0" ? "1" : "0") + v.sha256.slice(1);
    assert.equal(verifyHmac({ secret: v.key, body: v.data, signature: flipped }), false);
  }
  for (const v of SHA1) {
    assert.equal(verifyHmac({ alg: "sha1", secret: v.key, body: v.data, signature: v.mac }), true);
    assert.equal(verifyHmac({ alg: "sha1", secret: v.key, body: v.data, signature: hex(v.mac).toString("base64"), encoding: "base64" }), true);
  }
  // text secret and body read as UTF-8
  assert.equal(verifyHmac({ secret: "Jefe", body: "what do ya want for nothing?", signature: VECTORS[1].sha256 }), true);
});

// The edge cases every SDK's helper answers the same (key "Jefe", the RFC 4231 data); the Rust and C# tests hold the
// same list.
const S256 = "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM=";
const S512 = "Fkt6e/z4GeLjlfvnO1bgo4e9ZCIugx/WECcM1+olBVSXWL91wFqZSm0DT2X48Ob9yuqxo01Ka0tjbgcKOLznNw==";
const H256 = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
const EDGE_CASES = [
  ["sha256", S256, "base64", undefined, true],
  ["sha256", "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM", "base64", undefined, true],
  ["sha256", "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEM==", "base64", undefined, false],
  ["sha512", S512, "base64", undefined, true],
  ["sha512", S512.slice(0, -1), "base64", undefined, true],
  ["sha512", S512.slice(0, -2), "base64", undefined, true],
  ["sha512", S512 + "=", "base64", undefined, false],
  ["sha256", "W9zBRr9gdU5qBCQm CJV1x1oAPwidJzmDnexYuWTsOEM=", "base64", undefined, false],
  ["sha512", S512.replaceAll("/", "_").replaceAll("+", "-"), "base64", undefined, false],
  ["sha256", ` \t${S256}\r\n`, "base64", undefined, true],
  ["sha256", `v1=${S256}`, "base64", "v1=", true],
  ["sha256", H256, "hex", undefined, true],
  ["sha256", H256.toUpperCase(), "hex", undefined, true],
  ["sha256", `  ${H256}  `, "hex", undefined, true],
  ["sha256", `${H256.slice(0, 32)} ${H256.slice(32)}`, "hex", undefined, false],
  ["sha256", H256.slice(1), "hex", undefined, false],
  ["sha256", H256, "hex", "", true],
  ["sha256", `sha256=${H256}`, "hex", "sha256=", true],
  ["sha256", ` sha256=${H256} `, "hex", "sha256=", true],
  ["sha256", `sha256= ${H256}`, "hex", "sha256=", false],
  ["sha256", `SHA256=${H256}`, "hex", "sha256=", false],
  ["sha256", H256, "hex", "sha256=", false],
  ["sha256", "sha256=", "hex", "sha256=", false],
  ["sha256", "", "base64", undefined, false],
  ["sha256", "=", "base64", undefined, false],
  // the last symbol's unused bits set: not the canonical encoding
  ["sha256", "W9zBRr9gdU5qBCQmCJV1x1oAPwidJzmDnexYuWTsOEN=", "base64", undefined, false],
];

test("verifyHmac answers the shared edge cases as the other SDKs do", () => {
  EDGE_CASES.forEach(([alg, signature, encoding, prefix, want], i) => {
    assert.equal(verifyHmac({ alg, secret: "Jefe", body: "what do ya want for nothing?", signature, encoding, prefix }), want, `case ${i}: ${JSON.stringify(signature)}`);
  });
});

test("verifyHmac never throws: missing, malformed or prefix-less signatures are false", () => {
  const v = VECTORS[1];
  for (const signature of [undefined, null, "", "zz", v.sha256.slice(0, 63), v.sha256 + "0", v.sha256 + "00", "sha256=" + v.sha256]) {
    assert.equal(verifyHmac({ secret: v.key, body: v.data, signature }), false, String(signature));
  }
  assert.equal(verifyHmac({ secret: v.key, body: v.data, signature: v.sha256, prefix: "sha256=" }), false, "the prefix is required when named");
  assert.equal(verifyHmac({ secret: v.key, body: v.data, signature: "not base64!", encoding: "base64" }), false);
  assert.equal(verifyHmac({ secret: v.key, body: v.data, signature: v.sha256, encoding: "base32" }), false);
  assert.equal(verifyHmac({ alg: "md5", secret: v.key, body: v.data, signature: v.sha256 }), false);
});

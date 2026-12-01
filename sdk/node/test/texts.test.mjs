// Texts the code builds: `text(key, en)`, `ctx.locale` and `ctx.text`, drawn as the web client draws plugin texts.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import * as grpc from "@grpc/grpc-js";
import { endpoint, job, plugin, t, testCtx, text, ui } from "../dist/index.js";
import { Catalogs, mergeDeclared } from "../dist/texts.js";
import { celldDefinition, dispatch } from "../dist/serve.js";
import { createLogger } from "../dist/log.js";

const here = path.dirname(fileURLToPath(import.meta.url));
const sdk = pathToFileURL(path.resolve(here, "../dist/index.js")).href;

test("ctx.text matches the shared vectors", () => {
  const vectors = JSON.parse(fs.readFileSync(path.resolve(here, "../../conformance/texts/vectors.json"), "utf8"));
  const catalogs = new Catalogs(vectors.catalogs);
  const failed = [];
  for (const c of vectors.cases) {
    const got = catalogs.render(c.locale, c.key, undefined, c.args);
    if (got !== c.text) failed.push(`${JSON.stringify(c)}\n  got ${JSON.stringify(got)}`);
  }
  assert.deepEqual(failed, []);
});

test("a declared text falls back to its own English; an unknown key is the key", () => {
  const none = new Catalogs();
  assert.equal(none.render("ru", "orders.count", "{n, plural, one {# order} other {# orders}}", { n: 21 }), "21 orders");
  assert.equal(none.render("", "orders.count", "{n, plural, one {# order} other {# orders}}", { n: 1 }), "1 order");
  assert.equal(none.render("en", "nope", undefined, {}), "nope");
  // a bigint counts and is drawn as a number, every digit kept
  assert.equal(none.render("en", "k", "{n}", { n: 9007199254740993n }), "9,007,199,254,740,993");
  assert.equal(none.render("en", "k", "{n, plural, one {# order} other {# orders}}", { n: 1n }), "1 order");
});

test("declared texts go into the English catalog: a texts-only document without a UI, next to a screen's texts", () => {
  const { ui: only, errors } = mergeDeclared(undefined, [{ key: "a.b", en: "A {n}" }, { key: "a.c", en: "C" }]);
  assert.deepEqual(errors, []);
  assert.deepEqual(only.texts, { en: { "a.b": "A {n}", "a.c": "C" } });
  assert.equal(typeof only.catalog, "number");
  const { ui: next, errors: none } = mergeDeclared({ catalog: 4, texts: { en: { "nav.all": "All" } } },
    [{ key: "a.b", en: "B" }, { key: "a.b", en: "B" }, { key: "nav.all", en: "All" }]);
  assert.deepEqual(none, []);
  assert.deepEqual(next.texts.en, { "nav.all": "All", "a.b": "B" });
});

test("a key with two English texts is E_I18N_DUPLICATE", () => {
  const twice = mergeDeclared(undefined, [{ key: "a.b", en: "B" }, { key: "a.b", en: "Bee" }]).errors;
  assert.deepEqual(twice.map((e) => [e.code, e.path]), [["E_I18N_DUPLICATE", "texts[a.b]"]]);
  const screen = mergeDeclared({ catalog: 4, texts: { en: { "nav.all": "All" } } }, [{ key: "nav.all", en: "Everything" }]).errors;
  assert.deepEqual(screen.map((e) => e.code), ["E_I18N_DUPLICATE"]);
  assert.match(screen[0].message, /a screen gives it "All"/);
});

// the texts this file declares: they reach every plugin of this process, as a plugin's modules' do
const ordersCount = text("orders.count", "{n, plural, one {# order} other {# orders}}");

const countRequest = t.message("CountRequest", { n: t.int() });
const countReply = t.message("CountReply", { text: t.text(), locale: t.text() });
const count = endpoint({
  input: countRequest,
  output: countReply,
  async handler(ctx, { n }) {
    return { text: ctx.text(ordersCount, { n }), locale: ctx.locale };
  },
});
const said = [];
const say = job({
  payload: { n: t.int() },
  async handler(ctx, { n }) {
    said.push({ locale: ctx.locale, text: ctx.text("orders.count", { n }) });
  },
});

test("a handler-only text reaches the descriptor; one used on a screen too is one text", () => {
  const p = plugin({ id: "orders", version: "1.0.0", endpoints: { count } });
  assert.deepEqual(p.describe().ui.texts, { en: { "orders.count": "{n, plural, one {# order} other {# orders}}" } });
  const S = ui.screenKey("orders", t.message("OrdersParams", {}));
  const screen = ui.screen(S, (s) => {
    s.title(ordersCount.arg("n", 3));
    return ui.divider();
  });
  const withUi = plugin({ id: "orders", version: "1.0.0", endpoints: { count }, ui: ui.define({ screens: [screen] }) });
  assert.deepEqual(withUi.check(), []);
  assert.deepEqual(withUi.describe().ui.texts.en, { "orders.count": "{n, plural, one {# order} other {# orders}}" });
});

test("ctx.locale is the request's language, canonical; en without one", async () => {
  const p = plugin({ id: "orders", version: "1.0.0", endpoints: { count } });
  const model = { id: "orders", version: "1.0.0", depends: [], resolved: p.model(), log: createLogger({ plugin: "orders" }), texts: p.catalogs().catalogs };
  const routes = new Map(model.resolved.endpoints.map((ep) => [`/orders.v1.Orders/${ep.name}`, ep]));
  const session = { syscall: () => Promise.reject(new Error("unexpected")), invalidate() {} };
  const call = async (locale, n) => {
    const r = await dispatch(model, routes, session, {
      id: "1", method: "POST", path: "/orders.v1.Orders/Count", query: "",
      headers: [{ name: "content-type", value: "application/json" }], body: Buffer.from(JSON.stringify({ n })), locale,
    });
    return JSON.parse(r.body.toString());
  };
  assert.deepEqual(await call("de", 1234), { text: "1.234 orders", locale: "de" });
  assert.deepEqual(await call("pt-br", 1), { text: "1 order", locale: "pt-BR" });
  assert.deepEqual(await call(undefined, 2), { text: "2 orders", locale: "en" });
  assert.deepEqual(await call("", 1), { text: "1 order", locale: "en" });
});

test("a job's run carries the workspace's language", async () => {
  const p = plugin({ id: "orders", version: "1.0.0", jobs: { say } });
  const socket = path.join(fs.mkdtempSync(path.join(os.tmpdir(), "celobus-")), "plugin.sock");
  const done = new Map();
  let session;
  let opened;
  const ready = new Promise((r) => (opened = r));
  const server = new grpc.Server();
  server.addService(celldDefinition().service, {
    Session(call) {
      session = call;
      call.on("data", (msg) => {
        if (msg.kind === "register") {
          call.write({ registered: { instanceId: "t-1" } });
          opened();
        } else if (msg.kind === "jobDone") done.get(msg.jobDone.runId)?.(msg.jobDone);
      });
      call.on("end", () => call.end());
    },
  });
  await new Promise((resolve, reject) => server.bindAsync(`unix:${socket}`, grpc.ServerCredentials.createInsecure(), (e) => (e ? reject(e) : resolve())));
  const stop = new AbortController();
  const served = p.serve({ argv: ["node", "main.js"], addr: `unix:${socket}`, signals: false, stop: stop.signal, drainMs: 2000 });
  await ready;
  const run = (runId, locale) => {
    const finished = new Promise((r) => done.set(runId, r));
    session.write({ jobRun: { runId, job: "say", attempt: 1, maxAttempts: 1, payload: JSON.stringify({ n: 1234 }), scheduledAtUnixMs: "0", timeoutMs: 10_000, requestId: "9", locale } });
    return finished;
  };
  await run("r-1", "ru");
  await run("r-2", "");
  stop.abort();
  await served;
  await new Promise((r) => server.tryShutdown(() => r()));
  assert.deepEqual(said, [{ locale: "ru", text: "1\u00a0234 orders" }, { locale: "en", text: "1,234 orders" }]);
});

test("the test context takes a locale and reads the plugin's locales' files", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "celobus-texts-"));
  fs.writeFileSync(path.join(root, "package.json"), JSON.stringify({ name: "orders", version: "1.2.3", type: "module" }));
  fs.mkdirSync(path.join(root, "dist"));
  fs.mkdirSync(path.join(root, "locales"));
  fs.writeFileSync(path.join(root, "locales/ru.yaml"), 'orders.count: "{n, plural, one {# zakaz} few {# zakaza} many {# zakazov} other {# zakaza}}"\n');
  fs.writeFileSync(path.join(root, "dist/main.mjs"), `import { plugin, testCtx, text } from ${JSON.stringify(sdk)};
const count = text("orders.count", "{n, plural, one {# order} other {# orders}}");
const p = plugin({ id: "orders", i18n: { locales: ["en", "ru"] } });
const out = [];
for (const n of [1, 2, 5, 21]) out.push(testCtx(p, { locale: "ru" }).text(count, { n }));
for (const n of [1, 2]) out.push(testCtx(p).text("orders.count", { n }));
out.push(testCtx(p, { locale: "ru" }).locale, testCtx(p).locale);
console.log(JSON.stringify(out));
`);
  const out = JSON.parse(execFileSync(process.execPath, [path.join(root, "dist/main.mjs")], { encoding: "utf8" }));
  assert.deepEqual(out, ["1 zakaz", "2 zakaza", "5 zakazov", "21 zakaz", "1 order", "2 orders", "ru", "en"]);
  // a test context of a plugin whose file is missing: the English, no error
  assert.equal(testCtx(plugin({ id: "orders", i18n: { locales: ["en", "es"] } }), { locale: "es" }).text(ordersCount, { n: 2 }), "2 orders");
});

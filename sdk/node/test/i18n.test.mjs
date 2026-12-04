// Locales: `plugin({ i18n })` and the catalogs of `locales/<tag>.yaml` merged into the descriptor's `ui.texts`.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { test } from "node:test";
import { fileURLToPath, pathToFileURL } from "node:url";
import { flattenCatalog, mergeCatalogs, readCatalogs } from "../dist/i18n.js";

const sdk = pathToFileURL(path.resolve(path.dirname(fileURLToPath(import.meta.url)), "../dist/index.js")).href;

const flat = (source) => {
  const { texts, errors } = flattenCatalog(source, "locales/es.yaml");
  return { texts: Object.fromEntries([...texts].map(([k, v]) => [k, v.text])), errors: errors.map((e) => [e.code, e.path]) };
};

const tmp = () => fs.mkdtempSync(path.join(os.tmpdir(), "celobus-i18n-"));

test("nested maps flatten to dotted keys, flat dotted keys stay, both mix in one file", () => {
  const { texts, errors } = flat(`
entity:
  order:
    title: Pedido
    column:
      status:
        title: Estado
        enum: { placed: Realizado, paid: Pagado }
"entity.order.column.status.enum.cancelled": Cancelado
orders.empty: Aún no hay pedidos.
nav:
  "shop.all": Todo
row_sub: "{customer} · {items, plural, one {# artículo} other {# artículos}}"
`);
  assert.deepEqual(errors, []);
  assert.deepEqual(texts, {
    "entity.order.title": "Pedido",
    "entity.order.column.status.title": "Estado",
    "entity.order.column.status.enum.placed": "Realizado",
    "entity.order.column.status.enum.paid": "Pagado",
    "entity.order.column.status.enum.cancelled": "Cancelado",
    "orders.empty": "Aún no hay pedidos.",
    "nav.shop.all": "Todo",
    row_sub: "{customer} · {items, plural, one {# artículo} other {# artículos}}",
  });
});

test("an empty file or one of comments has no texts; a key with no text is not translated yet", () => {
  assert.deepEqual(flat(""), { texts: {}, errors: [] });
  assert.deepEqual(flat("# nothing yet\n"), { texts: {}, errors: [] });
  assert.deepEqual(flat("orders:\n  title:\n  empty: Nada\nnav.shop: ~\n"), { texts: { "orders.empty": "Nada" }, errors: [] });
});

test("a number or a boolean as a key is its text as written", () => {
  assert.deepEqual(flat("error:\n  404: No encontrado\n  1.10: Uno\n").texts, { "error.404": "No encontrado", "error.1.10": "Uno" });
});

test("a key both nested and flat is an error at its second line", () => {
  const { errors } = flattenCatalog("orders:\n  title: Pedidos\norders.title: Pedidos\n", "locales/es.yaml");
  assert.deepEqual(errors.map((e) => [e.code, e.path]), [["E_I18N_YAML", "locales/es.yaml:3"]]);
  assert.match(errors[0].message, /orders\.title is given twice, nested and flat \(first on line 2\)/);
});

test("a value that is not a string is an error at its line", () => {
  assert.deepEqual(flat("a: Uno\ncount: 0\nok: true\nlist: [a, b]\n").errors, [
    ["E_I18N_YAML", "locales/es.yaml:2"],
    ["E_I18N_YAML", "locales/es.yaml:3"],
    ["E_I18N_YAML", "locales/es.yaml:4"],
  ]);
  const { errors } = flattenCatalog("count:\n  zero: 0\n", "locales/es.yaml");
  assert.match(errors[0].message, /the text of count\.zero is not a string but 0/);
});

test("malformed YAML, a document that is not a map and a key repeated in one map are errors", () => {
  assert.deepEqual(flat("a: {b: c\n").errors.map(([c]) => c), ["E_I18N_YAML"]);
  const bad = flattenCatalog("title: x\n  - y: : z\n", "locales/es.yaml").errors;
  assert.ok(bad.length > 0 && bad.every((e) => e.code === "E_I18N_YAML" && e.message.startsWith("not valid YAML")));
  assert.deepEqual(flat("- a\n- b\n").errors, [["E_I18N_YAML", "locales/es.yaml:1"]]);
  assert.deepEqual(flat("a: x\nb: y\na: z\n").errors, [["E_I18N_YAML", "locales/es.yaml:3"]]);
  assert.deepEqual(flat("[a]: x\n").errors, [["E_I18N_YAML", "locales/es.yaml:1"]]);
});

test("the registered locales: en from code, the others read from locales/<tag>.yaml", () => {
  const root = tmp();
  fs.mkdirSync(path.join(root, "locales"));
  fs.writeFileSync(path.join(root, "locales/es.yaml"), "orders:\n  title: Pedidos\n");
  fs.writeFileSync(path.join(root, "locales/pt-BR.yaml"), "orders.title: Pedidos\n");
  fs.writeFileSync(path.join(root, "locales/en.yaml"), "orders.title: never read\n");
  fs.writeFileSync(path.join(root, "locales/fr.yaml"), "orders.title: not registered\n");
  const { catalogs, errors } = readCatalogs({ defaultLocale: "en", locales: ["en", "es", "pt-BR"] }, root);
  assert.deepEqual(errors, []);
  assert.deepEqual(catalogs.map((c) => [c.tag, c.file, [...c.texts.keys()]]), [
    ["es", "locales/es.yaml", ["orders.title"]],
    ["pt-BR", "locales/pt-BR.yaml", ["orders.title"]],
  ]);
});

test("the locales' errors: the option, the tags and an unreadable file", () => {
  const root = tmp();
  const codes = (i18n, r = root) => readCatalogs(i18n, r).errors.map((e) => [e.code, e.path]);
  assert.deepEqual(codes({ locales: ["es"] }), [["E_I18N_LOCALE", "locales[es]"]]);
  assert.match(readCatalogs({ locales: ["es"] }, root).errors[0].message, /there is no such file/);
  fs.mkdirSync(path.join(root, "locales/de.yaml"), { recursive: true });
  assert.deepEqual(codes({ locales: ["de"] }), [["E_I18N_LOCALE", "locales[de]"]]);
  assert.deepEqual(codes({ defaultLocale: "es" }), [["E_I18N_LOCALE", "i18n.defaultLocale"]]);
  assert.deepEqual(codes({ locales: "es" }), [["E_I18N_LOCALE", "i18n.locales"]]);
  assert.deepEqual(codes({ locales: ["es-mx", "spanish!", "en", "en", 3] }), [
    ["E_I18N_LOCALE", "locales[es-mx]"],
    ["E_I18N_LOCALE", "locales[spanish!]"],
    ["E_I18N_LOCALE", "locales[en]"],
    ["E_I18N_LOCALE", "i18n.locales[4]"],
  ]);
  assert.match(readCatalogs({ locales: ["es-mx"] }, root).errors[0].help, /"es-MX"/);
  assert.deepEqual(codes({ locales: ["en"], fallback: "en" }), [["E_OPTION_UNKNOWN", "i18n.fallback"]]);
  // no package root: a registered locale can't be read; only en needs none
  const noRoot = (i18n) => readCatalogs(i18n, undefined).errors.map((e) => [e.code, e.path]);
  assert.deepEqual(noRoot({ locales: ["es"] }), [["E_I18N_LOCALE", "i18n.locales"]]);
  assert.deepEqual(noRoot({ defaultLocale: "en", locales: ["en"] }), []);
});

test("the catalogs join ui.texts; a key also given in code is an error", () => {
  const descriptor = { id: "orders", ui: { catalog: 5, screens: [], texts: { en: { a: "A", b: "B" }, es: { a: "A (es)" } } } };
  const catalog = (tag, entries) => ({
    tag,
    file: `locales/${tag}.yaml`,
    texts: new Map(entries.map(([k, text], i) => [k, { text, line: i + 1 }])),
  });
  const ok = mergeCatalogs(descriptor, [catalog("es", [["b", "B (es)"]]), catalog("de", [["a", "A (de)"]])]);
  assert.deepEqual(ok.errors, []);
  assert.deepEqual(ok.descriptor.ui.texts, { en: { a: "A", b: "B" }, es: { a: "A (es)", b: "B (es)" }, de: { a: "A (de)" } });
  assert.deepEqual(descriptor.ui.texts.es, { a: "A (es)" }, "the given descriptor is unchanged");
  const dup = mergeCatalogs(descriptor, [catalog("es", [["b", "B"], ["a", "A"]])]);
  assert.deepEqual(dup.errors.map((e) => [e.code, e.path]), [["E_I18N_DUPLICATE", "locales/es.yaml:2"]]);
  // a plugin without a UI gets a texts-only document; with nothing to translate, empty catalogs add nothing
  assert.deepEqual(mergeCatalogs({ id: "x" }, [catalog("es", [["a", "A"]])]).descriptor.ui, { catalog: 5, texts: { es: { a: "A" } } });
  assert.equal(mergeCatalogs({ id: "x" }, [catalog("es", [])]).descriptor.ui, undefined);
  // a registered locale with nothing translated yet gets its empty catalog, so its coverage shows
  const empty = mergeCatalogs(descriptor, [catalog("fr", []), catalog("es", [])]);
  assert.deepEqual(empty.descriptor.ui.texts, { en: { a: "A", b: "B" }, es: { a: "A (es)" }, fr: {} });
});

/** A plugin package in a temporary directory: package.json, main.mjs (the plugin), locales/. */
function pkg(main, locales = {}) {
  const root = tmp();
  fs.writeFileSync(path.join(root, "package.json"), JSON.stringify({ name: "orders", version: "1.2.3", type: "module" }));
  fs.mkdirSync(path.join(root, "dist"));
  fs.writeFileSync(path.join(root, "dist/main.mjs"), `import { plugin, ui, t, endpoint } from ${JSON.stringify(sdk)};\n${main}`);
  if (Object.keys(locales).length > 0) fs.mkdirSync(path.join(root, "locales"));
  for (const [tag, text] of Object.entries(locales)) fs.writeFileSync(path.join(root, `locales/${tag}.yaml`), text);
  return root;
}

const ordersPlugin = (texts) => `
const ping = endpoint({ input: t.message('PingRequest', {}), output: t.message('PingReply', {}), async handler() { return {}; } });
const S = ui.screenKey('orders', t.message('OrdersParams', {}));
const screen = ui.screen(S, (s) => { s.title(ui.text('orders.title', 'Orders')); return ui.divider(); });
await plugin({ id: 'orders', endpoints: { ping }, i18n: { defaultLocale: 'en', locales: ['en', 'es'] },
  ui: ui.define({ nav: [ui.nav(ui.text('nav.shop', 'Shop'), 'shopping-bag', [ui.entry(S, ui.text('nav.orders', 'All orders'))])], screens: [screen], texts: ${texts} }) }).serve();
`;

test("--describe reads locales/<tag>.yaml from the package root, whatever the working directory", () => {
  const root = pkg(ordersPlugin("{ es: { 'nav.shop': 'Tienda' } }"), { es: "nav:\n  orders: Todos los pedidos\norders.title: Pedidos\n" });
  const out = execFileSync(process.execPath, [path.join(root, "dist/main.mjs"), "--describe"], { cwd: os.tmpdir(), encoding: "utf8" });
  const d = JSON.parse(out);
  assert.equal(d.version, "1.2.3");
  assert.deepEqual(d.ui.texts.es, { "nav.shop": "Tienda", "nav.orders": "Todos los pedidos", "orders.title": "Pedidos" });
  assert.deepEqual(Object.keys(d.ui.texts.en).sort(), ["nav.orders", "nav.shop", "orders.title"]);
});

test("--describe fails with the file's errors (exit 2)", () => {
  const root = pkg(ordersPlugin("{ es: { 'orders.title': 'Pedidos' } }"), { es: "orders.title: Pedidos\ncount: 3\n" });
  const r = spawnSync(process.execPath, [path.join(root, "dist/main.mjs"), "--describe"], { cwd: root, encoding: "utf8" });
  assert.equal(r.status, 2);
  assert.match(r.stderr, /error\[E_I18N_DUPLICATE\] at locales\/es\.yaml:1: orders\.title of es is given both in code/);
  assert.match(r.stderr, /error\[E_I18N_YAML\] at locales\/es\.yaml:2: the text of count is not a string but 3/);
  const missing = pkg(ordersPlugin("{}"));
  const m = spawnSync(process.execPath, [path.join(missing, "dist/main.mjs"), "--describe"], { encoding: "utf8" });
  assert.equal(m.status, 2);
  assert.match(m.stderr, /error\[E_I18N_LOCALE\] at locales\[es\]: the texts of es: locales\/es\.yaml: there is no such file/);
});

test("serving and the test context do not refuse a missing catalog", async () => {
  const { plugin, endpoint, t } = await import(sdk);
  const ping = endpoint({ input: t.message("PingRequest", {}), output: t.message("PingReply", {}), async handler() { return {}; } });
  // es is registered but there is no locales/es.yaml anywhere: describing fails, the model to serve with does not
  const p = plugin({ id: "orders", version: "1.0.0", endpoints: { ping }, i18n: { locales: ["en", "es"] } });
  assert.deepEqual(p.model().errors, []);
  assert.deepEqual(p.check().map((e) => e.code), ["E_I18N_LOCALE"]);
});

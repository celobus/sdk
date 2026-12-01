// The locales of a plugin's texts (`plugin({ i18n })`). The text written in code is English: `ui.text(key, en)` puts
// it into the descriptor's `ui.texts.en`. Every other locale the plugin registers is a file `locales/<tag>.yaml` in
// its package root, read when the plugin describes itself (`--describe`, `plugin.describe()`, `plugin.check()`) and
// merged into `ui.texts[<tag>]` as a flat map of keys to texts. Serving reads them again, for `ctx.text` (texts.ts):
// `celobus plugin build` puts `locales/` in the package.
//
// A file is a map of keys to texts. Nested maps flatten to dotted keys, and flat dotted keys are allowed too, mixed
// in one file; both of these are the key `orders.title`:
//
//   orders:
//     title: Pedidos
//   "orders.empty": Aún no hay pedidos.
//
// A key with no text (`orders.title:`) is not translated yet: it is left out, and screens show its English.
import * as fs from "node:fs";
import * as path from "node:path";
import { isMap, isScalar, LineCounter, parseDocument, type Node as YamlNode, type YAMLMap } from "yaml";
import type { DescribeError, Descriptor } from "./descriptor.js";
import { optionProblems } from "./keys.js";
import { CATALOG } from "./ui.js";

/** `plugin({ i18n })`: the plugin's locales. */
export interface I18nOptions {
  /** The locale of the text written in code: `en` (the only one supported), also the default. */
  defaultLocale?: "en";
  /**
   * The plugin's locales as canonical language tags (`['en', 'es', 'pt-BR']`). The default locale's texts come from
   * code; each other locale's from `locales/<tag>.yaml` in the plugin's package root.
   */
  locales?: readonly string[];
}

/** The folder of the catalogs, in the plugin's package root. */
export const LOCALES_DIR = "locales";

/** The locale of the text written in code. */
const DEFAULT_LOCALE = "en";

/** A text of a catalog file and the line (from 1) it is written on. */
export interface CatalogText {
  text: string;
  line: number;
}

/** A locale's catalog: its file (relative to the package root) and its texts by flat key. */
export interface Catalog {
  tag: string;
  file: string;
  texts: Map<string, CatalogText>;
}

const yamlError = (at: string, message: string, help?: string): DescribeError =>
  ({ code: "E_I18N_YAML", path: at, message, ...(help ? { help } : {}) });

/**
 * A catalog file's texts by flat key: nested maps flattened to dotted keys, flat dotted keys taken as they are.
 * A key with no text is left out (not translated yet). `file` names the file in the errors (`locales/es.yaml:3`). An
 * empty file has no texts.
 */
export function flattenCatalog(source: string, file: string): { texts: Map<string, CatalogText>; errors: DescribeError[] } {
  const texts = new Map<string, CatalogText>();
  const errors: DescribeError[] = [];
  const lines = new LineCounter();
  const doc = parseDocument(source, { lineCounter: lines, uniqueKeys: true, prettyErrors: false });
  const lineOf = (offset: number | undefined) => (offset === undefined ? 0 : lines.linePos(offset).line);
  const at = (line: number) => (line > 0 ? `${file}:${line}` : file);
  if (doc.errors.length > 0) {
    for (const e of doc.errors) {
      errors.push(yamlError(at(lineOf(e.pos[0])), `not valid YAML: ${e.message.split("\n")[0]}`,
        "a catalog is a map of keys to texts; quote a text that starts with `{` or holds `: ` or ` #`"));
    }
    return { texts, errors };
  }
  const root = doc.contents as YamlNode | null;
  if (root === null || (isScalar(root) && root.value === null)) return { texts, errors };
  if (!isMap(root)) {
    errors.push(yamlError(at(lineOf(root.range?.[0])), "the file is not a map of keys to texts",
      "write `key: text` lines, nested (`orders:` then `  title: Pedidos`) or flat (`orders.title: Pedidos`)"));
    return { texts, errors };
  }
  const walk = (map: YAMLMap, prefix: string) => {
    for (const pair of map.items) {
      const k = pair.key as YamlNode | null;
      const line = lineOf(k?.range?.[0]);
      // a number or a boolean as a key is its text as written (`404: No encontrado`)
      const name = isScalar(k) && ["string", "number", "boolean"].includes(typeof k.value)
        ? (typeof k.value === "string" ? k.value : (k.source ?? String(k.value)))
        : undefined;
      if (name === undefined || name === "") {
        errors.push(yamlError(at(line), `a key${prefix ? ` under ${prefix}` : ""} is not a string`, "write a key as text: `orders.title: Pedidos`"));
        continue;
      }
      const key = prefix ? `${prefix}.${name}` : name;
      const v = pair.value as YamlNode | null;
      if (isMap(v)) {
        walk(v, key);
        continue;
      }
      if (v === null || (isScalar(v) && v.value === null)) continue; // not translated yet
      if (!isScalar(v) || typeof v.value !== "string") {
        const what = isScalar(v) ? `is not a string but ${JSON.stringify(v.value)}` : "is not a string";
        errors.push(yamlError(at(line), `the text of ${key} ${what}`, "a text is a string; quote one YAML reads otherwise: `count.zero: \"0\"`"));
        continue;
      }
      const before = texts.get(key);
      if (before !== undefined) {
        errors.push(yamlError(at(line), `${key} is given twice, nested and flat (first on line ${before.line})`, "keep one of them"));
        continue;
      }
      texts.set(key, { text: v.value, line });
    }
  };
  walk(root, "");
  return { texts, errors };
}

/**
 * Reads the catalogs of the locales `i18n` registers from `<root>/locales/<tag>.yaml` (`root`: the plugin's package
 * root, undefined when there is none), with the definition errors of `i18n` and of the files.
 */
export function readCatalogs(i18n: unknown, root: string | undefined): { catalogs: Catalog[]; errors: DescribeError[] } {
  const catalogs: Catalog[] = [];
  const errors: DescribeError[] = [];
  const locale = (p: string, message: string, help?: string) =>
    errors.push({ code: "E_I18N_LOCALE", path: p, message, ...(help ? { help } : {}) });
  if (typeof i18n !== "object" || i18n === null || Array.isArray(i18n)) {
    locale("i18n", "not the plugin's locales", "i18n: { defaultLocale: 'en', locales: ['en', 'es'] }");
    return { catalogs, errors };
  }
  for (const p of optionProblems("i18n", i18n)) errors.push({ code: "E_OPTION_UNKNOWN", path: `i18n.${p.key}`, message: p.message, help: p.help });
  const { defaultLocale, locales } = i18n as I18nOptions;
  if (defaultLocale !== undefined && defaultLocale !== DEFAULT_LOCALE) {
    locale("i18n.defaultLocale", `${JSON.stringify(defaultLocale)} is not supported: the text written in code is English (en)`,
      "write the texts in code in English and register the other locales in i18n.locales");
  }
  if (locales === undefined) return { catalogs, errors };
  if (!Array.isArray(locales)) {
    locale("i18n.locales", "not a list of language tags", "locales: ['en', 'es']");
    return { catalogs, errors };
  }
  const seen = new Set<string>();
  const tags: string[] = [];
  // a registered locale's problems are at `locales[<tag>]`, as in every SDK
  locales.forEach((tag: unknown, i) => {
    if (typeof tag !== "string") return locale(`i18n.locales[${i}]`, `${JSON.stringify(tag)} is not a language tag`);
    const p = `locales[${tag}]`;
    let canonical: string | undefined;
    try {
      canonical = Intl.getCanonicalLocales(tag)[0];
    } catch {
      canonical = undefined;
    }
    if (canonical === undefined) return locale(p, `${JSON.stringify(tag)} is not a language tag`, "a language (es) or a language and a region (es-MX)");
    if (canonical !== tag) return locale(p, `${JSON.stringify(tag)} is not the canonical form of the tag`, `write ${JSON.stringify(canonical)}`);
    if (seen.has(tag)) return locale(p, `${tag} is listed twice`);
    seen.add(tag);
    if (tag !== DEFAULT_LOCALE) tags.push(tag);
  });
  if (tags.length > 0 && root === undefined) {
    locale("i18n.locales", "the plugin's package root is not found, so locales/<tag>.yaml can't be read",
      "run the plugin from its package: node dist/main.js, under the directory of its package.json");
    return { catalogs, errors };
  }
  for (const tag of tags) {
    const file = `${LOCALES_DIR}/${tag}.yaml`;
    let source: string;
    try {
      source = fs.readFileSync(path.join(root!, LOCALES_DIR, `${tag}.yaml`), "utf8");
    } catch (e) {
      const why = (e as NodeJS.ErrnoException).code === "ENOENT" ? "there is no such file" : `can't read it (${(e as Error).message})`;
      locale(`locales[${tag}]`, `the texts of ${tag}: ${file}: ${why}`, `write them in ${file} next to the plugin's package.json, or remove ${tag} from i18n.locales`);
      continue;
    }
    const { texts, errors: fileErrors } = flattenCatalog(source, file);
    errors.push(...fileErrors);
    catalogs.push({ tag, file, texts });
  }
  return { catalogs, errors };
}

/**
 * The descriptor with the catalogs merged into `ui.texts[<tag>]` (a plugin without a UI gets a document of the catalog
 * revision and the texts only; a locale with nothing translated yet gets `{}` when the plugin has English texts), and
 * the keys given both in code (`ui.define({ texts })`) and in a file as errors
 * (`E_I18N_DUPLICATE`).
 * `descriptor` is not changed.
 */
export function mergeCatalogs(descriptor: Descriptor, catalogs: readonly Catalog[]): { descriptor: Descriptor; errors: DescribeError[] } {
  const errors: DescribeError[] = [];
  const hasEnglish = (descriptor.ui as { texts?: Record<string, unknown> } | undefined)?.texts?.en !== undefined;
  // nothing to translate and nothing translated: no catalogs
  if (!hasEnglish && catalogs.every((c) => c.texts.size === 0)) return { descriptor, errors };
  const ui: Record<string, unknown> = { ...(descriptor.ui ?? { catalog: CATALOG }) };
  const texts: Record<string, Record<string, string>> = { ...((ui.texts as Record<string, Record<string, string>> | undefined) ?? {}) };
  for (const { tag, file, texts: fromFile } of catalogs) {
    // a registered locale gets its catalog even while nothing is translated (`{}`), so its coverage shows
    if (fromFile.size === 0) {
      if (hasEnglish) texts[tag] = { ...(texts[tag] ?? {}) };
      continue;
    }
    const inCode = texts[tag] ?? {};
    const merged: Record<string, string> = { ...inCode };
    for (const [key, { text, line }] of fromFile) {
      if (Object.hasOwn(inCode, key)) {
        errors.push({ code: "E_I18N_DUPLICATE", path: `${file}:${line}`,
          message: `${key} of ${tag} is given both in code (ui.define({ texts })) and in the file`,
          help: `keep one: drop ${key} from the ${tag} texts in code, or from the file` });
        continue;
      }
      merged[key] = text;
    }
    texts[tag] = merged;
  }
  ui.texts = texts;
  return { descriptor: { ...descriptor, ui }, errors };
}

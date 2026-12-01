// Texts a plugin's code builds: card subtitles, captions, notices, notification titles, errors a person reads. Each is
// declared once, with its key and its English template, next to the code that uses it:
//
//   export const ordersCount = text("orders.count", "{n, plural, one {# order} other {# orders}}");
//   ...
//   handler: async (ctx, { count }) => ({ caption: ctx.text(ordersCount, { n: count }) }),
//
// A declaration registers the text when its module loads, so every text the plugin's modules declare goes into the
// descriptor's `ui.texts.en` when the plugin describes itself (no list to keep): `celobus plugin i18n` counts it, and
// its translation in `locales/<tag>.yaml` is checked like a screen's. At run time `ctx.text` gives it in the
// workspace's language (`ctx.locale`) by the client's rules: the catalog of the exact tag, then of its language, then
// English, then the key itself; plural forms by the rules of the language the template is written in
// (Intl.PluralRules), numbers in the workspace's format (Intl.NumberFormat). A template outside the subset the screens
// draw (`celobus plugin check`: E_UI_TEXT_TEMPLATE) falls back to the English one, then to the template as it is:
// building a text never throws.
import type { DescribeError } from "./descriptor.js";
import { CATALOG, TextKey } from "./ui.js";

/** A declared text: its key in the catalogs and its English template. */
export interface Text {
  readonly key: string;
  readonly en: string;
}

/** The value of a text's argument: a number (drawn in the workspace's format; what `plural` counts), a string (as
 * written; `{x, number}` and `plural` read a numeric one as its number), or nothing (drawn empty). */
export type TextValue = string | number | bigint | boolean | null | undefined;

/** Every text declared in the process, in order of declaration. */
const declared: Text[] = [];

/**
 * Declares a text the plugin's code builds, with its key and English template (ICU subset: `{name}`, `{n, number}`,
 * `{n, plural, =0 {..} one {..} other {..}}` with `#`, `{v, select, a {..} other {..}}`). Declare it at the top level
 * of a module: it goes into the descriptor's `ui.texts.en` by itself. Use it with `ctx.text(it, args)`, or on a screen
 * where a `ui.text(key, en)` goes. A key declared twice with another English text, or given another one on a screen,
 * is a definition error (`E_I18N_DUPLICATE`).
 *
 *   export const leadsCaption = text("leads.caption", "{n, plural, one {# lead} other {# leads}} · oldest first");
 */
export function text(key: string, en: string): TextKey & Text {
  if (typeof key !== "string" || typeof en !== "string") throw new TypeError("text(key, en): the key and the English text are strings");
  const t = new TextKey(key, en);
  declared.push({ key, en });
  return t;
}

/**
 * @internal The declared texts merged into the UI document's `texts.en`: a document of the catalog revision and the
 * texts only when there is none. A key given another English text by another declaration or by a screen is
 * `E_I18N_DUPLICATE`.
 */
export function mergeDeclared(
  ui: Record<string, unknown> | undefined,
  texts: readonly Text[] = declared,
): { ui: Record<string, unknown> | undefined; errors: DescribeError[] } {
  const errors: DescribeError[] = [];
  if (texts.length === 0) return { ui, errors };
  const mine = new Map<string, string>();
  for (const { key, en } of texts) {
    const other = mine.get(key);
    if (other !== undefined && other !== en) {
      errors.push({ code: "E_I18N_DUPLICATE", path: `texts[${key}]`,
        message: `${key} is declared twice with different English texts: ${JSON.stringify(other)} and ${JSON.stringify(en)}`,
        help: "keep one declaration" });
      continue;
    }
    mine.set(key, en);
  }
  const out: Record<string, unknown> = { ...(ui ?? { catalog: CATALOG }) };
  const catalogs = { ...((out.texts as Record<string, Record<string, string>> | undefined) ?? {}) };
  const en = { ...(catalogs.en ?? {}) };
  for (const [key, english] of mine) {
    const screen = en[key];
    if (screen === undefined) en[key] = english;
    else if (screen !== english) {
      errors.push({ code: "E_I18N_DUPLICATE", path: `texts[${key}]`,
        message: `${key} is declared with the English text ${JSON.stringify(english)}, and a screen gives it ${JSON.stringify(screen)}`,
        help: "use one key per text, or the declared text on the screen" });
    }
  }
  catalogs.en = en;
  out.texts = catalogs;
  return { ui: out, errors };
}

// ---------------------------------------------------------------------------------------------- the catalogs

/** @internal The plugin's text catalogs (`ui.texts` of its descriptor): locale → key → template. */
export class Catalogs {
  constructor(private readonly texts: Readonly<Record<string, Readonly<Record<string, string>>>> = {}) {}

  private get(tag: string, key: string): string | undefined {
    const c = this.texts[tag];
    return c !== undefined && Object.hasOwn(c, key) ? c[key] : undefined;
  }

  /**
   * The text of `key` in `locale` (canonical; empty is English): the template of the exact tag, of its language, of
   * English (`en` when the catalogs have none), else the key; drawn with `args`, falling back to the English template,
   * then to the template as it is.
   */
  render(locale: string, key: string, en: string | undefined, args: Readonly<Record<string, TextValue>> = {}): string {
    const tag = locale || "en";
    const lang = tag.split("-")[0];
    const english = this.get("en", key) ?? en;
    const found: [string, string] | undefined =
      ([[this.get(tag, key), tag], [this.get(lang, key), lang], [english, "en"]] as [string | undefined, string][])
        .find(([t]) => t !== undefined) as [string, string] | undefined;
    if (found === undefined) return key;
    const values: Record<string, Value> = {};
    for (const [k, v] of Object.entries(args)) {
      values[k] = typeof v === "number" || typeof v === "bigint" ? v : v === null || v === undefined ? "" : String(v);
    }
    const candidates: [string | undefined, string][] = found[1] === "en" ? [found] : [found, [english, "en"]];
    for (const [template, plural] of candidates) {
      if (template === undefined) continue;
      try {
        return draw(parse(template), values, plural, tag);
      } catch (e) {
        if (!(e instanceof TemplateError)) throw e;
      }
    }
    return found[0];
  }
}

/** @internal A tag in its canonical form (`pt-br` → `pt-BR`); empty for none or one that is not a tag. */
export function canonicalLocale(tag: string | undefined | null): string {
  if (!tag) return "";
  try {
    return Intl.getCanonicalLocales(tag)[0] ?? "";
  } catch {
    return "";
  }
}

// ---------------------------------------------------------------------------------------------- the template grammar
//
// The subset of ICU MessageFormat the screens draw (the descriptor's E_UI_TEXT_TEMPLATE reads the same grammar):
//
//   message  := (text | "#" | "{" arg "}")*        `#` is the number inside a plural's (or nested) option
//   arg      := name | name "," "number" | name "," ("plural" | "select") "," options
//   options  := (selector "{" message "}")+        `other` required, each once; plural: =N | zero..other
//
// Apostrophes are plain text.

class TemplateError extends Error {}

type Value = string | number | bigint;
type Part = string | { hash: true } | { arg: string; kind: "value" | "number" } | { arg: string; kind: "plural" | "select"; options: Map<string, Part[]> };

const PLURAL_FORMS = new Set(["zero", "one", "two", "few", "many", "other"]);
const NAME = /^[^\s{},#]+$/;

const parsed = new Map<string, Part[]>();
function parse(template: string): Part[] {
  let p = parsed.get(template);
  if (!p) {
    const r = new Reader(template);
    p = r.message(false);
    if (r.i < template.length) r.fail();
    if (parsed.size > 1000) parsed.clear();
    parsed.set(template, p);
  }
  return p;
}

class Reader {
  i = 0;
  constructor(readonly s: string) {}
  fail(): never {
    throw new TemplateError();
  }
  message(nested: boolean): Part[] {
    const out: Part[] = [];
    let text = "";
    while (this.i < this.s.length) {
      const ch = this.s[this.i];
      if (ch === "}") {
        if (!nested) this.fail();
        break;
      }
      if (ch === "{") {
        if (text) out.push(text), (text = "");
        out.push(this.arg());
      } else if (ch === "#" && nested) {
        if (text) out.push(text), (text = "");
        out.push({ hash: true });
        this.i++;
      } else {
        text += ch;
        this.i++;
      }
    }
    if (text) out.push(text);
    return out;
  }
  arg(): Part {
    this.i++;
    const name = this.until(",}").trim();
    if (!NAME.test(name)) this.fail();
    if (this.s[this.i] === "}") {
      this.i++;
      return { arg: name, kind: "value" };
    }
    this.i++;
    const kind = this.until(",}").trim();
    if (kind === "number") {
      if (this.s[this.i] !== "}") this.fail();
      this.i++;
      return { arg: name, kind: "number" };
    }
    if ((kind !== "plural" && kind !== "select") || this.s[this.i] !== ",") this.fail();
    this.i++;
    const options = new Map<string, Part[]>();
    for (;;) {
      while (this.i < this.s.length && /\s/.test(this.s[this.i])) this.i++;
      if (this.i >= this.s.length) this.fail();
      if (this.s[this.i] === "}") break;
      const sel = this.until("{}").trim();
      if (this.s[this.i] !== "{") this.fail();
      if (kind === "plural" ? !(PLURAL_FORMS.has(sel) || /^=-?\d+(\.\d+)?$/.test(sel)) : !NAME.test(sel)) this.fail();
      if (options.has(sel)) this.fail();
      this.i++;
      options.set(sel, this.message(true));
      if (this.s[this.i] !== "}") this.fail();
      this.i++;
    }
    if (!options.has("other")) this.fail();
    this.i++;
    return { arg: name, kind, options };
  }
  until(stops: string): string {
    const from = this.i;
    while (this.i < this.s.length && !stops.includes(this.s[this.i])) this.i++;
    if (this.i >= this.s.length) this.fail();
    return this.s.slice(from, this.i);
  }
}

// ---------------------------------------------------------------------------------------------- drawing

const numberFormats = new Map<string, Intl.NumberFormat>();
function formatNumber(n: number | bigint, locale: string): string {
  let f = numberFormats.get(locale);
  if (!f) {
    try {
      f = new Intl.NumberFormat(locale);
    } catch {
      f = new Intl.NumberFormat("en");
    }
    numberFormats.set(locale, f);
  }
  return f.format(n);
}

const pluralRules = new Map<string, Intl.PluralRules>();
function plural(n: number | bigint, tag: string): Intl.LDMLPluralRule {
  let r = pluralRules.get(tag);
  if (!r) {
    try {
      r = new Intl.PluralRules(tag);
    } catch {
      r = new Intl.PluralRules("en");
    }
    pluralRules.set(tag, r);
  }
  return r.select(Number(n));
}

const asNumber = (v: Value | undefined): number | bigint | undefined => {
  if (typeof v === "bigint") return v;
  const n = typeof v === "number" ? v : typeof v === "string" && v.trim() !== "" ? Number(v) : NaN;
  return Number.isFinite(n) ? n : undefined;
};

function draw(parts: Part[], values: Record<string, Value>, lang: string, locale: string, count?: number | bigint): string {
  let out = "";
  for (const p of parts) {
    if (typeof p === "string") out += p;
    else if ("hash" in p) out += count === undefined ? "#" : formatNumber(count, locale);
    else {
      const v = Object.hasOwn(values, p.arg) ? values[p.arg] : undefined;
      if (p.kind === "value") out += v === undefined ? "" : typeof v === "string" ? v : formatNumber(v, locale);
      else if (p.kind === "number") {
        const n = asNumber(v);
        out += n !== undefined ? formatNumber(n, locale) : v === undefined ? "" : String(v);
      } else if (p.kind === "plural") {
        const n = asNumber(v) ?? 0;
        const exact = [...p.options.keys()].find((k) => k.startsWith("=") && Number(k.slice(1)) === Number(n));
        const pick = p.options.get(exact ?? "") ?? p.options.get(plural(n, lang)) ?? p.options.get("other")!;
        out += draw(pick, values, lang, locale, n);
      } else if (p.kind === "select") {
        out += draw(p.options.get(String(v)) ?? p.options.get("other")!, values, lang, locale, count);
      }
    }
  }
  return out;
}

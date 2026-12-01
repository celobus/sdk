// `plugin({...})`: the plugin as a value. `describe()` gives the descriptor, `check()` the definition errors,
// `serve()` runs it: with `--describe` it prints the descriptor and exits (2 on definition errors), otherwise it
// connects to the platform. Describing reads the catalogs of the locales the plugin registers (`plugin({ i18n })`).
import * as fs from "node:fs";
import * as path from "node:path";
import type { RunChangeHandler } from "./ctx.js";
import type { PluginOptions } from "./declare.js";
import { DescribeErrors, formatError, resolve, type DescribeError, type Descriptor, type Resolved } from "./descriptor.js";
import { mergeCatalogs, readCatalogs } from "./i18n.js";
import { createLogger } from "./log.js";
import { runSession, type ServeOptions } from "./serve.js";
import { Catalogs } from "./texts.js";

/**
 * The plugin's package: the directory of the nearest package.json above the program being run (`process.argv[1]`,
 * whatever the working directory; the working directory when there is no program, as in a REPL) that is not the SDK's
 * own and not a dependency's (under `node_modules`), and its version.
 */
function packageRoot(): { dir: string; version?: string } | undefined {
  const main = process.argv[1];
  let dir: string;
  try {
    dir = main ? path.dirname(fs.realpathSync(main)) : process.cwd();
  } catch {
    return undefined;
  }
  for (;;) {
    const file = path.join(dir, "package.json");
    if (fs.existsSync(file) && !dir.split(path.sep).includes("node_modules")) {
      try {
        const pkg = JSON.parse(fs.readFileSync(file, "utf8")) as { name?: string; version?: string };
        if (pkg.name !== "@celobus/sdk") return { dir, version: pkg.version };
      } catch {
        return undefined;
      }
    }
    const parent = path.dirname(dir);
    if (parent === dir) return undefined;
    dir = parent;
  }
}

export class Plugin {
  private resolved?: Resolved;
  private withTexts?: Resolved;
  private runChange?: RunChangeHandler;

  constructor(readonly options: PluginOptions) {}

  /** @internal */
  model(): Resolved {
    const options = this.runChange ? { ...this.options, onRunChange: this.runChange } : this.options;
    this.resolved ??= resolve(options, this.options.version ?? packageRoot()?.version);
    return this.resolved;
  }

  /** The model as the plugin describes itself: with the texts of `locales/<tag>.yaml` of the locales it registers. */
  private described(): Resolved {
    if (this.withTexts) return this.withTexts;
    const m = this.model();
    if (this.options.i18n === undefined) return (this.withTexts = m);
    const { catalogs, errors: readErrors } = readCatalogs(this.options.i18n, packageRoot()?.dir);
    const { descriptor, errors: mergeErrors } = mergeCatalogs(m.descriptor, catalogs);
    return (this.withTexts = { ...m, descriptor, errors: [...m.errors, ...readErrors, ...mergeErrors] });
  }

  /**
   * The run-change hook: the platform calls `handler` when a run the plugin sees
   * changes — a run its code started, any run of a group its code founded, or a run of one of its agents in service
   * mode — with where the run stands and where it belongs (`RunChange`). A
   * system request: no caller (`ctx.caller.kind` is `system`), so the handler writes with `ctx.asSystem(..)` and reads
   * the run with `ctx.agents`. The descriptor says `runs: {on_change: true}`.
   *
   * Coalesced per run (one call per 250 ms window, then a trailing one with the latest state) and delivered at least
   * once: an error, the handler's 30 s timeout or a restart of the plugin makes the platform call again. Handle it
   * idempotently.
   *
   *   export default plugin({ id: 'helpdesk', agents, endpoints }).onRunChange(async (ctx, change) => {
   *     if (change.ended) { const run = await ctx.agents.get(change.runId); ... }
   *   });
   */
  onRunChange(handler: RunChangeHandler): this {
    this.runChange = handler;
    this.resolved = undefined;
    this.withTexts = undefined;
    return this;
  }

  /**
   * @internal The plugin's text catalogs for `ctx.text`: the descriptor's `ui.texts` (the texts in code and the
   * declared ones) with the files of the locales it registers, and the problems of reading them (`ctx.text` then gives
   * the English of what a file could not give).
   */
  catalogs(): { catalogs: Catalogs; problems: DescribeError[] } {
    const m = this.model();
    const d = this.described();
    const ui = d.descriptor.ui as { texts?: Record<string, Record<string, string>> } | undefined;
    const known = new Set(m.errors);
    return { catalogs: new Catalogs(ui?.texts ?? {}), problems: d.errors.filter((e) => !known.has(e)) };
  }

  /** The plugin's id. */
  get id(): string {
    return this.options.id;
  }

  /** The definition errors (empty when the plugin is well defined). */
  check(): DescribeError[] {
    return this.described().errors;
  }

  /** The descriptor; throws `DescribeErrors` when the definition has errors. */
  describe(): Descriptor {
    const { descriptor, errors } = this.described();
    if (errors.length > 0) throw new DescribeErrors(errors);
    return descriptor;
  }

  /**
   * With `--describe`: prints the descriptor on stdout and exits 0, or the definition errors on stderr and exits
   * 2, without connecting. Otherwise refuses to start on definition errors (exit 2), then serves until SIGTERM;
   * serving reads the `locales/<tag>.yaml` files too, for `ctx.text` (`celobus plugin build` puts them in the
   * package).
   */
  async serve(options: ServeOptions = {}): Promise<void> {
    const argv = options.argv ?? process.argv;
    const describing = argv.includes("--describe");
    const { descriptor, errors } = describing ? this.described() : this.model();
    if (errors.length > 0) {
      process.stderr.write(errors.map(formatError).join("\n") + "\n", () => process.exit(2));
      return new Promise(() => {});
    }
    if (describing) {
      process.stdout.write(JSON.stringify(descriptor, null, 2) + "\n", () => process.exit(0));
      return new Promise(() => {});
    }
    const log = createLogger({ plugin: descriptor.id });
    // the locales' files are read at run time too (the package carries locales/): a file that can't be read leaves
    // its texts in English, with a warning, and never stops the plugin
    const { catalogs, problems } = this.catalogs();
    for (const p of problems) log.warn("a text catalog is not read: its texts are shown in English", { path: p.path, error: p.message });
    return runSession(
      {
        id: descriptor.id,
        version: descriptor.version,
        depends: descriptor.dependencies.map((d) => d.plugin),
        resolved: this.model(),
        log,
        texts: catalogs,
      },
      options,
    );
  }
}

/**
 * Declares the plugin. Names come from the keys: `roles: { clerk }` → role `clerk`, `endpoints: { getNote }` →
 * endpoint `GetNote`, `entities: { orderLine }` → entity `order_line` (message `OrderLine`).
 */
export function plugin(options: PluginOptions): Plugin {
  return new Plugin(options);
}

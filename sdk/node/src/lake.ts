// The workspace's Data Lakehouse: tables of rows kept for analysis and for BI tools, grouped in layers the plugin names
// (`raw`, `core`, `mart`: the platform names none). A plugin declares its layers and its lake tables, writes them from
// its code (usually a job: `replace`, `append`, `merge`) and reads them with the query builder of its entities.
//
//   export const analyst = role({ title: 'Analyst' });
//   export const raw = layer({ title: 'As it arrived' });
//   export const core = layer({ title: 'Cleaned' });
//
//   /** Stock as the ERP sends it. */
//   export const stockFile = lakeTable({
//     layer: raw, message: 'StockFileRow', description: 'Stock as the ERP sends it.',
//     columns: { loadedOn: t.date(), sku: t.text(), warehouse: t.text(), onHand: t.text() },
//     partition: ['loadedOn'],
//   });
//   export const stock = lakeTable({
//     layer: core,
//     columns: { day: t.date(), sku: t.text(), warehouse: t.text(), onHand: t.decimal(), reserved: t.bigint().optional() },
//     partition: ['day'], key: ['day', 'sku', 'warehouse'],
//     read: [analyst], systemRead: true, export: true,
//   });
//   // plugin({ id: 'retail', roles: { analyst }, layers: { raw, core }, lakeTables: { stockFile, stock }, .. })
//
//   await ctx.lake().table(stock).merge(rows);                                   // in a job's run, or anywhere
//   await ctx.lake().table(stockFile).replace(stockFile.f.loadedOn.eq(day), rows);
//   await ctx.lake().table(stockFile).append(rows, { key: `erp-${day}` });       // the key: required outside a run
//   await ctx.lake().table(stock).merge(rows, { onDuplicate: 'last' });         // a key given twice: the last row
//   const low = await ctx.lake().query(stock).where(stock.f.onHand.lt(min)).orderBy(stock.f.onHand.asc()).limit(50).all();
//
// Writes. A plugin writes only its own tables. Each write is one commit: its rows are all there, or none, and a reader
// never sees half of it. A write holds at most 1,000,000 rows in at most 1,000 partitions; past a million rows at most
// 30,000,000 rows (`WRITE_ROWS`) in at most 200 partitions, as many as the workspace's room for a write's files takes,
// sent within an hour; a keyed table with no partition column or one its key does not hold at most 5,000,000; a table
// with a geometry column at most 1,000,000 (422 `lake_rows_limit`, refused before anything is sent past `WRITE_ROWS`;
// 422 `lake_partitions_limit`: write fewer rows or partitions at a time). The SDK holds a write's rows (as JSON) until
// it has sent them, in chunks of at most 10,000 rows and 4 MiB (a row over 4 MiB, a large geometry, goes alone in its
// chunk; one over 67 MiB is 422 `bulk_limit`). The writes of one table run one at a time across the workspace (one that
// waits more than 60 s is 503 `lake_busy`); a plugin commits at most 120 writes a minute (`lake_busy` past them: write
// fewer, larger ones) and stages at most two at once; a commit runs at most 50 s (422 `lake_time_limit`, nothing
// written).
//  * `replace(filter, rows)` swaps the partitions the filter names for `rows`: the filter compares partition columns
//    only, and a row it does not select refuses the write (400 `invalid`). A table without partition columns is
//    replaced whole (`Filter.all()`). Run again, it leaves the same table.
//  * `append(rows, { key })` adds the rows once per write key: a write whose key the table has had within 32 days
//    (longer than a failed run can be retried) adds nothing (`skipped`). In a job's run the key is, by default, the run's id and the number of the append in the
//    run, so an attempt that runs again appends nothing twice; elsewhere the key is required (a type error, and 400
//    `invalid` before anything is sent): a write may answer an error although it was written, and only its key makes
//    running it again safe.
//  * `merge(rows)` writes each row over the row with the same declared key, or adds it; two rows of one write with the
//    same key refuse it (below). Only on a table with a key.
// Keys. On a table with a declared key every write keeps the key unique: two rows of the write with one key, an
// append's key the table has, a replace's key of a row it keeps (outside its filter) refuse it with 422
// `lake_duplicate_key`, nothing written: a permanent error (a job's run is not retried) naming the first keys
// (`e.duplicateKeys`) and how many (`e.duplicates`). `{ onDuplicate: 'last' }` keeps the last row of each key the write
// gives more than once instead. Declare the partition columns in the key: a key then lives in one partition, and a
// replace never meets the rows it keeps.
// A row the table cannot hold refuses the whole write (400 `invalid`): a decimal with more than 20 digits before the
// point or 18 after, a text, bytes or JSON value over 1 MiB. The message names the first such row, its place in the
// whole write from 1 (`e.details.row`, with `column`), and its key on a table with one. A write past the lake's memory
// is refused with 422 `lake_memory_limit`, its message giving the write's rows and MiB: write fewer rows at once.
//
// Reads. `ctx.lake().query(table)` takes the joins, filters, groups, aggregates, time buckets, orders, limits and pages
// of `ctx.query()`, over lake tables only (the plugin's own, or another plugin's it declares in `lakeDependencies`).
// Whoever holds one of a table's read roles reads every row of it; there are no row rules (anyone else: 403
// `permission_denied`). The plugin's system context (`ctx.asSystem(..)`) reads only its own tables declared
// `systemRead` (403 `capability_missing` otherwise). A query runs at most 10 s (422 `lake_time_limit`), within the
// lake's memory (422 `lake_memory_limit`), four of the workspace at once (503 `lake_busy` after a short wait); at most
// 1,000 rows or pages of 100. Never inside a transaction. Decimals read back without trailing zeros (`1.5`). 503
// `unavailable` when the workspace has no lake.
//
// SQL. `ctx.lake().sql(query, ...params)` runs one statement that reads (`select`, `with`), in Lakehouse SQL, as the
// caller of the request (in an agent's run in delegated mode, the person it acts for): what a person, an agent or an
// analyst's tool asks in its own words. The plugin declares the capability `lake:sql` with a reason
// (`capabilities: { 'lake:sql': '..' }`; 403 `capability_missing` otherwise).
//  * Names: a lake table is `<layer>.<plugin>_<table>` (`raw.shop_orders`), an entity's history the view
//    `<layer>.<plugin>_<entity>` (each version of a row with `valid_from` and `valid_to`): the names BI tools see too.
//    An unqualified name (`shop_orders`) is looked up in the layers of what the caller reads.
//  * Who reads what: the caller reads the plugin's own lake tables and histories one of whose read roles it holds
//    (`read`), and another plugin's this plugin declares (`lakeDependencies`, `historyDependencies`) and its owner
//    exports, when the caller holds one of its read roles. The plugin's system context (`ctx.asSystem(..)`) reads only
//    its own declared `systemRead`, each read recorded in the workspace's audit; a call without a caller (a job's run that carries none)
//    reads only so (403 `permission_denied` otherwise).
//  * What a statement may use: joins, subqueries, CTEs (recursive too), set operations, window functions, `range`,
//    `generate_series` and `unnest` as tables, and the functions of an allow-list, in PostgreSQL's syntax with a few
//    differences (`7 / 2` is `3.5`; `strftime`, not `to_char`); `format()` takes PostgreSQL's
//    template (`%s`, `%I`, `%L`), `~` is a regular expression's match. Refused: anything but one read, catalogs, files
//    and URLs, extensions, settings, other databases, time travel, spatial functions. A value made by `repeat` or in
//    one row is at most 64 KiB; a statement at most 1 MiB, a parameter at most 64 KiB.
//  * Parameters: `$1`, `$2`, … in order (a `bigint` is sent as its text). A value carries no type of its own: it takes
//    the type of what it is compared with (`day >= $1` with `'2026-01-01'` reads a date); where that is ambiguous,
//    cast it (`$1::BIGINT + 5`).
//  * The answer (`LakeRows`): the columns (name and SQL type) and the rows, each a JSON object of its columns by
//    name. A timestamp is RFC 3339 in UTC (one without a time zone is read as UTC), a decimal its exact text
//    (`"17.5"`), a blob base64, a date `2026-01-02`, an interval `3 days`, a geometry its WKT, NaN and the infinities
//    `"NaN"`, `"Infinity"`, `"-Infinity"`; integers are JSON numbers (exact up to 2^53: cast a larger one to text).
//    Lists, structs and maps are arrays and objects, the values in them in their plain JSON form (a timestamp
//    `2026-01-02 03:04:05.5+00`, a decimal a number): `unnest` them or cast to text for the forms above. A column without a name gets PostgreSQL's (`count`, `?column?`); a name an earlier column has gets a
//    suffix (`id_1`). At most 10,000 rows and 4 MiB of rows: past either, the rows read so far and `cut`. One row
//    alone may be larger, up to 60 MiB (422 `query_response_limit` past it).
//  * Limits: 10 s (422 `lake_time_limit`), the lake's memory (422 `lake_memory_limit`), four lake queries of the
//    workspace at once (503 `lake_busy`); it runs apart from any declared transaction; 503 `unavailable` when the
//    workspace has no lake.
//  * Errors say what to change: 400 `invalid` (a syntax error with its place; a statement that does not read; a
//    function, type, column or form not offered; a name the caller cannot read, with the names it can), 403
//    `permission_denied` (a table or history whose read roles the caller does not hold, or that this plugin does not
//    declare or its owner does not export), 403 `capability_missing` (no `lake:sql`; a system context's read not
//    declared so).
//
//   const top = await ctx.lake().sql<{ sku: string; total: string }>(
//     "select sku, sum(on_hand) as total from core.retail_stock where day >= $1 group by sku order by total desc limit 10",
//     "2026-01-01",
//   );                                                    // top.columns, top.rows, top.cut
//
// Models. A lake table may be computed by the platform from other tables (automatically after they change, or when
// the plugin asks: "Automatic refreshes" below): its `model` is a view's query whose row is the table's, over lake
// tables (the plugin's own its system context reads, or another plugin's it declares and whose owner lets models copy
// it: `exportToModels`), or over the plugin's own entities and analytic views, or over the history of one of its
// entities (never lake tables with entities or views). A refresh replaces the whole table with its rows
// (`{ partition: filter }`: only the partitions the filter names), in one commit; the rows never pass through the
// plugin. A refresh holds at most 1,000,000 rows; a model over lake tables only, without a spatial join or a geometry
// column, past a million rows in at most 200 partitions (422 `lake_model_rows_limit`, `lake_partitions_limit`: refresh
// by partition); a text it parses that does not read as its type fails it, naming the column (422 `lake_model_parse`);
// on a table with a key, rows giving a key twice (or a key of a row the refresh keeps) fail it, naming the keys (422
// `lake_model_duplicate`, read as `lake_duplicate_key`'s); after the model's declaration changed, a refresh of
// partitions answers how many partitions still hold the earlier declaration's rows (`stalePartitions`): the table mixes
// them until it is 0. A model over entities or views reads them as the plugin's system context (its `authz:bypass` of
// `read` must cover every entity under it: 403
// `capability_missing`), from the workspace's analytic copy, and the read is audited: 503 `unavailable` while the copy
// is not ready or is older than what the table was last computed from (it waits up to 10 s for the copy to catch up:
// retry later); `asOf` says when its data is from.
//
//   export const stock = lakeTable({
//     layer: core, columns: { day: t.date(), sku: t.text(), onHand: t.decimal() }, partition: ['day'],
//     model: (m) => m.from(stockFile)
//       .where(stockFile.f.sku.ne(''))
//       .columns({ day: stockFile.f.loadedOn, sku: stockFile.f.sku, onHand: stockFile.f.onHand.parse('decimal') }),
//   });
//   const r = await ctx.lake().refresh(stock, { partition: stock.f.day.eq(day) });   // r.rows, r.asOf
//
// Automatic refreshes. A model over lake tables or histories, and a load of an entity stored in OLAP, refresh by
// themselves (`RefreshPolicy.auto()`, their default): after a table they read changes, the platform runs them in a
// refresh run, with every model and load that reads them after, in order: once the tables' writes have been quiet for
// the quiet period (30 s), at once when the request or job run that wrote them settles (`ctx.lake().settle()`), and at
// the latest after the longest lag (10 minutes), writes still coming or not. `ctx.lake().refresh(t)` of such a model
// asks for it in the next run (`queued`, its `run`, no rows yet). A model over entities or views refreshes by itself
// only with a longest lag (`RefreshPolicy.auto().maxLag('15m')`, at least a minute); without one it is manual. A model
// or load declared `RefreshPolicy.manual()` runs only when the plugin asks.
//
//   model: (m) => m.from(stockFile).refresh(RefreshPolicy.auto().quiet('1m')).columns({..}),
//
//   const token = await ctx.lake().settle();              // the writer: done writing; pass `token.toString()` on
//   await ctx.analytics().waitVisible(VisibilityToken.parse(text));   // the reader: its analytic reads see them
//
// Wait in the request that reads, or in a follow-up job given the token: never in the job that writes (a retried run
// would write again, and its own writes keep the refresh waiting while it runs).
import { checkCall, noted } from "./keys.js";
import { stringify, encodeMessage, messageFields } from "./codec.js";
import type { DbLink, DbResult } from "./db.js";
import type { JobInfo, RoleLike } from "./ctx.js";
import { durationMs, type Duration } from "./declare.js";
import { RpcError, internal } from "./errors.js";
import { pascal } from "./names.js";
import { callerSource, startQuery, type ModelDecl, type ModelStart, type Query } from "./query.js";
import { sqlParams, sqlRows, type SqlRow } from "./sql.js";
import { historyOf, type HistoryDef } from "./history.js";
import { EntityDef, Filter, copyFields, fieldRefs, type FieldRefs, type Infer, type Shape } from "./schema.js";

/** The rows of one write, of one chunk of it, and the bytes of a chunk's rows. */
export const WRITE_ROWS = 30_000_000;
export const CHUNK_ROWS = 10_000;
export const CHUNK_BYTES = 4 << 20;

export interface LayerOptions {
  /** What the layer holds (`As it arrived`). */
  title?: string;
}

/** A layer of the lake; its name is its key in `plugin({ layers })`, in snake_case (at most 32 characters). */
export class LayerDef {
  readonly __layer = true as const;
  constructor(readonly options: LayerOptions) {}
}

/** `export const raw = layer({ title: 'As it arrived' })`, listed in `plugin({ layers: { raw } })`. */
export function layer(options: LayerOptions = {}): LayerDef {
  return noted(new LayerDef(options), "layer", options);
}

export interface LakeTableOptions<C extends Shape> {
  /** The layer the table belongs to (one of `plugin({ layers })`); none for another plugin's table. */
  layer?: LayerDef;
  /** Another plugin's exported table this plugin reads (with `name`), listed in `plugin({ lakeDependencies })`. */
  plugin?: string;
  /** The table's name (snake_case, at most 32 characters); by default its key in `plugin({ lakeTables })`, in snake_case. */
  name?: string;
  /** The row message's name (PascalCase); by default the table's name in PascalCase. */
  message?: string;
  /** What a row is. */
  description?: string;
  /** The columns: scalars, enums and refs, never a list, a message or an encrypted field. */
  columns: C;
  /** The partition columns, in order (at most 4): what a `replace` swaps. Required `string`, `bool`, `int`, `bigint`, `uuid`, `date` or enum columns. */
  partition?: readonly (keyof C & string)[];
  /** The key columns (at most 8): what a `merge` writes over. Partition-like columns, a `timestamp` or a ref. */
  key?: readonly (keyof C & string)[];
  /** The plugin's roles whose holders read the table, every row of it. None: no member reads it. */
  read?: readonly RoleLike[];
  /** The plugin's own system context (`ctx.asSystem(..)`) reads it too. */
  systemRead?: boolean;
  /** Other plugins that declare it (`lakeDependencies`) read it, for callers holding one of its read roles. */
  export?: boolean;
  /**
   * Other plugins that declare it (`lakeDependencies`) may copy it into their own lake tables with a model, where their
   * own roles decide who reads the copy (every row of it). Apart from `export`; a later version that drops it stops
   * further refreshes of the copies (the rows already copied stay).
   */
  exportToModels?: boolean;
  /**
   * How the platform computes the table: a view's query whose columns are the table's, each given once
   * (`m.from(stockFile).where(..).columns({..})`; `.unmasked()` to copy masked columns as they are; `.refresh(policy)`
   * for when it runs: `RefreshPolicy`, automatic over lake tables and histories when not said, manual over entities or
   * views).
   */
  model?: (m: ModelStart<C>) => ModelDecl<C>;
}

/** @internal The name each own lake table has in its plugin's descriptor, set when the plugin is described. */
export const lakeNames = new WeakMap<object, string>();

/**
 * A lake table: one of the plugin's (`F` is `false`; written with `ctx.lake().table(t)`), or another plugin's it reads
 * (`F` is `true`). Read with `ctx.lake().query(t)`; never with `ctx.db` or `ctx.query`.
 */
export class LakeTableDef<C extends Shape = Shape, F extends boolean = boolean> {
  readonly __lake = true as const;
  /** @internal `true`: another plugin's table. */
  declare readonly __foreign: F;
  readonly columns: C;
  /** Typed handles of the table's columns (`stock.f.day`, `stock.f.day.month()`). */
  readonly f: FieldRefs<LakeRow<LakeTableDef<C, F>>, C>;

  constructor(readonly options: LakeTableOptions<C>) {
    this.columns = copyFields(options.columns);
    // the handles' owner is the table itself: a query names it by its name
    this.f = fieldRefs(this.columns, this) as never;
  }

  /** @internal The table's name in a query: its own name, or `<plugin>.<name>`. */
  sourceName(): string {
    if (this.options.plugin) return `${this.options.plugin}.${this.options.name ?? ""}`;
    const name = lakeNames.get(this) ?? this.options.name;
    if (!name) throw new TypeError("ctx.lake(): the lake table is not in plugin({ lakeTables })");
    return name;
  }

  /** @internal The row message's name. */
  messageName(): string {
    return this.options.message ?? pascal(lakeNames.get(this) ?? this.options.name ?? "");
  }
}

/**
 * Declares a lake table: `lakeTable({ layer: raw, columns: { day: t.date(), sku: t.text() }, partition: ['day'] })`,
 * listed in `plugin({ lakeTables: { stock } })`; with `plugin` and `name`, another plugin's exported table this plugin
 * reads, listed in `plugin({ lakeDependencies: [retailStock] })`.
 */
export function lakeTable<C extends Shape>(options: LakeTableOptions<C> & { plugin: string; name: string }): LakeTableDef<C, true>;
export function lakeTable<C extends Shape>(options: LakeTableOptions<C> & { plugin?: undefined; layer: LayerDef }): LakeTableDef<C, false>;
export function lakeTable<C extends Shape>(options: LakeTableOptions<C>): LakeTableDef<C> {
  return noted(new LakeTableDef(options), "lakeTable", options);
}

/** A row of a lake table: its columns. */
export type LakeRow<T> = T extends LakeTableDef<infer C, any> ? Infer<C> : never;

/** What a write did: the rows it carried, and whether an append was skipped (its key was written before). */
export interface Written {
  rows: number;
  skipped: boolean;
}

/**
 * What a write of a table with a declared key (`key: [..]`) does with a key that is taken: given by two of its rows, by
 * a row the table has (an append), or by a row a replace keeps (outside its filter). A merge writes over the table's
 * rows with its keys, as always.
 *  * `'reject'` (the default): nothing is written: the write is refused with 422 `lake_duplicate_key`, a permanent
 *    error naming the first 10 keys (`RpcError.duplicateKeys`) and how many (`RpcError.duplicates`).
 *  * `'last'`: of the write's rows with one key, the last one is kept; a key the table has is still refused as with
 *    `'reject'` (an append adds new keys only: merge writes over rows). Only on a table with a declared key.
 */
export type OnDuplicate = "reject" | "last";

/** The options of a `replace` or a `merge`. */
export interface WriteOptions {
  /** What the write does with a taken key (`OnDuplicate`; by default `'reject'`). */
  onDuplicate?: OnDuplicate;
}

export interface AppendOptions extends WriteOptions {
  /**
   * The write key (at most 512 bytes): a write whose key the table has had within 32 days adds nothing. In a job's
   * run, by default, the run's id and the number of the append in the run.
   */
  key?: string;
}

/** The key rule as the platform names it; an unknown one refuses the write before anything is sent. */
function onDuplicateWire(call: string, rule: OnDuplicate | undefined): "ON_DUPLICATE_REJECT" | "ON_DUPLICATE_LAST" {
  if (rule === undefined || rule === "reject") return "ON_DUPLICATE_REJECT";
  if (rule === "last") return "ON_DUPLICATE_LAST";
  throw internal(new Error(`${call}: onDuplicate is 'reject' or 'last', not ${JSON.stringify(rule)}`));
}

/** @internal What the lake needs of its context. */
export interface LakeLink {
  db: DbLink;
  job: JobInfo;
  /** The number of the context's next append (1 first), counted per request or run. */
  nextAppend(): number;
}

/**
 * The workspace's Data Lakehouse (`ctx.lake()`): the writes of the plugin's lake tables and their queries. `InRun`: a job's
 * run, where an append has a default key.
 */
export class Lake<InRun extends boolean = boolean> {
  constructor(/** @internal */ private readonly link: LakeLink) {}

  /** The writes of one of the plugin's lake tables. */
  table<C extends Shape>(table: LakeTableDef<C, false>): LakeWriter<C, InRun> {
    return new LakeWriter(this.link, table);
  }

  /**
   * A query of lake tables from the root `table` (the plugin's own, or another plugin's it declares): the builder of
   * `ctx.query()`. Rows are the table's (`all`, `first`, `count`, `page`), or what `select` names.
   */
  query<T extends LakeTableDef<any, any>>(table: T): Query<T> {
    return startQuery(this.link.db, table, "LAKE");
  }

  /**
   * A query of the history of `entity` (`history.ts`): its changes, filtered, grouped and ordered by the entity's
   * kept columns (`ticket.f.status`) and the history's own (`historyOf(ticket).f.validFrom`); `.eachDay()` reads it per
   * day. Its rows without `select` are `HistoryRow<E>`. The plugin's own entity, or another plugin's it declares in
   * `historyDependencies`.
   */
  history<E extends EntityDef<any>>(entity: E): Query<HistoryDef<E>> {
    return startQuery(this.link.db, historyOf(entity), "LAKE");
  }

  /**
   * Runs the model of one of the plugin's lake tables: the platform computes its rows and replaces the whole table
   * with them, or with `{ partition }` (partition columns only, as `replace`'s filter) only the partitions it names,
   * in one commit. A whole refresh of a model that refreshes automatically (`RefreshPolicy.auto()`) is asked for in the
   * next refresh run instead (`queued`, its `run`): it runs after the models it reads, and the loads that read it after.
   */
  async refresh<C extends Shape>(table: LakeTableDef<C, false>, options: RefreshOptions<C> = {}): Promise<Refreshed> {
    checkCall("ctx.lake().refresh()", options);
    if (table.options.plugin) {
      throw internal(new Error(`${table.sourceName()} is another plugin's lake table: a plugin refreshes only its own`));
    }
    const refresh: Record<string, unknown> = {
      requestId: this.link.db.requestId,
      table: table.sourceName(),
      asSystem: this.link.db.asSystem,
    };
    // a partition filter is sent even when it names every partition: none is the whole table
    if (options.partition !== undefined) refresh.filter = options.partition.node ?? {};
    const r = await this.link.db.syscall({ lakeRefresh: refresh });
    const out = r.lakeRefreshed;
    if (!out) throw internal(new Error("the platform answered a lake refresh with something else"));
    const asOf = Number(out.asOf ?? 0);
    const done: Refreshed = {
      rows: Number(out.rows ?? 0),
      stalePartitions: Number(out.stalePartitions ?? 0),
      run: out.run ?? "",
      queued: !!out.queued,
    };
    if (asOf > 0) done.asOf = new Date(asOf);
    return done;
  }

  /**
   * One statement that reads (`select`, `with`) over the lake, in Lakehouse SQL, as the caller of the request (in an
   * agent's run in delegated mode, the person it acts for; in the system context, the plugin's own tables declared
   * `systemRead`): "SQL" above. `$1` is the first of `params` (a `bigint` is its decimal text, a `Date` its ISO text).
   * Its columns and its rows, each a JSON object of its columns by name; `R` only types them, nothing is checked. At
   * most 10,000 rows or 4 MiB: past either, the rows read so far and `cut`.
   */
  async sql<R = SqlRow>(query: string, ...params: unknown[]): Promise<LakeRows<R>> {
    if (typeof query !== "string" || query.trim() === "") throw internal(new Error("ctx.lake().sql(): the query is empty"));
    const r = await this.link.db.syscall({
      lakeSql: {
        requestId: this.link.db.requestId,
        query,
        params: sqlParams(params, "ctx.lake().sql()"),
        asSystem: this.link.db.asSystem,
        source: callerSource(),
      },
    });
    const out = r.lakeSqlRows;
    if (!out) throw internal(new Error("the platform answered lake SQL with something else"));
    return {
      columns: (out.columns ?? []).map((c) => ({ name: c.name ?? "", type: c.type ?? "" })),
      rows: sqlRows(out.rows ?? []) as R[],
      cut: !!out.cut,
    };
  }

  /**
   * Says that the request is done writing the lake: the models and loads that refresh automatically and read what it
   * wrote need not wait for their quiet period (they run in the next refresh run). Answers a token of what it wrote,
   * which `ctx.analytics().waitVisible(token)` waits on, in this request or another one (pass it on as text:
   * `token.toString()`, `VisibilityToken.parse(text)`). A request that never settles is done when it ends; one that
   * wrote nothing answers a token that is visible at once. Wait in the request that reads, or in a follow-up job given
   * the token: never in the job that writes (a retried run would write again). 503 `unavailable` when the workspace has
   * no lake. Never inside a transaction.
   */
  async settle(): Promise<VisibilityToken> {
    const r = await this.link.db.syscall({ lakeSettle: { requestId: this.link.db.requestId } });
    const out = r.lakeSettled;
    if (!out) throw internal(new Error("the platform answered a settle with something else"));
    return new VisibilityToken(new Uint8Array(out.token ?? []));
  }
}

/** A column of a lake SQL answer: its name and SQL type (`BIGINT`, `VARCHAR`, `DECIMAL(38,18)`). */
export interface LakeColumn {
  name: string;
  type: string;
}

/** The answer of `ctx.lake().sql(..)`: its columns, its rows, and whether there were more. */
export interface LakeRows<R = SqlRow> {
  columns: LakeColumn[];
  rows: R[];
  /** More than 10,000 rows or 4 MiB: `rows` are the first ones. */
  cut: boolean;
}

/** The mode of a `RefreshPolicy`: by the platform after what it reads changes, or only when the plugin asks. */
export type RefreshMode = "auto" | "manual";

/**
 * How the platform refreshes a model (`m.from(..).refresh(policy)`) or a load (`l.from(..).refresh(policy)`).
 *
 * `RefreshPolicy.auto()` (the default of a model over lake tables or histories, and of a load): after a table it reads
 * changes, the platform runs it in a refresh run, with every model and load that reads it after, in order: once its
 * sources had no write for the quiet period (30 s), once the request that wrote them settles (`ctx.lake().settle()`),
 * and at the latest after the longest lag (10 minutes). `ctx.lake().refresh(t)` and a snapshot's `.request()` ask for
 * it in the next run. A model over entities or views has nothing in the lake to watch: it refreshes automatically only
 * with a longest lag (`RefreshPolicy.auto().maxLag('15m')`, at least a minute), and is manual without one.
 *
 * `RefreshPolicy.manual()`: only when the plugin asks.
 */
export class RefreshPolicy {
  private constructor(
    /** How it refreshes. */
    readonly mode: RefreshMode,
    /** @internal */ private readonly quietFor?: Duration,
    /** @internal */ private readonly maxLagFor?: Duration,
  ) {}

  /** Refreshed by the platform after what it reads changes. */
  static auto(): RefreshPolicy {
    return new RefreshPolicy("auto");
  }

  /** Refreshed only when the plugin asks (`ctx.lake().refresh(t)`, a snapshot's `.request()`). */
  static manual(): RefreshPolicy {
    return new RefreshPolicy("manual");
  }

  /** How long its sources go without a write before it runs (1 s to 1 hour; 30 s when not said): `'1m'`, `60_000`. */
  quiet(quiet: Duration): RefreshPolicy {
    return new RefreshPolicy(this.mode, quiet, this.maxLagFor);
  }

  /**
   * The longest it waits after a change of its sources, writes still coming or not (10 s to 1 day; 10 minutes when not
   * said): `'15m'`, `900_000`. A model over entities or views runs this often.
   */
  maxLag(maxLag: Duration): RefreshPolicy {
    return new RefreshPolicy(this.mode, this.quietFor, maxLag);
  }

  /** @internal The policy as the descriptor declares it (`refresh`), or what is wrong with it. */
  describe(): { mode: RefreshMode; quiet_ms?: number; max_lag_ms?: number } | string {
    const out: { mode: RefreshMode; quiet_ms?: number; max_lag_ms?: number } = { mode: this.mode };
    for (const [key, name, d] of [["quiet_ms", "quiet", this.quietFor], ["max_lag_ms", "maxLag", this.maxLagFor]] as const) {
      if (d === undefined) continue;
      const ms = durationMs(d);
      if (ms === undefined || ms < 0) return `RefreshPolicy.${name}(${JSON.stringify(d)}) is not a duration ('30s', '15m', or milliseconds)`;
      out[key] = Math.min(Math.trunc(ms), 0xffff_ffff);
    }
    return out;
  }
}

/**
 * What a request wrote to the lake, as `ctx.lake().settle()` answers it: `ctx.analytics().waitVisible(token)` waits
 * until every automatic model and load downstream of it is built from it. Valid 30 days, in this workspace and plugin
 * only; as text (`toString()`, `VisibilityToken.parse(text)`) it is URL-safe.
 */
export class VisibilityToken {
  constructor(/** The token's bytes. */ readonly bytes: Uint8Array) {}

  /** A token from its text; 400 `invalid` when the text is not one. */
  static parse(text: string): VisibilityToken {
    const t = text.trim();
    const bytes = Buffer.from(t, "base64url");
    // the decoder skips what it cannot read: a token's text is exactly its bytes' encoding
    if (bytes.toString("base64url") !== t) throw new RpcError(400, "invalid", "not a visibility token");
    return new VisibilityToken(new Uint8Array(bytes));
  }

  /** The token as URL-safe text (base64url without padding). */
  toString(): string {
    return Buffer.from(this.bytes).toString("base64url");
  }
}

/** What `waitVisible` found: the refresh run that built the last of it (empty: nothing reads what the token names). */
export interface Visible {
  run: string;
}

/** The options of `ctx.analytics().waitVisible(token, options)`. */
export interface WaitVisibleOptions {
  /** Waits at most this long (never past the request's deadline, less a margin to answer in): `'5s'`, `5_000`. */
  deadline?: Duration;
}

/** How long before a request's deadline a wait gives up, to answer in time. */
const WAIT_MARGIN_MS = 2_000;
/** The longest one answer of the platform waits. */
const WAIT_MS = 30_000;

const WAITING: Record<string, string> = {
  WAITING_QUIET: "quiet",
  WAITING_OPEN_WRITE: "open_write",
  WAITING_THROTTLED: "throttled",
  WAITING_CATCHING_UP: "catching_up",
  "1": "quiet",
  "2": "open_write",
  "3": "throttled",
  "4": "catching_up",
};

const CLASSES: Record<string, string> = {
  ERROR_CLASS_TRANSIENT: "transient",
  ERROR_CLASS_PERMANENT: "permanent",
  ERROR_CLASS_THROTTLED: "throttled",
  "1": "transient",
  "2": "permanent",
  "3": "throttled",
};

function visibleState(s: string | number | undefined): "visible" | "pending" | "failed" | "" {
  switch (s) {
    case "STATE_VISIBLE":
    case 1:
      return "visible";
    case "STATE_PENDING":
    case 2:
      return "pending";
    case "STATE_FAILED":
    case 3:
      return "failed";
    default:
      return "";
  }
}

/**
 * @internal `ctx.analytics().waitVisible(token)`: asks until what the token names is visible, it failed, or the
 * deadline comes.
 */
export async function waitVisible(link: DbLink, token: VisibilityToken, options: WaitVisibleOptions = {}): Promise<Visible> {
  checkCall("ctx.analytics().waitVisible()", options);
  if (!(token instanceof VisibilityToken)) {
    throw new RpcError(400, "invalid", "ctx.analytics().waitVisible() takes a VisibilityToken (VisibilityToken.parse(text))");
  }
  const now = Date.now();
  let end = link.deadline ? link.deadline.getTime() - WAIT_MARGIN_MS : Number.POSITIVE_INFINITY;
  if (options.deadline !== undefined) {
    const ms = durationMs(options.deadline);
    if (ms === undefined || ms < 0) {
      throw new RpcError(400, "invalid", `ctx.analytics().waitVisible(): ${JSON.stringify(options.deadline)} is not a deadline`);
    }
    end = Math.min(end, now + ms);
  }
  let last: NonNullable<DbResult["analyticsVisible"]> = {};
  for (;;) {
    // the whole seconds left, at most 30
    const left = end === Number.POSITIVE_INFINITY ? WAIT_MS : Math.floor((end - Date.now() - 1) / 1000) * 1000;
    if (left < 1000) {
      const details: Record<string, unknown> = { waiting: WAITING[String(last.waiting ?? "")] ?? "", run: last.run ?? "" };
      const until = Number(last.untilUnixMs ?? 0);
      if (until > 0) details.until = until;
      throw new RpcError(503, "visibility_timeout", "what the request wrote is not refreshed yet: retry later", details).withClass(
        "transient",
      );
    }
    const r = await link.syscall({
      analyticsWaitVisible: { requestId: link.requestId, token: Buffer.from(token.bytes), waitMs: Math.min(left, WAIT_MS) },
    });
    if (!r.analyticsVisible) throw internal(new Error("the platform answered a wait for visibility with something else"));
    last = r.analyticsVisible;
    const state = visibleState(last.state);
    if (state === "visible") return { run: last.run ?? "" };
    if (state === "failed") {
      const nodes = last.failed ?? [];
      const names = nodes.map((n) => (n.code ? `${n.node ?? ""} (${n.code})` : (n.node ?? "")));
      const failed = nodes.map((n) => ({
        node: n.node ?? "",
        code: n.code ?? "",
        error: n.error ?? "",
        class: CLASSES[String(n.errorClass ?? "")] ?? "",
      }));
      throw new RpcError(422, "lake_refresh_failed", `a refresh of what the request wrote failed: ${names.join(", ")}`, {
        failed,
        run: last.run ?? "",
      }).withClass("permanent");
    }
  }
}

export interface RefreshOptions<C extends Shape> {
  /**
   * Only the partitions this filter names (partition columns only, as `replace`'s). A filter that names no partition
   * (`Filter.all()`) is sent as such and refused (400 `invalid`): a whole refresh is the one without `partition`.
   */
  partition?: Filter<Infer<C>>;
}

/**
 * What a refresh did: the rows it wrote, and when the data of the analytic copy a model over entities or views read is
 * from (none for a model over lake tables; for a model over a history, the moment the lake had the history up to).
 */
export interface Refreshed {
  /** The rows written (0 while `queued`). */
  rows: number;
  asOf?: Date;
  /**
   * After a refresh of partitions: how many partitions the table still holds that an earlier declaration of the model
   * computed (0: every row is this declaration's). The table mixes the two declarations' rows until it is 0, and its
   * readers see it so: a plugin that must not show a mixed table refreshes every partition first.
   */
  stalePartitions: number;
  /** The refresh run that runs it (`celobus lake runs show <run>`). */
  run: string;
  /**
   * The model refreshes automatically (`RefreshPolicy.auto()`): it is asked for in the next refresh run, which runs it
   * and everything downstream in order, and has not run yet (`rows` is 0): wait for it with a visibility token
   * (`ctx.lake().settle()`, `ctx.analytics().waitVisible(token)`), never by reading the table at once. A whole refresh of
   * a manual model, or a refresh of partitions, runs at once.
   */
  queued: boolean;
}

type AppendArgs<InRun extends boolean> = InRun extends true
  ? [options?: AppendOptions]
  : [options: AppendOptions & { key: string }];

/** The writes of a lake table (`ctx.lake().table(t)`). */
export class LakeWriter<C extends Shape, InRun extends boolean = boolean> {
  constructor(
    /** @internal */ private readonly link: LakeLink,
    /** @internal */ private readonly table: LakeTableDef<C, false>,
  ) {}

  /**
   * Swaps the partitions `filter` names (partition columns only) for `rows`; a table without partition columns is
   * replaced whole with `Filter.all()`. `{ onDuplicate }` sets its key rule (`OnDuplicate`, by default `'reject'`).
   */
  replace(filter: Filter<Infer<C>>, rows: Iterable<Infer<C>>, options: WriteOptions = {}): Promise<Written> {
    let rule;
    try {
      checkCall("ctx.lake().table(t).replace()", options);
      rule = onDuplicateWire("ctx.lake().table(t).replace()", options.onDuplicate);
    } catch (e) {
      return Promise.reject(e);
    }
    return send(this.link, this.table, "REPLACE", filter.node, "", rule, rows);
  }

  /**
   * Writes each row over the row with the same key, or adds it. `{ onDuplicate }` sets its key rule (two rows of the
   * write with one key: `OnDuplicate`, by default `'reject'`).
   */
  merge(rows: Iterable<Infer<C>>, options: WriteOptions = {}): Promise<Written> {
    let rule;
    try {
      checkCall("ctx.lake().table(t).merge()", options);
      rule = onDuplicateWire("ctx.lake().table(t).merge()", options.onDuplicate);
    } catch (e) {
      return Promise.reject(e);
    }
    return send(this.link, this.table, "MERGE", undefined, "", rule, rows);
  }

  /**
   * Adds the rows, once per write key: `{ key }`, or in a job's run by default the run's id and the number of the
   * append in the run. Outside a run an append without a key is refused (400 `invalid`) before anything is sent.
   * `{ onDuplicate }` sets its key rule (`OnDuplicate`, by default `'reject'`).
   */
  append(rows: Iterable<Infer<C>>, ...args: AppendArgs<InRun>): Promise<Written> {
    const options = (args[0] ?? {}) as AppendOptions;
    let rule;
    try {
      checkCall("ctx.lake().table(t).append()", options);
      rule = onDuplicateWire("ctx.lake().table(t).append()", options.onDuplicate);
    } catch (e) {
      return Promise.reject(e);
    }
    // the number is taken in a run whether or not a key is given, so the defaults stay the same in every attempt
    const fallback = this.link.job.isRun ? `${this.link.job.runId}#${this.link.nextAppend()}` : "";
    const key = options.key ?? fallback;
    if (key.trim() === "") {
      return Promise.reject(
        new RpcError(
          400,
          "invalid",
          `an append of ${this.table.sourceName()} outside a job's run needs { key }: a write run again after an error appends once only under its key`,
        ),
      );
    }
    return send(this.link, this.table, "APPEND", undefined, key, rule, rows);
  }
}

/** The largest row of a write: alone in its chunk, within a session's message (a geometry may be up to 64 MiB). */
export const ROW_BYTES = (68 << 20) - (1 << 20);

/**
 * @internal The rows as chunks of at most `CHUNK_ROWS` rows and `CHUNK_BYTES` bytes, each row its JSON; a row larger
 * than `CHUNK_BYTES` (a large geometry) goes alone in a chunk of its own.
 */
export function chunks(table: LakeTableDef<any, any>, rows: Iterable<unknown>, limit: number = WRITE_ROWS): Buffer[][] {
  const out: Buffer[][] = [[]];
  let size = 0;
  let n = 0;
  for (const r of rows) {
    const b = Buffer.from(stringify(encodeMessage(table, r)));
    if (b.length > ROW_BYTES) {
      throw new RpcError(422, "bulk_limit", `a row of ${table.messageName()} is over ${ROW_BYTES >> 20} MiB`);
    }
    n += 1;
    if (n > limit) {
      throw new RpcError(422, "lake_rows_limit", `a write holds at most ${limit} rows: write the rest in another write`);
    }
    const last = out[out.length - 1]!;
    if (last.length > 0 && (last.length === CHUNK_ROWS || size + b.length > CHUNK_BYTES)) {
      out.push([]);
      size = 0;
    }
    size += b.length;
    out[out.length - 1]!.push(b);
  }
  return out;
}

async function send(
  link: LakeLink,
  table: LakeTableDef<any, any>,
  mode: "APPEND" | "REPLACE" | "MERGE",
  filter: unknown,
  key: string,
  onDuplicate: "ON_DUPLICATE_REJECT" | "ON_DUPLICATE_LAST",
  rows: Iterable<unknown>,
): Promise<Written> {
  if (table.options.plugin) {
    throw internal(new Error(`${table.sourceName()} is another plugin's lake table: a plugin writes only its own`));
  }
  let parts: Buffer[][];
  try {
    parts = chunks(table, rows);
  } catch (e) {
    if (e instanceof RpcError) throw e;
    throw internal(e);
  }
  const name = table.sourceName();
  let write = "0";
  for (let i = 0; i < parts.length; i++) {
    const first = write === "0";
    const r = await link.db.syscall({
      lakeWrite: {
        requestId: link.db.requestId,
        asSystem: link.db.asSystem,
        table: name,
        mode,
        ...(first && filter ? { filter } : {}),
        key: first ? key : "",
        // read from the first chunk, as the filter and the key
        ...(first ? { onDuplicate } : {}),
        rows: parts[i],
        write,
        last: i + 1 === parts.length,
      },
    });
    const out = r.lakeWritten;
    if (!out) throw internal(new Error("the platform answered a lake write with something else"));
    write = String(out.write);
    if (out.committed || out.skipped) return { rows: Number(out.rows), skipped: !!out.skipped };
  }
  throw internal(new Error("the platform did not end the lake write"));
}

/** @internal The descriptor's names of a table's columns, by their keys. */
export function columnNames(table: LakeTableDef<any, any>): Map<string, string> {
  return new Map(messageFields(table).map((f) => [f.key, f.name]));
}

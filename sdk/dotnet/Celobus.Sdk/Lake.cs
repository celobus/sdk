// The workspace's Data Lakehouse: tables of rows kept for analysis and for BI tools, grouped in layers the plugin names
// (`raw`, `core`, `mart`: the platform names none). A plugin declares its layers and its lake tables, writes them from
// its code (usually a job: ReplaceAsync, AppendAsync, MergeAsync) and reads them with LINQ, as its entities.
//
//   public static readonly Layer Raw = new("raw") { Title = "As it arrived" };
//   public static readonly Layer Core = new("core") { Title = "Cleaned" };
//
//   [LakeTable(Layer = "raw", Name = "stock_file", Partition = [nameof(LoadedOn)]), Describe("Stock as the ERP sends it.")]
//   public sealed record StockFileRow(DateOnly LoadedOn, string Sku, string Warehouse, string OnHand);
//
//   [LakeTable(Layer = "core", Partition = [nameof(Day)], Key = [nameof(Day), nameof(Sku), nameof(Warehouse)])]
//   public sealed record Stock(DateOnly Day, string Sku, string Warehouse, decimal OnHand, long? Reserved);
//
//   Plugin.Create("retail").Role(Analyst).Layer(Raw).Layer(Core)
//       .LakeTable<StockFileRow>().LakeTable<Stock>()
//       .LakeRead<Stock>(Analyst)        // who reads it: holders of these roles, every row
//       .LakeReadAsSystem<Stock>()       // and the plugin's own system context
//       .LakeExport<Stock>();            // and other plugins that declare it (.LakeDependency<T>())
//
//   await ctx.Lake().Table<Stock>().MergeAsync(rows);
//   await ctx.Lake().Table<StockFileRow>().ReplaceAsync(Filter<StockFileRow>.Eq(x => x.LoadedOn, day), rows);
//   await ctx.Lake().Table<StockFileRow>().AppendAsync(rows, key: $"erp-{day}");    // the key: required outside a run
//   await ctx.Lake().Table<Stock>().MergeAsync(rows, OnDuplicate.Last);   // of two rows with one key, keep the last
//   var low = await (from s in ctx.Lake().Query<Stock>() where s.OnHand < min orderby s.OnHand select s)
//       .Take(50).ToListAsync();
//
// Writes. A plugin writes only its own tables. Each write is one commit: its rows are all there, or none, and a reader
// never sees half of it. A write holds at most 1,000,000 rows in at most 1,000 partitions; past a million rows at most
// 30,000,000 rows (`WriteRows`) in at most 200 partitions, as many as the workspace's room for a write's files takes,
// sent within an hour; a keyed table with no partition column or one its key does not hold at most 5,000,000; a table
// with a geometry column at most 1,000,000 (422 `lake_rows_limit`, refused before anything is sent past `WriteRows`;
// 422 `lake_partitions_limit`: write fewer rows or partitions at a time). The SDK holds a write's rows (as JSON) until
// it has sent them, in chunks of at most 10,000 rows and 4 MiB (a row over 4 MiB, a large geometry, goes alone in its
// chunk; one over 67 MiB is 422 `bulk_limit`). The writes of one table run one at a time across the workspace (one that
// waits more than 60 s is 503 `lake_busy`); a plugin commits at most 120 writes a minute (`lake_busy` past them: write
// fewer, larger ones) and stages at most two at once; a commit runs at most 50 s (422 `lake_time_limit`, nothing
// written).
//  * ReplaceAsync(filter, rows) swaps the partitions the filter names for the rows: the filter compares partition
//    columns only, and a row it does not select refuses the write (400 `invalid`). A table without partition columns
//    is replaced whole (Filter<T>.All). Run again, it leaves the same table.
//  * AppendAsync(rows, key) adds the rows once per write key: a write whose key the table has had within 32 days adds
//    nothing (Written.Skipped). In a job's run the key is, by default, the run's id and the number of the append in the
//    run, so an attempt that runs again appends nothing twice; elsewhere an append without a key is refused (400
//    `invalid`) before anything is sent: a write may answer an error although it was written, and only its key makes
//    running it again safe.
//  * MergeAsync(rows) writes each row over the row with the same declared key, or adds it; two rows of one write with
//    the same key refuse it (below). Only on a table with a key.
// A row the table cannot hold refuses the whole write (400 `invalid`): a decimal with more than 20 digits before the
// point or 18 after, a text, bytes or JSON value over 1 MiB. The message names the first such row, its place in the
// whole write from 1 (`e.Details["row"]`, with `column`), and its key on a table with one. A write past the lake's memory
// is refused with 422 `lake_memory_limit`, its message giving the write's rows and MiB: write fewer rows at once.
//
// Keys. On a table with a declared key every write keeps the key unique: two rows of the write with one key, an
// append's key the table has, a replace's key of a row it keeps (outside its filter) refuse it with 422
// `lake_duplicate_key`, nothing written: a permanent error (a job's run is not retried) naming the first keys
// (PluginError.DuplicateKeys) and how many (PluginError.Duplicates). The last argument OnDuplicate.Last keeps the last
// row of each key the write gives more than once instead. Declare the partition columns in the key: a key then lives in
// one partition, and a replace never meets the rows it keeps.
//
// Reads. ctx.Lake().Query<T>() takes the joins, filters, groups, aggregates, time buckets, orders, Take and pages of
// ctx.Query<T>(), over lake tables only (the plugin's own, or another plugin's it declares with .LakeDependency<T>()).
// Whoever holds one of a table's read roles reads every row of it; there are no row rules (anyone else: 403
// `permission_denied`). The plugin's system context (ctx.AsSystem(..)) reads only its own tables declared with
// .LakeReadAsSystem<T>() (403 `capability_missing` otherwise). A query runs at most 10 s (422 `lake_time_limit`),
// within the lake's memory (422 `lake_memory_limit`), four of the workspace at once (503 `lake_busy` after a short
// wait); at most 1,000 rows or pages of 100. Never inside a transaction. Decimals read back without trailing zeros
// (1.5). 503 `unavailable` when the workspace has no lake.
//
// SQL. ctx.Lake().Sql(query, args) runs one statement that reads (`select`, `with`), in Lakehouse SQL, as the caller of
// the request (in an agent's run in delegated mode, the person it acts for): what a person, an agent or an analyst's
// tool asks in its own words. The plugin declares the capability `lake:sql` with a reason
// (.Capability(Capability.LakeSql, "..")); 403 `capability_missing` otherwise.
//  * Names: a lake table is `<layer>.<plugin>_<table>` (`raw.shop_orders`), an entity's history the view
//    `<layer>.<plugin>_<entity>` (each version of a row with `valid_from` and `valid_to`): the names BI tools see too.
//    An unqualified name (`shop_orders`) is looked up in the layers of what the caller reads.
//  * Who reads what: the caller reads the plugin's own lake tables and histories one of whose read roles it holds
//    (.LakeRead<T>(..), .HistoryRead<T>(..)), and another plugin's this plugin declares (.LakeDependency<T>(),
//    .HistoryDependency<T>()) and its owner exports, when the caller holds one of its read roles. The plugin's system
//    context (ctx.AsSystem(..)) reads only its own declared so (.LakeReadAsSystem<T>(), .HistoryReadAsSystem<T>()),
//    each read recorded in the workspace's audit; a call without a caller (a job's run that carries none) reads only
//    so (403 `permission_denied` otherwise).
//  * What a statement may use: joins, subqueries, CTEs (recursive too), set operations, window functions, `range`,
//    `generate_series` and `unnest` as tables, and the functions of an allow-list, in PostgreSQL's syntax with a few
//    differences (`7 / 2` is `3.5`; `strftime`, not `to_char`); `format()` takes PostgreSQL's
//    template (`%s`, `%I`, `%L`), `~` is a regular expression's match. Refused: anything but one read, catalogs, files
//    and URLs, extensions, settings, other databases, time travel, spatial functions. A value made by `repeat` or in
//    one row is at most 64 KiB; a statement at most 1 MiB, a parameter at most 64 KiB.
//  * Parameters: `$1`, `$2`, … in order (a long is sent as its text). A value carries no type of its own: it takes
//    the type of what it is compared with (`day >= $1` with a DateOnly reads a date); where that is ambiguous, cast
//    it (`$1::BIGINT + 5`).
//  * The answer (LakeRows<T>): the columns (name and SQL type) and the rows, each a JSON object of its columns by
//    name (read as T by column name: `total_on_hand` fills TotalOnHand). A timestamp is RFC 3339 in UTC (one without a
//    time zone is read as UTC), a decimal its exact text (`"17.5"`, read into a decimal), a blob base64, a date
//    `2026-01-02`, an interval `3 days`, a geometry its WKT, NaN and the infinities `"NaN"`, `"Infinity"`,
//    `"-Infinity"`; integers are numbers. Lists, structs and maps are arrays and objects, the values in them in
//    their plain JSON form (a timestamp `2026-01-02 03:04:05.5+00`, a decimal a number): `unnest` them or
//    cast to text for the forms above. A column without a name gets PostgreSQL's (`count`, `?column?`); a name
//    an earlier column has gets a suffix (`id_1`). At most 10,000 rows and 4 MiB of rows: past either, the rows read
//    so far and Cut. One row alone may be larger, up to 60 MiB (422 `query_response_limit` past it).
//  * Limits: 10 s (422 `lake_time_limit`), the lake's memory (422 `lake_memory_limit`), four lake queries of the
//    workspace at once (503 `lake_busy`); it runs apart from any declared transaction; 503 `unavailable` when the
//    workspace has no lake.
//  * Errors say what to change: 400 `invalid` (a syntax error with its place; a statement that does not read; a
//    function, type, column or form not offered; a name the caller cannot read, with the names it can), 403
//    `permission_denied` (a table or history whose read roles the caller does not hold, or that this plugin does not
//    declare or its owner does not export), 403 `capability_missing` (no `lake:sql`; a system context's read not
//    declared so).
//
//   var top = await ctx.Lake().Sql<SkuTotal>(
//       "select sku, sum(on_hand) as total from core.retail_stock where day >= $1 group by sku order by total desc limit 10",
//       new DateOnly(2026, 1, 1));                                 // top.Columns, top.Rows, top.Cut
//
// Models. A lake table may be computed by the platform from other tables: its model
// (.Model(query)) is LINQ over LakeModel.From<T>() whose row is the table's, over lake tables (the plugin's own its
// system context reads, or another plugin's it declares and whose owner lets models copy it: .LakeExportToModels<T>()),
// or over the plugin's own entities and analytic views, or over the history of one of its entities
// (LakeModel.History<T>()); never lake tables with entities or views. A refresh replaces the whole table with its rows
// (with a partition filter, only the partitions it names), in one commit; the rows never pass through the plugin. A
// refresh holds at most 1,000,000 rows; a model over lake tables only, without a spatial join or a geometry column,
// past a million rows in at most 200 partitions (422 `lake_model_rows_limit`, `lake_partitions_limit`: refresh by
// partition); a text it parses (Query.Parse<decimal>(f.OnHand)) that does not read as its type fails it, naming the
// column (422 `lake_model_parse`); on a table with a key, rows giving a key twice (or a key of a row the refresh keeps)
// fail it, naming the keys (422 `lake_model_duplicate`); after the model's declaration changed, a refresh of partitions
// answers how many partitions still hold the earlier declaration's rows (Refreshed.StalePartitions): the table mixes
// them until it is 0. A model over entities or views reads them as the plugin's system context (its authz:bypass of
// read must cover every entity under it: 403 `capability_missing`), from the workspace's analytic copy, and the read is
// audited: 503 `unavailable` while the copy is not ready or is older than what the table was last computed from (it
// waits up to 10 s for the copy to catch up: retry later); Refreshed.AsOf says when its data is from.
//
//   .LakeTable<Stock>()
//   .Model(from f in LakeModel.From<StockFileRow>()
//          where f.Sku != ""
//          select new Stock(f.LoadedOn, f.Sku, Query.Parse<decimal>(f.OnHand)))
//   var r = await ctx.Lake().RefreshAsync(Filter<Stock>.Eq(x => x.Day, day));    // r.Rows, r.AsOf
//
// Automatic refreshes. A model says when it runs (.Model(query, refresh: ..), RefreshPolicy). Over lake tables or a
// history it refreshes automatically when not said (RefreshPolicy.Auto()): after a write commits to a table it reads
// (directly, or through other models), the platform runs it in the next refresh run, with every model and load
// downstream of it in order, once the table's writes are quiet for 30 s (.Quiet(..)), at once when the request that
// wrote them settles (ctx.Lake().SettleAsync()), and at the latest 10 minutes after the change (.MaxLag(..)), writes
// still coming or not. A model over entities or views has nothing in the lake to watch: it is manual when not said, and
// automatic only with a longest lag (RefreshPolicy.Auto().MaxLag(TimeSpan.FromMinutes(15)), at least 1 minute), run
// that often. RefreshPolicy.Manual(): only when the plugin asks. ctx.Lake().RefreshAsync<T>() of an automatic model
// does not run it: it asks for it in the next run (Refreshed.Queued, Refreshed.Run, no rows yet). A load of an entity
// stored in OLAP (Olap.cs) refreshes so too, after the models it reads.
//
// Reading what a request wrote. The token SettleAsync answers names the tables the request wrote, each with its
// version: ctx.Analytics().WaitVisibleAsync(token) waits until every automatic model and load downstream of them is
// built from those writes and the request's analytic reads see them. Pass the token on as text (token.ToString(),
// VisibilityToken.Parse); wait in the request that reads, or in a follow-up job given the token, never in the job that
// writes (a run retried would write again).
//
//   var token = await ctx.Lake().SettleAsync();                  // after the writes
//   await ctx.Jobs.Enqueue(new Notify(token.ToString()));
//   // the follow-up job:
//   await ctx.Analytics().WaitVisibleAsync(VisibilityToken.Parse(p.Token));
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Text.Json.Nodes;
using Celobus.V1;
using Google.Protobuf;

namespace Celobus.Sdk;

/// <summary>A layer of the lake: a name (snake_case, at most 32 characters) and a title: <c>new("raw") { Title = "As it arrived" }</c>.</summary>
public sealed record Layer(string Name)
{
    public string Title { get; init; } = "";
}

/// <summary>
/// The row of a lake table: a record whose public properties are its columns (scalars, enums and refs, never a list, a
/// message or an encrypted field), declared with <c>.LakeTable&lt;T&gt;()</c>, written with
/// <c>ctx.Lake().Table&lt;T&gt;()</c> and read with <c>ctx.Lake().Query&lt;T&gt;()</c>. Its <c>[Describe]</c> is the
/// table's description. With <see cref="Plugin"/>, another plugin's exported table this plugin reads
/// (<c>[LakeTable(Plugin = "retail", Name = "stock")]</c>, declared with <c>.LakeDependency&lt;T&gt;()</c>).
/// </summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false)]
public sealed class LakeTableAttribute : Attribute
{
    /// <summary>The name of the layer the table belongs to (one the plugin declares with <c>.Layer(..)</c>).</summary>
    public string? Layer { get; set; }

    /// <summary>The table's name (snake_case, at most 32 characters); null: the type's name in snake_case.</summary>
    public string? Name { get; set; }

    /// <summary>Another plugin's table: its owner's plugin id (null: a table of this plugin).</summary>
    public string? Plugin { get; set; }

    /// <summary>
    /// The partition columns, in order (at most 4; <c>nameof(Day)</c>): what a replace swaps. Required <c>string</c>,
    /// <c>bool</c>, <c>int</c>, <c>long</c>, <c>Guid</c>, <c>DateOnly</c> or enum columns.
    /// </summary>
    public string[] Partition { get; set; } = [];

    /// <summary>The key columns (at most 8): what a merge writes over. Partition-like columns, a timestamp or a ref.</summary>
    public string[] Key { get; set; } = [];
}

/// <summary>What a write did: the rows it carried, and whether an append was skipped (its key was written before).</summary>
public sealed record Written(long Rows, bool Skipped);

/// <summary>
/// What a write of a table with a declared key (<see cref="LakeTableAttribute.Key"/>) does with a key that is taken:
/// given by two of its rows, by a row the table has (an append), or by a row a replace keeps (outside its filter). A merge
/// writes over the table's rows with its keys, as always.
/// </summary>
public enum OnDuplicate
{
    /// <summary>
    /// Nothing is written: the write is refused with 422 <c>lake_duplicate_key</c>, a permanent error naming the first 10
    /// keys (<see cref="PluginError.DuplicateKeys"/>) and how many (<see cref="PluginError.Duplicates"/>). The default.
    /// </summary>
    Reject,

    /// <summary>
    /// Of the write's rows with one key, the last one is kept; a key the table has is still refused as with
    /// <see cref="Reject"/> (an append adds new keys only: a merge writes over rows). Only on a table with a declared key.
    /// </summary>
    Last,
}

/// <summary>
/// What a refresh did: the rows it wrote, and when the data of the analytic copy a model over entities or views read is
/// from (null for a model over lake tables; for a model over a history, the moment the lake had the history up to); or,
/// for a model that refreshes automatically, that it was asked for in the next refresh run (<see cref="Queued"/>).
/// </summary>
/// <param name="Rows">The rows it wrote.</param>
/// <param name="AsOf">When the analytic copy's data a model over entities or views read is from (null over lake tables).</param>
/// <param name="StalePartitions">
/// After a refresh of partitions: how many partitions the table still holds that an earlier declaration of the model
/// computed (0: every row is this declaration's). The table mixes the two declarations' rows until it is 0, and its
/// readers see it so.
/// </param>
/// <param name="Run">The refresh run that runs it (<c>celobus lake runs show &lt;run&gt;</c>).</param>
/// <param name="Queued">
/// The model refreshes automatically (<see cref="RefreshPolicy.Auto"/>): it is asked for in the next refresh run, which
/// runs it and everything downstream in order, and has not run yet (<see cref="Rows"/> is 0). A whole refresh of a
/// manual model, or a refresh of partitions, runs at once. Wait for it with a visibility token
/// (<see cref="Lake.SettleAsync"/>, <see cref="Analytics.WaitVisibleAsync"/>), never by reading the table at once.
/// </param>
public sealed record Refreshed(long Rows, DateTimeOffset? AsOf, long StalePartitions, string Run = "", bool Queued = false);

/// <summary>
/// How the platform refreshes a model or a load (<c>.Model(query, refresh: ..)</c>, <c>.Load&lt;T&gt;(query, refresh: ..)</c>).
/// <para>
/// <see cref="Auto"/> (the default of a model over lake tables or a history, and of a load): after the tables it reads
/// change, the platform runs it in a refresh run, with every model and load downstream, in order: once its sources had
/// no write for the quiet period (30 s), once the request that wrote them settles (<c>ctx.Lake().SettleAsync()</c>),
/// and at the latest after the longest lag (10 minutes). <c>ctx.Lake().RefreshAsync&lt;T&gt;()</c> and a snapshot's
/// <c>RequestAsync()</c> ask for it in the next run. A model over entities or views has nothing in the lake to watch: it
/// refreshes automatically only with a longest lag (<c>RefreshPolicy.Auto().MaxLag(..)</c>, at least 1 minute), and is
/// manual without one.
/// </para>
/// <para><see cref="Manual"/>: only when the plugin asks.</para>
/// </summary>
public sealed record RefreshPolicy
{
    private RefreshPolicy(bool auto) => IsAuto = auto;

    internal bool IsAuto { get; }
    internal uint? QuietMs { get; private init; }
    internal uint? MaxLagMs { get; private init; }

    /// <summary>Refreshed by the platform after what it reads changes.</summary>
    public static RefreshPolicy Auto() => new(true);

    /// <summary>Refreshed only when the plugin asks (<c>ctx.Lake().RefreshAsync&lt;T&gt;()</c>, a snapshot's <c>RequestAsync()</c>).</summary>
    public static RefreshPolicy Manual() => new(false);

    /// <summary>How long its sources go without a write before it runs (1 s to 1 hour; 30 s when not said).</summary>
    public RefreshPolicy Quiet(TimeSpan quiet) => this with { QuietMs = Millis(quiet) };

    /// <summary>
    /// The longest it waits after a change of its sources, writes still coming or not (10 s to 1 day; 10 minutes when not
    /// said). A model over entities or views runs this often.
    /// </summary>
    public RefreshPolicy MaxLag(TimeSpan maxLag) => this with { MaxLagMs = Millis(maxLag) };

    private static uint Millis(TimeSpan t) => (uint)Math.Clamp(t.TotalMilliseconds, 0, uint.MaxValue);

    /// <summary>The descriptor's <c>refresh</c>: <c>{"mode", "quiet_ms"?, "max_lag_ms"?}</c>.</summary>
    internal JsonObject ToJson()
    {
        var o = new JsonObject { ["mode"] = IsAuto ? "auto" : "manual" };
        if (QuietMs is { } q) o["quiet_ms"] = q;
        if (MaxLagMs is { } l) o["max_lag_ms"] = l;
        return o;
    }
}

/// <summary>
/// What a request wrote to the lake, as <c>ctx.Lake().SettleAsync()</c> answers it:
/// <c>ctx.Analytics().WaitVisibleAsync(token)</c> waits until every automatic model and load downstream of it is built
/// from it. Valid 30 days, in this workspace and plugin only; as text (<see cref="ToString"/>, <see cref="Parse"/>) it is
/// URL-safe.
/// </summary>
public sealed class VisibilityToken : IEquatable<VisibilityToken>
{
    private readonly byte[] _bytes;

    internal VisibilityToken(byte[] bytes) => _bytes = bytes;

    /// <summary>The token's bytes.</summary>
    public ReadOnlyMemory<byte> Bytes => _bytes;

    /// <summary>A token from its text (<see cref="ToString"/>); 400 <c>invalid</c> when the text is not one.</summary>
    public static VisibilityToken Parse(string text)
    {
        var t = text.Trim();
        // base64url without padding only: no `=`, nothing between its characters
        if (t.Any(c => c == '=' || char.IsWhiteSpace(c))) throw PluginError.Invalid("not a visibility token");
        try
        {
            return new VisibilityToken(System.Buffers.Text.Base64Url.DecodeFromChars(t));
        }
        catch (FormatException)
        {
            throw PluginError.Invalid("not a visibility token");
        }
    }

    /// <summary>The token as URL-safe text: base64url without padding.</summary>
    public override string ToString() => System.Buffers.Text.Base64Url.EncodeToString(_bytes);

    public bool Equals(VisibilityToken? other) => other is not null && _bytes.AsSpan().SequenceEqual(other._bytes);

    public override bool Equals(object? obj) => obj is VisibilityToken t && Equals(t);

    public override int GetHashCode()
    {
        var h = new HashCode();
        h.AddBytes(_bytes);
        return h.ToHashCode();
    }
}

/// <summary>A column of a lake SQL answer: its name and SQL type (<c>BIGINT</c>, <c>VARCHAR</c>, <c>DECIMAL(38,18)</c>).</summary>
public sealed record LakeColumn(string Name, string Type);

/// <summary>The answer of <c>ctx.Lake().Sql(..)</c>: its columns, its rows, and whether there were more.</summary>
/// <param name="Columns">Its columns, in order.</param>
/// <param name="Rows">Its rows, each read from its columns by name.</param>
/// <param name="Cut">More than 10,000 rows or 4 MiB: <paramref name="Rows"/> are the first ones.</param>
public sealed record LakeRows<T>(IReadOnlyList<LakeColumn> Columns, IReadOnlyList<T> Rows, bool Cut);

/// <summary>What <c>ctx.Analytics().WaitVisibleAsync(..)</c> found: the refresh run that built the last of it (empty: nothing reads what the token names).</summary>
public sealed record Visible(string Run);

/// <summary>
/// The workspace's Data Lakehouse (<c>ctx.Lake()</c>): the writes of the plugin's lake tables, and LINQ over lake tables.
/// </summary>
public sealed class Lake
{
    private readonly Ctx _ctx;

    internal Lake(Ctx ctx) => _ctx = ctx;

    /// <summary>The writes of one of the plugin's lake tables (a <c>[LakeTable]</c> record).</summary>
    public LakeWriter<T> Table<T>() where T : class => new(_ctx);

    /// <summary>
    /// A query of lake tables from the root <typeparamref name="T"/> (the plugin's own, or another plugin's it declares):
    /// the LINQ of <c>ctx.Query&lt;T&gt;()</c>, read with <c>ToListAsync</c>, <c>FirstOrDefaultAsync</c>,
    /// <c>CountAsync</c> or <c>PageAsync</c>. Every source of it starts from <c>ctx.Lake().Query&lt;T&gt;()</c>.
    /// </summary>
    public CelobusQuery<T> Query<T>() where T : class
    {
        if (!Schema.IsLakeTable(typeof(T)))
            throw new InvalidOperationException($"{typeof(T).Name} has no [LakeTable] attribute: ctx.Lake() reads lake tables only");
        return new(_ctx, Engine.Lake);
    }

    /// <summary>
    /// A query of the history of the entity <typeparamref name="T"/> (History.cs): its changes as
    /// <see cref="HistoryRow{T}"/>, filtered, grouped and ordered by the entity's kept columns (<c>h.Row.Status</c>) and
    /// the history's own (<c>h.ValidFrom</c>); <c>.EachDay()</c> reads it per day. The plugin's own entity, or another
    /// plugin's it declares with <c>.HistoryDependency&lt;T&gt;()</c>.
    /// </summary>
    public CelobusQuery<HistoryRow<T>> History<T>() where T : class
    {
        if (!Schema.IsEntity(typeof(T)) && !Schema.IsForeignEntity(typeof(T)))
            throw new InvalidOperationException($"{typeof(T).Name} has no [Entity] attribute: a history is an entity's");
        return new(_ctx, Engine.Lake);
    }

    /// <summary>
    /// Runs the model of the plugin's lake table <typeparamref name="T"/> (<c>.Model(..)</c>): the platform computes its
    /// rows and replaces the whole table with them, in one commit. A model that refreshes automatically
    /// (<see cref="RefreshPolicy.Auto"/>) is not run by the call: it is asked for in the next refresh run, which refreshes
    /// the models it reads first and the loads that read it after (<see cref="Refreshed.Queued"/>, no rows yet).
    /// </summary>
    public Task<Refreshed> RefreshAsync<T>() where T : class => Refresh<T>(null);

    /// <summary>
    /// Runs the model of <typeparamref name="T"/> over the partitions <paramref name="partition"/> names (partition
    /// columns only, as a replace's filter): the model's rows of those partitions replace them. After the model's
    /// declaration changed, the answer says how many partitions still hold the earlier declaration's rows
    /// (<see cref="Refreshed.StalePartitions"/>). A
    /// filter that names no partition (<c>Filter&lt;T&gt;.All</c>) is sent as such and refused (400 <c>invalid</c>): a
    /// whole refresh is <see cref="RefreshAsync{T}()"/>.
    /// </summary>
    public Task<Refreshed> RefreshAsync<T>(Filter<T> partition) where T : class =>
        Refresh<T>(partition.Node ?? new DbFilter());

    /// <summary>
    /// Says that the request is done writing the lake: the models and loads that refresh automatically and read what it
    /// wrote need not wait for their quiet period (they run in the next refresh run). Answers a token of what it wrote,
    /// which <c>ctx.Analytics().WaitVisibleAsync(token)</c> waits on, in this request or another one (pass it on as text:
    /// <c>token.ToString()</c>, <see cref="VisibilityToken.Parse"/>). A request that wrote nothing answers a token that is
    /// visible at once; a request that never settles is done when it ends. Wait in the request that reads, or in a
    /// follow-up job given the token: never in the job that writes (a retried run would write again). 503
    /// <c>unavailable</c> when the workspace has no lake; never inside a transaction.
    /// </summary>
    public async Task<VisibilityToken> SettleAsync()
    {
        var r = await _ctx.Syscall(new Syscall { LakeSettle = new LakeSettle { RequestId = _ctx.Request.Id } });
        var settled = r.LakeSettled ?? throw PluginError.Unavailable("platform: a settle was answered with something else");
        return new VisibilityToken(settled.Token.ToByteArray());
    }

    /// <summary>
    /// One statement that reads (<c>select</c>, <c>with</c>) over the lake, in Lakehouse SQL, as the caller of the request
    /// (in an agent's run in delegated mode, the person it acts for; in the system context, the plugin's own tables
    /// declared so): "SQL" in Lake.cs. Its columns and its rows, each a JSON object of its columns by name; at most
    /// 10,000 rows or 4 MiB: past either, the rows read so far and <see cref="LakeRows{T}.Cut"/>.
    /// </summary>
    /// <param name="query">The SQL text, with <c>$1</c>, <c>$2</c>, … where the values go.</param>
    /// <param name="args">The values of <c>$1</c>, <c>$2</c>, …, as JSON (a <c>long</c> as its text); each is a value,
    /// never SQL.</param>
    public Task<LakeRows<JsonElement>> Sql(string query, params object?[] args) => RunSql(query, args);

    /// <summary>
    /// <see cref="Sql(string, object?[])"/> with each row read as <typeparamref name="T"/> by column name (a
    /// <c>[Message]</c> record: <c>select sku, sum(on_hand) as total ..</c> fills <c>Sku</c> and <c>Total</c>).
    /// </summary>
    public async Task<LakeRows<T>> Sql<T>(string query, params object?[] args)
    {
        var a = await RunSql(query, args);
        return new LakeRows<T>(a.Columns,
            [.. a.Rows.Select(row => row.Deserialize<T>(CelobusJson.Options) ?? throw PluginError.Unavailable("platform: an empty row"))],
            a.Cut);
    }

    private async Task<LakeRows<JsonElement>> RunSql(string query, object?[]? args)
    {
        if (string.IsNullOrWhiteSpace(query)) throw PluginError.Internal();
        var r = await _ctx.Syscall(new Syscall
        {
            LakeSql = new LakeSql
            {
                RequestId = _ctx.Request.Id, Query = query, AsSystem = _ctx.System,
                Params = ByteString.CopyFromUtf8(JsonSerializer.Serialize(args ?? [null], CelobusJson.Options)),
            },
        });
        var rows = r.LakeSqlRows ?? throw PluginError.Unavailable("platform: lake SQL was answered with something else");
        return new LakeRows<JsonElement>(
            [.. rows.Columns.Select(c => new LakeColumn(c.Name, c.Type))],
            [.. rows.Rows.Select(row => JsonSerializer.Deserialize<JsonElement>(row.Span))],
            rows.Cut);
    }

    /// <summary>How long before a request's deadline a wait gives up, to answer in time.</summary>
    private static readonly TimeSpan WaitMargin = TimeSpan.FromSeconds(2);

    private static string WaitingWord(AnalyticsVisible.Types.Waiting w) => w switch
    {
        AnalyticsVisible.Types.Waiting.Quiet => "quiet",
        AnalyticsVisible.Types.Waiting.OpenWrite => "open_write",
        AnalyticsVisible.Types.Waiting.Throttled => "throttled",
        AnalyticsVisible.Types.Waiting.CatchingUp => "catching_up",
        _ => "",
    };

    private static string ClassWord(V1.ErrorClass c) => c switch
    {
        V1.ErrorClass.Permanent => "permanent",
        V1.ErrorClass.Transient => "transient",
        V1.ErrorClass.Throttled => "throttled",
        _ => "",
    };

    /// <summary>The wait of <c>ctx.Analytics().WaitVisibleAsync(..)</c>.</summary>
    internal static async Task<Visible> WaitVisible(Ctx ctx, VisibilityToken token, TimeSpan? deadline)
    {
        var now = DateTimeOffset.UtcNow;
        var end = ctx.Request.Deadline - WaitMargin;
        if (deadline is { } d && now + d < end) end = now + d;
        var last = new AnalyticsVisible();
        var bytes = ByteString.CopyFrom(token.Bytes.Span);
        while (true)
        {
            // the whole seconds left, at most 30
            var left = Math.Floor(Math.Max(0, (end - DateTimeOffset.UtcNow).TotalMilliseconds) / 1000) * 1000;
            if (left < 1000)
            {
                var details = new JsonObject { ["waiting"] = WaitingWord(last.Waiting), ["run"] = last.Run };
                if (last.UntilUnixMs > 0) details["until"] = last.UntilUnixMs;
                throw new PluginError(503, "visibility_timeout", "what the request wrote is not refreshed yet: retry later", details)
                    .WithClass(ErrorClass.Transient);
            }
            var r = await ctx.Syscall(new Syscall
            {
                AnalyticsWaitVisible = new AnalyticsWaitVisible { RequestId = ctx.Request.Id, Token = bytes, WaitMs = (uint)Math.Min(30_000, left) },
            });
            last = r.AnalyticsVisible ?? throw PluginError.Unavailable("platform: a wait for visibility was answered with something else");
            switch (last.State)
            {
                case AnalyticsVisible.Types.State.Visible:
                    return new Visible(last.Run);
                case AnalyticsVisible.Types.State.Failed:
                    var names = last.Failed.Select(n => n.Code.Length == 0 ? n.Node : $"{n.Node} ({n.Code})");
                    var failed = new JsonArray([.. last.Failed.Select(n => (JsonNode)new JsonObject
                    {
                        ["node"] = n.Node, ["code"] = n.Code, ["error"] = n.Error, ["class"] = ClassWord(n.ErrorClass),
                    })]);
                    throw new PluginError(422, "lake_refresh_failed",
                            $"a refresh of what the request wrote failed: {string.Join(", ", names)}",
                            new JsonObject { ["failed"] = failed, ["run"] = last.Run })
                        .WithClass(ErrorClass.Permanent);
            }
        }
    }

    private async Task<Refreshed> Refresh<T>(DbFilter? filter) where T : class
    {
        if (!Schema.IsLakeTable(typeof(T)))
            throw new InvalidOperationException($"{typeof(T).Name} has no [LakeTable] attribute");
        if (Schema.LakeOwner(typeof(T)) is { } owner)
            throw new InvalidOperationException($"{typeof(T).Name} is a lake table of {owner}: a plugin refreshes only its own");
        var r = new LakeRefresh { RequestId = _ctx.Request.Id, Table = Schema.LakeName(typeof(T)), AsSystem = _ctx.System };
        if (filter is not null) r.Filter = filter;
        var answer = (await _ctx.Syscall(new Syscall { LakeRefresh = r })).LakeRefreshed
                     ?? throw PluginError.Unavailable("platform: the lake refresh was answered with something else");
        return new Refreshed((long)answer.Rows, answer.AsOf > 0 ? DateTimeOffset.FromUnixTimeMilliseconds(answer.AsOf) : null,
            (long)answer.StalePartitions, answer.Run, answer.Queued);
    }
}

/// <summary>The writes of the lake table <typeparamref name="T"/> (<c>ctx.Lake().Table&lt;T&gt;()</c>).</summary>
public sealed class LakeWriter<T> where T : class
{
    /// <summary>The rows of one write, of one chunk of it, and the bytes of a chunk's rows.</summary>
    public const int WriteRows = 30_000_000;
    public const int ChunkRows = 10_000;
    public const int ChunkBytes = 4 << 20;

    /// <summary>The largest row of a write: alone in its chunk, within a session's message (a geometry may be up to 64 MiB).</summary>
    internal const int RowBytes = Runtime.MaxMessage - (1 << 20);

    private readonly Ctx _ctx;

    internal LakeWriter(Ctx ctx) => _ctx = ctx;

    /// <summary>
    /// Swaps the partitions <paramref name="filter"/> names (partition columns only) for <paramref name="rows"/>; a table
    /// without partition columns is replaced whole with <c>Filter&lt;T&gt;.All</c>. On a table with a key, a key two of
    /// the rows give, or a row the replace keeps (outside the filter) has, is refused (422 <c>lake_duplicate_key</c>,
    /// nothing written) unless <paramref name="onDuplicate"/> keeps the last row of a key the rows give twice.
    /// </summary>
    public Task<Written> ReplaceAsync(Filter<T> filter, IEnumerable<T> rows, OnDuplicate onDuplicate = OnDuplicate.Reject) =>
        Send(LakeWrite.Types.Mode.Replace, filter.Node, "", onDuplicate, rows);

    /// <summary>
    /// Writes each row over the row with the same key, or adds it. Two rows with one key refuse it (422
    /// <c>lake_duplicate_key</c>, nothing written) unless <paramref name="onDuplicate"/> keeps the last of them.
    /// </summary>
    public Task<Written> MergeAsync(IEnumerable<T> rows, OnDuplicate onDuplicate = OnDuplicate.Reject) =>
        Send(LakeWrite.Types.Mode.Merge, null, "", onDuplicate, rows);

    /// <summary>
    /// Adds the rows, once per write key (at most 512 bytes): <paramref name="key"/>, or in a job's run by default the
    /// run's id and the number of the append in the run. Outside a run an append without a key is refused (400
    /// <c>invalid</c>) before anything is sent. On a table with a key, a key the table has, or two of the rows give, is
    /// refused (422 <c>lake_duplicate_key</c>, nothing written); <paramref name="onDuplicate"/>
    /// <see cref="OnDuplicate.Last"/> keeps the last row of a key the rows give twice (a key the table has is still
    /// refused).
    /// </summary>
    public Task<Written> AppendAsync(IEnumerable<T> rows, string? key = null, OnDuplicate onDuplicate = OnDuplicate.Reject)
    {
        // the number is taken in a run whether or not a key is given, so the defaults stay the same in every attempt
        var fallback = _ctx.Job.IsRun ? $"{_ctx.Job.RunId}#{LakeAppends.Next(_ctx.Request)}" : "";
        key ??= fallback;
        if (string.IsNullOrWhiteSpace(key))
            return Task.FromException<Written>(PluginError.Invalid(
                $"an append of {Schema.LakeName(typeof(T))} outside a job's run needs a key: a write run again after an error appends once only under its key"));
        return Send(LakeWrite.Types.Mode.Append, null, key, onDuplicate, rows);
    }

    /// <summary>
    /// The rows as chunks of at most <see cref="ChunkRows"/> rows and <see cref="ChunkBytes"/> bytes, each row its JSON; a
    /// row larger than <see cref="ChunkBytes"/> (a large geometry) goes alone in a chunk of its own.
    /// </summary>
    internal static List<List<ByteString>> Chunks(IEnumerable<T> rows, long limit = WriteRows)
    {
        var out_ = new List<List<ByteString>> { new() };
        var (size, n) = (0, 0L);
        foreach (var r in rows)
        {
            var b = ByteString.CopyFrom(RowJson(JsonSerializer.SerializeToUtf8Bytes(r, CelobusJson.Options)));
            if (b.Length > RowBytes)
                throw new PluginError(422, "bulk_limit", $"a row of {typeof(T).Name} is over {RowBytes >> 20} MiB");
            n++;
            if (n > limit)
                throw new PluginError(422, "lake_rows_limit", $"a write holds at most {limit} rows: write the rest in another write");
            if (out_[^1].Count > 0 && (out_[^1].Count == ChunkRows || size + b.Length > ChunkBytes))
            {
                out_.Add([]);
                size = 0;
            }
            size += b.Length;
            out_[^1].Add(b);
        }
        return out_;
    }

    /// <summary>
    /// A row's JSON with every character from U+007F on written as itself (UTF-8), as the other SDKs write it: the
    /// writer escapes some (a character outside the basic plane, U+2028), and a row's bytes decide its chunk.
    /// </summary>
    internal static byte[] RowJson(byte[] json)
    {
        if (Array.IndexOf(json, (byte)'\\') < 0) return json;
        var text = System.Text.Encoding.UTF8.GetString(json);
        var out_ = new System.Text.StringBuilder(text.Length);
        for (var i = 0; i < text.Length; i++)
        {
            var c = text[i];
            if (c != '\\' || i + 1 >= text.Length)
            {
                out_.Append(c);
                continue;
            }
            if (text[i + 1] != 'u' || i + 5 >= text.Length || !ushort.TryParse(text.AsSpan(i + 2, 4),
                    System.Globalization.NumberStyles.HexNumber, null, out var code) || code < 0x7F)
            {
                out_.Append(c).Append(text[i + 1]); // another escape, or a control character: as written
                i++;
                continue;
            }
            var ch = (char)code;
            if (char.IsHighSurrogate(ch) && i + 11 < text.Length && text[i + 6] == '\\' && text[i + 7] == 'u'
                && ushort.TryParse(text.AsSpan(i + 8, 4), System.Globalization.NumberStyles.HexNumber, null, out var low)
                && char.IsLowSurrogate((char)low))
            {
                out_.Append(ch).Append((char)low);
                i += 11;
            }
            else if (char.IsSurrogate(ch))
            {
                out_.Append(text, i, 6); // a lone surrogate stays escaped
                i += 5;
            }
            else
            {
                out_.Append(ch);
                i += 5;
            }
        }
        return System.Text.Encoding.UTF8.GetBytes(out_.ToString());
    }

    private async Task<Written> Send(LakeWrite.Types.Mode mode, DbFilter? filter, string key, OnDuplicate onDuplicate,
        IEnumerable<T> rows)
    {
        if (!Schema.IsLakeTable(typeof(T)))
            throw new InvalidOperationException($"{typeof(T).Name} has no [LakeTable] attribute");
        if (Schema.LakeOwner(typeof(T)) is { } owner)
            throw new InvalidOperationException($"{typeof(T).Name} is a lake table of {owner}: a plugin writes only its own");
        var parts = Chunks(rows);
        var table = Schema.LakeName(typeof(T));
        ulong write = 0;
        for (var i = 0; i < parts.Count; i++)
        {
            var first = write == 0;
            var w = new LakeWrite
            {
                RequestId = _ctx.Request.Id, Table = table, Mode = mode, Key = first ? key : "", Write = write,
                Last = i + 1 == parts.Count, AsSystem = _ctx.System,
                // read from the first chunk, as the filter and the key
                OnDuplicate = !first ? V1.OnDuplicate.Unspecified
                    : onDuplicate == OnDuplicate.Last ? V1.OnDuplicate.Last : V1.OnDuplicate.Reject,
            };
            if (first && filter is not null) w.Filter = filter;
            w.Rows.AddRange(parts[i]);
            var r = await _ctx.Syscall(new Syscall { LakeWrite = w });
            var answer = r.LakeWritten ?? throw PluginError.Unavailable("platform: the lake write was answered with something else");
            write = answer.Write;
            if (answer.Committed || answer.Skipped) return new Written((long)answer.Rows, answer.Skipped);
        }
        throw PluginError.Unavailable("platform: the lake write was not ended");
    }
}

/// <summary>The lake appends of each request or run so far (a run's default write key is its id and the append's number).</summary>
internal static class LakeAppends
{
    private sealed class Count
    {
        public int N;
    }

    private static readonly ConditionalWeakTable<RequestInfo, Count> Appends = new();

    /// <summary>The number of the request's next append (1 first), whichever context of it appends.</summary>
    public static int Next(RequestInfo request) => Interlocked.Increment(ref Appends.GetOrCreateValue(request).N);
}

internal static partial class Schema
{
    /// <summary>The row of a lake table (<c>[LakeTable]</c>).</summary>
    public static bool IsLakeTable(Type t) => t.IsClass && t.IsDefined(typeof(LakeTableAttribute), false);

    public static LakeTableAttribute? LakeOf(Type t) => t.GetCustomAttribute<LakeTableAttribute>(false);

    /// <summary>The owner of another plugin's lake table; null for one of this plugin's (or any other type).</summary>
    public static string? LakeOwner(Type t) => t.IsClass ? LakeOf(t)?.Plugin : null;

    /// <summary>A lake table's name in its plugin: <c>[LakeTable(Name = ..)]</c>, or the type's name in snake_case.</summary>
    public static string LakeName(Type t) => LakeOf(t)?.Name ?? Names.Snake(t.Name);

    /// <summary>A lake table's name in a query: its own name, or <c>&lt;plugin&gt;.&lt;table&gt;</c>.</summary>
    public static string LakeSource(Type t) => LakeOwner(t) is { } p ? $"{p}.{LakeName(t)}" : LakeName(t);
}

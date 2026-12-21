// The context of one request: who calls, the request itself, calls to dependencies, the plugin's entities and declared
// transactions (Db.cs), the reads of dependencies' entities (Query), SQL sent as text (Sql), the workspace directory,
// the runs of the plugin's agents (Agents.cs), notifications (Notify.cs), background jobs (Jobs.cs), logging. Events
// answer `unavailable`. A job's run has a context of its own kind: `ctx.Job` is the run.
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;
using Celobus.Sdk.Ui;
using Celobus.V1;
using Google.Protobuf;
using Microsoft.Extensions.Logging;

namespace Celobus.Sdk;

/// <summary>Sends syscalls to the platform and waits for their results (the session, or a test double).</summary>
internal interface ISyscalls
{
    Task<SyscallResult> Call(Syscall call, CancellationToken ct);

    /// <summary>Sends an <c>Invalidate</c> when the session is up; nothing is awaited.</summary>
    void Invalidate(string topic, string key);

    /// <summary>What reads and writes files' bytes at the signed URLs the files syscalls answer.</summary>
    HttpClient Http => FileTransfer.Client;
}

/// <summary>The context of one request or one job's run, created by the SDK for every request and every attempt.</summary>
public sealed class Ctx
{
    private readonly ISyscalls _syscalls;

    internal Ctx(ISyscalls syscalls, PluginInfo plugin, RequestInfo request, Caller caller, ILogger log,
        CancellationToken cancelled, ulong tx = 0, string system = "", JobInfo? job = null)
    {
        Job = job ?? JobInfo.None;
        _syscalls = syscalls;
        Plugin = plugin;
        Request = request;
        Caller = caller;
        Log = log;
        Cancelled = cancelled;
        Tx = tx;
        System = system;
    }

    /// <summary>
    /// A context without the platform, for unit tests of handlers: the caller is the system (see
    /// <see cref="WithCaller"/>) and every call to the platform answers 503 <c>unavailable</c>, but
    /// <see cref="Files"/>: it works on an in-memory store of this context's own (kept by <see cref="WithCaller"/>,
    /// <see cref="WithRun"/> and <see cref="AsSystem"/>), so a test makes a file with <c>ctx.Files.Create</c> and
    /// hands it to the handler.
    /// </summary>
    public static Ctx Test(string plugin, string version) => new(
        new MemoryFiles(),
        new PluginInfo(plugin, version),
        new RequestInfo(0, "", DateTimeOffset.UtcNow + TimeSpan.FromSeconds(30), null),
        new Caller(plugin, null),
        new JsonLogger("celobus.sdk", [new("plugin", plugin)]),
        CancellationToken.None);

    /// <summary>
    /// The workspace's language as a canonical tag (<c>es</c>, <c>pt-BR</c>): the one its screens speak, sent with every
    /// call the plugin handles (endpoints, job runs, the settings check, agents' calls). <c>en</c> when the workspace
    /// has none.
    /// </summary>
    public string Locale => Request.LocaleTag.Length == 0 ? Locales.DefaultLocale : Request.LocaleTag;

    /// <summary>
    /// A text the plugin's code builds, in the workspace's language (<see cref="Locale"/>), its arguments by name:
    /// <c>ctx.Text(Texts.LeadsCaption, ("n", leads.Count))</c> → "4 leads · oldest first". The template is the one of
    /// the exact tag in the plugin's texts (<c>locales/&lt;tag&gt;.yaml</c>), else of its language, else the English
    /// one; plural forms follow the rules of the language the template is written in, numbers the workspace's format.
    /// A template outside the subset the screens draw falls back to the English one, then to the template as it is:
    /// this never throws.
    /// </summary>
    public string Text(Text text, params (string Name, object? Value)[] args) =>
        Plugin.Texts.Render(Locale, text.Key, text.En, args);

    /// <summary>
    /// A text of the plugin's catalogs by its key (a screen's text, or a declared <see cref="Sdk.Text"/>'s), in the
    /// workspace's language; the key itself when no catalog has it.
    /// </summary>
    public string Text(string key, params (string Name, object? Value)[] args) =>
        Plugin.Texts.Render(Locale, key, null, args);

    /// <summary>
    /// The same context in another workspace language (unit tests of handlers that build texts):
    /// <c>ctx.WithLocale("ru")</c>; <see cref="Locale"/> answers its canonical form (<c>en</c> for one that is not a tag).
    /// </summary>
    public Ctx WithLocale(string locale) =>
        new(_syscalls, Plugin, Request.WithLocaleTag(Locales.CanonicalTag(locale) ?? ""), Caller, Log, Cancelled, Tx, System, Job);

    /// <summary>
    /// The same context with the plugin's texts (unit tests): <see cref="Text(Sdk.Text, ValueTuple{string, object}[])"/>
    /// reads its translations, from the locales it registers: <c>ctx.WithTexts(OrdersPlugin.Define())</c>. Throws
    /// when the plugin has definition errors.
    /// </summary>
    public Ctx WithTexts(Plugin plugin)
    {
        var (json, errors) = Descriptor.Build(plugin.Definition);
        if (errors.Count > 0)
            throw new InvalidOperationException("the plugin has definition errors:\n" + string.Join("\n", errors));
        return new(_syscalls, Plugin with { Texts = TextCatalogs.FromUi(json["ui"]) }, Request, Caller, Log, Cancelled, Tx, System, Job);
    }

    /// <summary>The same context with another caller (unit tests): <c>ctx.WithCaller(Caller.TestUser("u1"))</c>.</summary>
    public Ctx WithCaller(Caller caller) =>
        new(_syscalls, Plugin, Request, caller.For(Plugin.Id), Log, Cancelled, Tx, System, Job);

    /// <summary>
    /// The same context as a job's run (unit tests of job handlers): <c>ctx.Job</c> answers this run id and attempt,
    /// scheduled now.
    /// </summary>
    public Ctx WithRun(string runId, int attempt, int maxAttempts) =>
        new(_syscalls, Plugin, Request, Caller, Log, Cancelled, Tx, System,
            new JobInfo("", runId, attempt, maxAttempts, DateTimeOffset.UtcNow));

    /// <summary>
    /// The same context with these settings (unit tests): <c>ctx.WithSettings(new ChatSettings { Greeting = "Hi" })</c>;
    /// <see cref="Settings{T}"/> reads them, the declared defaults filling what is null.
    /// </summary>
    public Ctx WithSettings<T>(T settings) where T : class =>
        new(_syscalls, Plugin with { SettingsCache = new SettingsCache(null, JsonSerializer.SerializeToNode(settings, CelobusJson.Options) as JsonObject) },
            Request, Caller, Log, Cancelled, Tx, System, Job);

    /// <summary>
    /// The plugin's settings (<c>Plugin.Settings&lt;T&gt;()</c>): what an owner or an admin saved, else the declared
    /// defaults. Read from the process's memory (the platform sends each change), so it is cheap to call in every
    /// handler; the value is shared, do not change it. A required setting no one has set yet is a 409
    /// <c>settings_required</c> naming it (<c>details.fields</c>, <c>details.missing</c>): the plugin needs setup. A type
    /// other than the declared one is a 500.
    /// </summary>
    public T Settings<T>() where T : class =>
        (Plugin.SettingsCache ?? throw new PluginError(500, "internal",
            $"no settings: the plugin declares none (Plugin.Settings<{typeof(T).Name}>()), or a test gave none (ctx.WithSettings(..))"))
        .Get<T>();

    /// <summary>The declared transaction this context's repository calls are part of (0: none).</summary>
    internal ulong Tx { get; }

    /// <summary>The reason of a system context (<see cref="AsSystem"/>); empty for the caller's own.</summary>
    internal string System { get; }

    /// <summary>
    /// The same context with the system's rights on the plugin's own entities: its repository calls (and the
    /// transactions it begins) bypass the access rules within the scope the plugin declares for <c>authz:bypass</c>
    /// (<c>.Bypass&lt;Note&gt;(Perm.Read)</c>; outside it, 403 <c>capability_missing</c>), read masked columns, and are
    /// recorded in the workspace's audit with the caller, the request and <paramref name="reason"/>. Its
    /// <c>Agents.Run</c> and <c>Agents.Send</c> act as the plugin itself, on its own agents
    /// (<see cref="AgentRunOptions.OnBehalfOf"/>).
    /// </summary>
    public Ctx AsSystem(string reason) => new(_syscalls, Plugin, Request, Caller, Log, Cancelled, Tx, reason, Job);

    /// <summary>Who calls (resolved by the platform from the workspace's members, never by the plugin).</summary>
    public Caller Caller { get; }

    /// <summary>The request being served (in a job's run: the run's own request id, under the job's key).</summary>
    public RequestInfo Request { get; }

    /// <summary>
    /// The run a job's handler is in: its job, run id, attempt, the attempts it may take and the time it stands for.
    /// Outside a run (a request): an empty run id and attempt 0.
    /// </summary>
    public JobInfo Job { get; }

    /// <summary>This plugin: its id and version.</summary>
    public PluginInfo Plugin { get; }

    /// <summary>
    /// Fires when the request's deadline passes or the plugin stops; in a job's run, when the run is stopped (its
    /// timeout, a cancel, the plugin stopping, the run taken back): pass it to your own I/O and waits.
    /// </summary>
    public CancellationToken Cancelled { get; }

    /// <summary>
    /// Structured logs (JSON lines on stderr) with the request id, plugin and endpoint; in a job's run also kept with
    /// the run, by attempt (each line cut at 2 KiB; at most 1,000 lines and 1 MiB a second per process).
    /// </summary>
    public ILogger Log { get; }

    /// <summary>The workspace's members.</summary>
    public Members Members => new(this);

    /// <summary>The workspace's groups.</summary>
    public Groups Groups => new(this);

    /// <summary>The runs of this plugin's agents: start one, read it and its events, write to it, stop it.</summary>
    public Agents Agents => new(this);

    /// <summary>
    /// Workspace operations as the caller of the request (Workspace.cs): invite people, change groups, grant roles, or
    /// any operation the plugin declares with <c>Plugin.WorkspaceOperations</c>, with the caller's own workspace
    /// permissions, never the plugin's.
    /// </summary>
    public Workspace Workspace => new(this);

    /// <summary>
    /// The plugin's files (Files.cs): <c>Open(file)</c> reads one as a <see cref="Stream"/>, <c>Create(name, type)</c>
    /// writes a new one, <c>Head(file)</c> tells what is known of it. A plugin reaches only its own files: those it was
    /// given (a request's or a job payload's <c>File</c> fields, a call's answer, a row) and those it made.
    /// </summary>
    public Files Files => new(this);

    /// <summary>
    /// Access introspection of the plugin's own entities (Introspection.cs): <c>Who&lt;T&gt;(id, perm)</c> holds a
    /// permission on a row, and why; <c>Explain&lt;T&gt;(id, perm, user)</c> whether one member does.
    /// </summary>
    public AccessIntrospection Access => new(this);

    /// <summary>
    /// The credentials of an <c>api</c> connection, fresh: <c>&lt;name&gt;</c> of one of the plugin's connections, or
    /// <c>&lt;dependency&gt;.&lt;name&gt;</c> of one it declares with <c>Plugin.UsesConnection</c>. A connection on
    /// OAuth 2.0 is refreshed by the platform; the plugin never sees a refresh token or a client secret. The plugin's
    /// code calls the API itself:
    /// <code>
    /// var gh = await ctx.Connection("github");
    /// using var req = new HttpRequestMessage(HttpMethod.Get, $"{gh.BaseUrl}/user/repos");
    /// foreach (var (name, value) in gh.Headers) req.Headers.TryAddWithoutValidation(name, value);
    /// </code>
    /// The caller of the request or job run must hold one of the connection's roles (a dependency's connection: one of
    /// the roles the dependency lists); code with no caller (a schedule, a job run as the system) always may.
    /// Errors: 404 <c>unknown_connection</c> (not a connection the plugin may read), 403 <c>missing_role</c> (the caller
    /// holds none of the connection's roles, <c>Connection.Roles</c>), 409 <c>not_set_up</c> (an owner or admin has not
    /// filled it in), 409 <c>needs_sign_in</c> (an owner or admin has to sign in to it again: tell the person so), 503
    /// <c>cancelled</c> (the request or run has ended), 503 <c>unavailable</c> (try again in a moment).
    /// </summary>
    public async Task<ConnectionAuth> Connection(string name)
    {
        var r = await RawSyscall(new Syscall { Connection = new ConnectionGet { Name = name, RequestId = Request.Id } });
        if (!string.IsNullOrEmpty(r.Error))
        {
            // an `unavailable` refusal comes as `unavailable: <why>`: keep the why
            const string unavailable = "unavailable: ";
            throw r.Error.StartsWith(unavailable, StringComparison.Ordinal)
                ? PluginError.Unavailable(r.Error[unavailable.Length..]).WithClass(ClassOf(r))
                : Refused(r);
        }
        var c = r.Connection ?? throw new PluginError(500, "internal", "the platform answered connection with something else");
        return new ConnectionAuth(
            c.Name.Length > 0 ? c.Name : name,
            c.BaseUrl,
            new Dictionary<string, string>(c.Headers),
            c.ExpiresAtMs);
    }

    /// <summary>What reads and writes the bytes of files (<see cref="Files"/>).</summary>
    internal HttpClient Http => _syscalls.Http;

    /// <summary>
    /// Calls an endpoint of a dependency (declared with <c>.DependsOn(plugin, endpoint)</c>) as this request's caller:
    /// <c>await ctx.Call&lt;Customer&gt;("customers", "GetCustomer", new { id })</c>. The input is serialized with the
    /// wire's JSON mapping; a dependency's error is rethrown as a <see cref="PluginError"/> with its status and code.
    /// </summary>
    public async Task<TRes> Call<TRes>(string plugin, string endpoint, object input)
    {
        var json = await CallRaw(plugin, endpoint, JsonSerializer.Serialize(input, input.GetType(), CelobusJson.Options));
        return JsonSerializer.Deserialize<TRes>(json, CelobusJson.Options)
               ?? throw PluginError.Unavailable($"{plugin}.{endpoint} answered null");
    }

    /// <summary>Calls an endpoint of a dependency with a JSON body; returns the JSON answer.</summary>
    public async Task<string> CallRaw(string plugin, string endpoint, string json)
    {
        var request = new Request
        {
            Method = "POST",
            Path = Names.Path(plugin, endpoint),
            Body = ByteString.CopyFromUtf8(json),
        };
        request.Headers.Add(new Header { Name = "content-type", Value = "application/json" });
        var r = await Syscall(new Syscall { Invoke = new Invoke { Plugin = plugin, Request = request, RequestId = Request.Id } });
        var response = r.InvokeResponse ?? throw PluginError.Unavailable($"{plugin}.{endpoint}: no answer");
        var body = response.Body.Span;
        if (response.Status is >= 200 and < 300) return Encoding.UTF8.GetString(body);
        throw PluginError.FromBody((int)response.Status, body)
              ?? new PluginError((int)response.Status, response.Status >= 500 ? "unavailable" : "invalid",
                  $"{plugin}.{endpoint} answered {response.Status}");
    }

    /// <summary>The repository of one of the plugin's entities; in a transaction (<c>tx.Db&lt;T&gt;()</c>) its calls are part of it.</summary>
    /// <exception cref="InvalidOperationException"><typeparamref name="T"/> is a dependency's entity or a view (read it with <see cref="Query{T}"/>).</exception>
    public Db<T> Db<T>() where T : class
    {
        if (Schema.IsView(typeof(T)))
            throw new InvalidOperationException(
                $"{typeof(T).Name} is a view: it is read, never written (ctx.Query<{typeof(T).Name}>())");
        if (Schema.IsLakeTable(typeof(T)))
            throw new InvalidOperationException(
                $"{typeof(T).Name} is a lake table: write it with ctx.Lake().Table<{typeof(T).Name}>(), read it with ctx.Lake().Query<{typeof(T).Name}>()");
        if (Schema.ForeignPlugin(typeof(T)) is { } plugin)
            throw new InvalidOperationException(
                $"{typeof(T).Name} is an entity of {plugin}: read it with ctx.Query<{typeof(T).Name}>(), not ctx.Db<{typeof(T).Name}>()");
        if (Schema.IsOlap(typeof(T)))
            throw new InvalidOperationException(
                $"{typeof(T).Name} is stored in OLAP: its load fills it, ctx.Analytics().Query<{typeof(T).Name}>() reads it");
        return new(this);
    }

    /// <summary>
    /// A typed read across entities from the root <typeparamref name="T"/>, an <see cref="IQueryable{T}"/>: the
    /// plugin's own entity, a dependency's exported one (the generated client's <c>[Entity(Plugin = "customers")]</c>,
    /// which keeps the repository's reads: <c>await ctx.Query&lt;Deps.Customers.Customer&gt;().Get(id)</c>), or the
    /// directory's (<c>Platform.User</c>, <c>Platform.Group</c>, <c>Platform.GroupMember</c>,
    /// <c>Platform.RoleAssignment</c>). A LINQ query over it (joins, where, group by, orderby, select, Take) is read
    /// with <c>ToListAsync()</c>, <c>FirstOrDefaultAsync()</c>, <c>CountAsync()</c> or <c>PageAsync(token)</c>; as the
    /// caller, every entity through its own rules; in a transaction its reads are part of it. In a system context the
    /// plugin's own entities within its <c>authz:bypass</c>, the directory as a member reads it, and a dependency's
    /// entity under the provider's rules for the caller (never more than the caller reads without it).
    /// </summary>
    public CelobusQuery<T> Query<T>() where T : class => Schema.IsOlap(typeof(T))
        ? throw new InvalidOperationException(
            $"{typeof(T).Name} is stored in OLAP: read it with ctx.Analytics().Query<{typeof(T).Name}>()")
        : new(this);

    /// <summary>
    /// The analytic copy of the workspace's entities, for reports and figures over many rows:
    /// <c>ctx.Analytics().Query&lt;T&gt;()</c> is <c>ctx.Query&lt;T&gt;()</c> read there, and its answers say when
    /// their data is from (<c>ToListAsOfAsync()</c>, <c>CountAsOfAsync()</c>, <c>QueryPage.AsOf</c>). A screen that must
    /// show what was just saved reads with <c>ctx.Query&lt;T&gt;()</c>. Its limits and refusals: <see cref="Sdk.Analytics"/>.
    /// </summary>
    public Analytics Analytics() => new(this);

    /// <summary>
    /// The workspace's Data Lakehouse (Lake.cs): <c>ctx.Lake().Table&lt;T&gt;()</c> writes one of the plugin's lake tables
    /// (<c>ReplaceAsync(filter, rows)</c>, <c>AppendAsync(rows, key)</c>, <c>MergeAsync(rows)</c>),
    /// <c>ctx.Lake().Query&lt;T&gt;()</c> reads lake tables with LINQ. Outside a job's run an append names its write key;
    /// in a run it has a default.
    /// </summary>
    public Lake Lake() => new(this);

    /// <summary>
    /// SQL that reads (<c>select</c>, <c>with</c>, <c>values</c>), with positional parameters: <c>$1</c> is the first of
    /// <paramref name="args"/> (<c>ctx.Sql("select owner_id, count(*) as notes from hello_note group by 1 having
    /// count(*) &gt;= $1", 2)</c>). It reads every installed plugin's entities
    /// (<c>&lt;plugin&gt;_&lt;entity&gt;</c>: <c>chat_post</c>) and of the directory (<c>platform_user</c>,
    /// <c>platform_group</c>, <c>platform_group_member</c>, <c>platform_role_assignment</c>) as the caller: each entity's
    /// own rules and masks apply; never a catalog (<c>pg_class</c>, <c>information_schema</c>,
    /// <c>pg_stat_activity</c>) or another workspace: a relation other than these, or a function in
    /// <c>from</c> other than a few set-returning built-ins (<c>generate_series</c>, <c>unnest</c>, the JSON element and
    /// record functions, <c>regexp_matches</c>, <c>regexp_split_to_table</c>, <c>string_to_table</c>), is 403
    /// <c>permission_denied</c>. Each row is a JSON object keyed by column name as SQL names them (snake_case; a bigint
    /// is a JSON number). In a transaction (<c>tx.Sql(..)</c>) it is part of it and sees its writes. At most
    /// 1,000 rows (422 <c>query_rows_limit</c> beyond); its other refusals are those of <c>ctx.Db</c>. An encrypted field
    /// reads as its ciphertext: read it with <c>ctx.Db</c>.
    /// </summary>
    /// <param name="query">The SQL text, with <c>$1</c>, <c>$2</c>, … where the values go.</param>
    /// <param name="args">The values of <c>$1</c>, <c>$2</c>, …, as JSON (a <c>long</c> as its text, an <c>Id</c> as its
    /// key, a message as its object); each is a value, never SQL.</param>
    public Task<IReadOnlyList<JsonElement>> Sql(string query, params object?[] args) => RunSql(query, args, false);

    /// <summary>
    /// <see cref="Sql(string, object?[])"/> with each row read as <typeparamref name="T"/> by column name (a
    /// <c>[Message]</c> record: <c>select owner_id, count(*) as notes ..</c> fills <c>OwnerId</c> and <c>Notes</c>).
    /// </summary>
    public async Task<IReadOnlyList<T>> Sql<T>(string query, params object?[] args) =>
        Rows<T>(await RunSql(query, args, false));

    /// <summary>
    /// SQL over the tables of every plugin of the workspace (<c>chat_post</c>, <c>crm_customer</c>) past their access
    /// rules, with the capability <c>sql:unsafe</c>: a read, or with the capability <c>sql:write</c> also an
    /// <c>insert</c>, <c>update</c> or <c>delete</c> (its <c>returning</c> rows come back; none without). Never the
    /// platform's tables, the directory's (read it with <see cref="Sql(string, object?[])"/>) or a catalog (403). It
    /// runs in a system context of its own, never in a declared transaction, and each run is recorded in the
    /// workspace's audit; the tables keep their soft-deleted rows, and an encrypted field is its ciphertext.
    /// Parameters and rows as <see cref="Sql(string, object?[])"/>.
    /// </summary>
    public Task<IReadOnlyList<JsonElement>> UnsafeSql(string query, params object?[] args) => RunSql(query, args, true);

    /// <summary><see cref="UnsafeSql(string, object?[])"/> with each row read as <typeparamref name="T"/>.</summary>
    public async Task<IReadOnlyList<T>> UnsafeSql<T>(string query, params object?[] args) =>
        Rows<T>(await RunSql(query, args, true));

    private async Task<IReadOnlyList<JsonElement>> RunSql(string query, object?[]? args, bool @unsafe)
    {
        if (string.IsNullOrWhiteSpace(query)) throw PluginError.Internal();
        var r = await Syscall(new Syscall
        {
            Sql = new SqlRun
            {
                RequestId = Request.Id, Tx = Tx, Query = query, Unsafe = @unsafe,
                Params = ByteString.CopyFromUtf8(JsonSerializer.Serialize(args ?? [null], CelobusJson.Options)),
            },
        });
        var rows = (r.DbRows ?? throw PluginError.Unavailable("platform: unexpected syscall result")).Rows;
        return [.. rows.Select(row => JsonSerializer.Deserialize<JsonElement>(row.Span))];
    }

    private static IReadOnlyList<T> Rows<T>(IReadOnlyList<JsonElement> rows) =>
        [.. rows.Select(row => row.Deserialize<T>(CelobusJson.Options) ?? throw PluginError.Unavailable("platform: an empty row"))];

    /// <summary>
    /// A declared transaction: <paramref name="block"/> gets <c>tx</c>, a context whose repository calls are part of it;
    /// it commits when the block returns and rolls back when it throws. Inside a transaction it is nested and rolls back
    /// alone. The platform rolls back a transaction still open when the request ends or 5 s pass (504
    /// <c>transaction_timeout</c>).
    /// </summary>
    public async Task<TRes> Transaction<TRes>(Func<Ctx, Task<TRes>> block, TxOptions? options = null)
    {
        options ??= new TxOptions();
        var begun = await Syscall(new Syscall
        {
            TxBegin = new TxBegin
            {
                RequestId = Request.Id, Tx = Tx, ReadOnly = options.ReadOnly, AsSystem = System,
                Isolation = options.Isolation switch
                {
                    TxIsolation.RepeatableRead => V1.TxBegin.Types.Isolation.RepeatableRead,
                    TxIsolation.Serializable => V1.TxBegin.Types.Isolation.Serializable,
                    _ => V1.TxBegin.Types.Isolation.ReadCommitted,
                },
            },
        });
        var id = (begun.TxBegun ?? throw PluginError.Unavailable("platform: unexpected syscall result")).Tx;
        var tx = new Ctx(_syscalls, Plugin, Request, Caller, Log, Cancelled, id, System, Job);
        TRes value;
        try
        {
            value = await block(tx);
        }
        catch
        {
            try
            {
                await Syscall(new Syscall { TxRollback = new TxRollback { RequestId = Request.Id, Tx = id } });
            }
            catch (PluginError)
            {
                // the platform rolls it back anyway when the request ends
            }
            throw;
        }
        await Syscall(new Syscall { TxCommit = new TxCommit { RequestId = Request.Id, Tx = id } });
        return value;
    }

    /// <summary>A declared transaction whose block answers nothing.</summary>
    public Task Transaction(Func<Ctx, Task> block, TxOptions? options = null) =>
        Transaction(async tx =>
        {
            await block(tx);
            return true;
        }, options);

    /// <summary>Events: not available, <c>Emit</c> answers <c>unavailable</c>.</summary>
    public Events Events => new();

    /// <summary>
    /// The plugin's background jobs: <c>Enqueue</c> a run, <c>Cancel</c> one. In a declared transaction
    /// (<c>tx.Jobs</c>) an enqueued run exists only if the transaction commits.
    /// </summary>
    public Jobs Jobs => new(this);

    /// <summary>
    /// The plugin's notifications: <c>Send</c> a notice of a declared kind, <c>Ask</c> an
    /// approval or a decision and <c>Resolve</c> it, <c>Follow</c> / <c>Unfollow</c> a key, <c>Following(key)</c>. In a
    /// transaction (<c>tx.Notifications</c>) the writes are part of it and its members hear of them when it commits:
    /// send last in it.
    /// </summary>
    public Notifications Notifications => new(this);

    /// <summary>
    /// Tells the screens following <paramref name="topic"/> for <paramref name="key"/> to re-read (plugin UI). An
    /// endpoint that declares <c>e.Invalidates(..)</c> needs no call: the platform emits those after its 2xx answer. This
    /// is for the rest: a change made outside a declared endpoint, or a key the endpoint's response does not carry.
    /// Nothing is awaited, and a screen that misses it re-reads within its maximum data age.
    /// </summary>
    public void Invalidate<TKey>(Topic<TKey> topic, TKey key) where TKey : class =>
        _syscalls.Invalidate(topic.Name, CanonicalKey(JsonSerializer.SerializeToNode(key, CelobusJson.Options)));

    /// <summary>Every key of <paramref name="topic"/> re-reads.</summary>
    public void InvalidateAll<TKey>(Topic<TKey> topic) where TKey : class => _syscalls.Invalidate(topic.Name, "");

    private static readonly JsonSerializerOptions KeyJson = new() { Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping };

    /// <summary>
    /// A topic key as the platform and the clients match it: the key message's fields by their snake_case names, sorted,
    /// values as strings (<c>{"id":"1048"}</c>); a key with no scalar fields is "" (every key). Takes the key in the
    /// wire's JSON mapping (camelCase); nested, array and null values are left out.
    /// </summary>
    internal static string CanonicalKey(JsonNode? json)
    {
        if (json is not JsonObject o) return "";
        var fields = new List<(string Name, string Value)>();
        foreach (var (k, v) in o)
        {
            if (v is not JsonValue value) continue;
            string? s = value.GetValueKind() switch
            {
                JsonValueKind.String => value.GetValue<string>(),
                JsonValueKind.Number => value.ToJsonString(),
                JsonValueKind.True => "true",
                JsonValueKind.False => "false",
                _ => null,
            };
            if (s is not null) fields.Add((Names.Snake(k), s));
        }
        if (fields.Count == 0) return "";
        fields.Sort((a, b) => string.CompareOrdinal(a.Name, b.Name));
        var m = new JsonObject();
        foreach (var (name, value) in fields) m[name] = value;
        return m.ToJsonString(KeyJson);
    }

    /// <summary>
    /// A syscall; an admission refusal (<c>call_undeclared: …</c>, <c>missing_role: …</c>, <c>missing_scope: …</c>) becomes 403 with its code,
    /// a refusal of an agent or a notification call (<c>unknown_agent: …</c>, <c>follow_limit: …</c>) its own status and code, any other
    /// error result <see cref="PluginError.Unavailable(string)"/>; each with the class the platform gave it
    /// (<see cref="PluginError.ErrorClass"/>).
    /// </summary>
    internal async Task<SyscallResult> Syscall(Syscall call)
    {
        var r = await RawSyscall(call);
        if (!string.IsNullOrEmpty(r.Error)) throw Refused(r);
        return r;
    }

    private static readonly HashSet<string> Denials = ["call_undeclared", "missing_role", "missing_scope", "reach", "not_a_member"];

    /// <summary>
    /// What the platform refuses an <c>agent_*</c> syscall with, and the status each code answers: an agent or a run the
    /// plugin does not have is 404, a run that ended the platform's <c>run_ended</c> conflict; of a start in a group,
    /// a group the plugin did not found is 404, an agent that is in the group already and a full group are conflicts; of
    /// delegated mode, a mode the agent does not declare (<c>mode_not_declared</c>) and a start or message with no person
    /// to act for (<c>speaker_required</c>) are 400, a person who may not drive the agent (<c>speaker_not_allowed</c>)
    /// or who left the workspace (<c>speaker_left</c>) 403, a call of a turn that has ended (<c>turn_ended</c>), a start
    /// across modes (<c>mode_not_supported</c>) and a message between runs that serve different people
    /// (<c>mode_mismatch</c>) conflicts, a run with 50 waiting inputs (<c>run_busy</c>) 429. A workspace call's
    /// <c>forbidden</c> is 403 too. A start of, or a message to, another plugin's agent the plugin does not declare
    /// (<c>agents:call</c>) is 403 <c>capability_missing</c>, among the db codes.
    /// </summary>
    private static readonly Dictionary<string, int> AgentRefusals = new()
    {
        ["unknown_agent"] = 404, ["not_found"] = 404, ["run_ended"] = 409, ["bad_request"] = 400, ["forbidden"] = 403,
        ["unknown_group"] = 404, ["agent_in_group"] = 409, ["group_full"] = 409,
        // delegated mode
        ["mode_not_declared"] = 400, ["speaker_required"] = 400, ["speaker_not_allowed"] = 403, ["speaker_left"] = 403,
        ["turn_ended"] = 409, ["mode_not_supported"] = 409, ["mode_mismatch"] = 409, ["run_busy"] = 429,
    };

    /// <summary>What the platform refuses a <c>notify_*</c> syscall with besides the db codes (<c>invalid</c>, <c>capability_missing</c>).</summary>
    private static readonly Dictionary<string, int> NotifyRefusals = new() { ["follow_limit"] = 409, ["rate_limited"] = 429 };

    /// <summary>
    /// What the platform refuses a job call with besides the db codes (<c>invalid</c>, <c>not_found</c>): a full queue,
    /// a payload over 64 KiB, and any call of a request or run that has ended or was stopped (<c>cancelled</c>).
    /// </summary>
    private static readonly Dictionary<string, int> JobRefusals = new() { ["queue_full"] = 429, ["payload_too_large"] = 413, ["cancelled"] = 503 };

    /// <summary>
    /// What the platform refuses a <c>files_*</c> syscall with: a file the plugin does not have (404), one collected
    /// (410), too large (413), the workspace's storage full (507), a size other than declared or nothing written
    /// (409), a file made in a read-only endpoint (409), a file of another plugin in a value the plugin sends (409).
    /// </summary>
    private static readonly Dictionary<string, int> FileRefusals = new()
    {
        ["file_gone"] = 410, ["file_too_large"] = 413, ["quota_exceeded"] = 507, ["file_size_mismatch"] = 409,
        ["file_not_uploaded"] = 409, ["read_only"] = 409, ["file_unknown"] = 409, ["too_much_unattached"] = 507,
        ["too_many_unattached"] = 429,
    };

    /// <summary>What the platform refuses <c>ctx.Connection(name)</c> with besides <c>unavailable</c>.</summary>
    private static readonly Dictionary<string, int> ConnectionRefusals = new()
    {
        ["unknown_connection"] = 404, ["not_set_up"] = 409, ["needs_sign_in"] = 409,
    };

    /// <summary>
    /// What the platform refuses a <c>Db*</c>, <c>Tx*</c> or lake syscall with, and the status each code answers;
    /// <c>version_conflict</c> carries <c>details.current</c>, <c>unique_conflict</c> <c>details.column</c>,
    /// <c>lake_duplicate_key</c> and <c>lake_model_duplicate</c> <c>details.keys</c> (the first taken keys) and
    /// <c>details.duplicates</c> (how many); <c>conflict</c> (a deletion for good that refs to the row hold up, their
    /// <c>OnDelete</c> <c>Restrict</c> or <c>NoAction</c>) <c>details.held_by</c>, the referring entity, and
    /// <c>details.count</c> (<c>{ live, deleted }</c>) when the caller may read that entity.
    /// </summary>
    private static readonly Dictionary<string, int> DbRefusals = new()
    {
        ["not_found"] = 404, ["version_conflict"] = 409, ["unique_conflict"] = 409, ["transaction_conflict"] = 409,
        ["conflict"] = 409,
        ["append_only"] = 400, ["invalid"] = 400, ["spatial_engine"] = 400, ["query_rows_limit"] = 422, ["bulk_limit"] = 422,
        ["transaction_timeout"] = 504, ["permission_denied"] = 403, ["guard_denied"] = 403,
        ["capability_missing"] = 403, ["row_locked"] = 409, ["query_invalid"] = 500, ["query_size_limit"] = 422,
        ["query_join_limit"] = 422, ["query_response_limit"] = 422, ["analytic_time_limit"] = 422,
        ["analytic_memory_limit"] = 422, ["analytic_busy"] = 503, ["lake_rows_limit"] = 422,
        ["lake_time_limit"] = 422, ["lake_memory_limit"] = 422, ["lake_busy"] = 503,
        ["lake_model_rows_limit"] = 422, ["lake_partitions_limit"] = 422, ["lake_model_parse"] = 422, ["lake_model_changed"] = 409,
        ["lake_duplicate_key"] = 422, ["lake_model_duplicate"] = 422,
        ["not_loaded"] = 409, ["analytic_load_limit"] = 429, ["analytic_load_busy"] = 503, ["analytic_load_pending"] = 503,
    };

    /// <summary>
    /// The error of a refused syscall (<see cref="SyscallFailed"/>), whatever its code maps to (an unknown code's
    /// <c>unavailable</c> too) with the class the platform gave it.
    /// </summary>
    internal static PluginError Refused(SyscallResult r) => SyscallFailed(r.Error, r.ErrorDetails).WithClass(ClassOf(r));

    /// <summary>The class the platform gave a refusal (an unknown value: <see cref="ErrorClass.Unspecified"/>).</summary>
    internal static ErrorClass ClassOf(SyscallResult r) => r.ErrorClass switch
    {
        V1.ErrorClass.Transient => ErrorClass.Transient,
        V1.ErrorClass.Permanent => ErrorClass.Permanent,
        V1.ErrorClass.Throttled => ErrorClass.Throttled,
        _ => ErrorClass.Unspecified,
    };

    internal static PluginError SyscallFailed(string error, DbErrorDetails? details = null)
    {
        var i = error.IndexOf(": ", StringComparison.Ordinal);
        if (i > 0 && Denials.Contains(error[..i])) return PluginError.Domain(error[..i], 403, error[(i + 2)..]);
        if (i > 0 && (AgentRefusals.TryGetValue(error[..i], out var status) || NotifyRefusals.TryGetValue(error[..i], out status)
                      || JobRefusals.TryGetValue(error[..i], out status) || FileRefusals.TryGetValue(error[..i], out status)
                      || ConnectionRefusals.TryGetValue(error[..i], out status)))
            return new PluginError(status, error[..i], error[(i + 2)..]);
        if (i > 0 && DbRefusals.TryGetValue(error[..i], out var db))
        {
            var code = error[..i];
            JsonObject? d = (code, details) switch
            {
                ("version_conflict", not null) => new JsonObject { ["current"] = details.CurrentVersion },
                ("unique_conflict", not null) => new JsonObject { ["column"] = details.Column },
                // an invalid value of a write (a geometry): its row (from 1) and column
                ("invalid", { Column.Length: > 0 }) => details.Row > 0
                    ? new JsonObject { ["column"] = details.Column, ["row"] = details.Row }
                    : new JsonObject { ["column"] = details.Column },
                // a lake write's taken keys: the first ones, and how many
                ("lake_duplicate_key" or "lake_model_duplicate", not null) => new JsonObject
                {
                    ["keys"] = new JsonArray([.. details.Keys.Select(k => (JsonNode)new JsonArray([.. k.Parts.Select(p => (JsonNode?)p)]))]),
                    ["duplicates"] = (long)details.Duplicates,
                },
                // a deletion referring rows hold up: their entity, and how many when the caller may read it
                ("conflict", { HeldBy.Length: > 0 }) => details.Count is { } c
                    ? new JsonObject
                    {
                        ["held_by"] = details.HeldBy,
                        ["count"] = new JsonObject { ["live"] = (long)c.Live, ["deleted"] = (long)c.Deleted },
                    }
                    : new JsonObject { ["held_by"] = details.HeldBy },
                _ => null,
            };
            return new PluginError(db, code, error[(i + 2)..], d);
        }
        // a workspace that is not paid for: the code starts the message, as in the other SDKs
        if (error.StartsWith("workspace_read_only:", StringComparison.Ordinal) || error.StartsWith("workspace_closed:", StringComparison.Ordinal))
            return PluginError.Unavailable(error);
        return PluginError.Unavailable($"platform: {error}");
    }

    internal Task<SyscallResult> RawSyscall(Syscall call) => _syscalls.Call(call, Cancelled);
}

internal static class EventsUnavailable
{
    public static PluginError Error() => PluginError.Unavailable("events are not available");
}

/// <summary>This plugin's id and version.</summary>
public sealed record PluginInfo(string Id, string Version)
{
    /// <summary>The jobs' keys by payload type (null: every payload's job is its name in snake_case).</summary>
    internal IReadOnlyDictionary<Type, string>? JobKeys { get; init; }

    /// <summary>The plugin's settings as the platform sent them (or a test gave); null: none.</summary>
    internal SettingsCache? SettingsCache { get; init; }

    /// <summary>The plugin's text catalogs (its descriptor's <c>ui.texts</c>), for <c>ctx.Text</c>.</summary>
    internal TextCatalogs Texts { get; init; } = TextCatalogs.Empty;

    /// <summary>The key of the job that takes <paramref name="payload"/>; 400 <c>invalid</c> when none does.</summary>
    internal string JobFor(Type payload)
    {
        if (JobKeys is null) return Jobs.Key(payload.Name);
        return JobKeys.TryGetValue(payload, out var key)
            ? key
            : throw PluginError.Invalid($"no job of the plugin takes {payload.Name}: declare one with Plugin.Job<..>()");
    }
}

/// <summary>The request being served.</summary>
public sealed class RequestInfo
{
    internal RequestInfo(ulong id, string endpoint, DateTimeOffset deadline, string? idempotencyKey,
        string clientAddress = "", string url = "", BodyFormat bodyFormat = BodyFormat.Unspecified)
    {
        Id = id;
        Endpoint = endpoint;
        Deadline = deadline;
        IdempotencyKey = idempotencyKey;
        ClientAddress = clientAddress;
        Url = url;
        BodyFormat = bodyFormat;
    }

    /// <summary>The platform's id of the request (dependency calls carry it).</summary>
    public ulong Id { get; }

    /// <summary>The workspace's language the platform sent, canonical; empty: English.</summary>
    internal string LocaleTag { get; init; } = "";

    /// <summary>The same request in another language.</summary>
    internal RequestInfo WithLocaleTag(string tag) =>
        new(Id, Endpoint, Deadline, IdempotencyKey, ClientAddress, Url, BodyFormat) { LocaleTag = tag };

    /// <summary>The endpoint's name.</summary>
    public string Endpoint { get; }

    /// <summary>When the endpoint's timeout passes.</summary>
    public DateTimeOffset Deadline { get; }

    /// <summary>The <c>Idempotency-Key</c> header, when given.</summary>
    public string? IdempotencyKey { get; }

    /// <summary>
    /// The client's address as the platform saw it (behind its own proxies); empty for a call from another plugin, a
    /// job's run or a system call. The only client address to trust: forwarding headers never reach the plugin.
    /// </summary>
    public string ClientAddress { get; }

    /// <summary>
    /// The public URL the request was made to (scheme, host, path, query); empty for a call from another plugin, a
    /// job's run or a system call.
    /// </summary>
    public string Url { get; }

    /// <summary>
    /// What the caller sent: JSON, or a form the platform turned into the request message (an endpoint takes both);
    /// <see cref="Sdk.BodyFormat.Unspecified"/> for a raw endpoint, a job's run or a system call.
    /// </summary>
    public BodyFormat BodyFormat { get; }
}

/// <summary>What the caller of an endpoint sent (<see cref="RequestInfo.BodyFormat"/>).</summary>
public enum BodyFormat
{
    /// <summary>Not told: a raw endpoint (it reads the body itself), a job's run, a system call.</summary>
    Unspecified,

    /// <summary>A JSON body.</summary>
    Json,

    /// <summary>An <c>application/x-www-form-urlencoded</c> form, mapped by name onto the request message.</summary>
    FormUrlencoded,

    /// <summary>A <c>multipart/form-data</c> form, its plain fields mapped by name onto the request message.</summary>
    FormMultipart,
}

/// <summary>What calls a request.</summary>
public enum CallerKind
{
    /// <summary>No caller (a system call).</summary>
    None,
    Person,
    Service,

    /// <summary>
    /// A person, through an agent's run in delegated mode (<see cref="Caller.Actors"/> names the agents the call came
    /// through): never taken for <see cref="Person"/>. <see cref="Caller.UserId"/> is the person the call acts for (the
    /// speaker: who wrote the turn the run serves), <see cref="Caller.Roles"/> and <see cref="Caller.Groups"/> all of
    /// theirs, <see cref="Caller.Scopes"/> only those the run holds.
    /// </summary>
    Delegated,

    /// <summary>
    /// The caller of a public endpoint who sent no token: no user, roles, groups or scopes. Never the system: the
    /// plugin's writes are refused (403 <c>forbidden</c>) unless the handler switches to <c>ctx.AsSystem(reason)</c>,
    /// and reads see only what is granted to anyone.
    /// </summary>
    Anonymous,
}

/// <summary>An agent a call came through (<see cref="Caller.Actors"/>).</summary>
/// <param name="UserId">The agent's account.</param>
/// <param name="DisplayName">The agent's title.</param>
/// <param name="Agent">The agent, <c>&lt;plugin&gt;.&lt;name&gt;</c>.</param>
public sealed record CallerActor(Id<Platform.User> UserId, string DisplayName, string Agent);

/// <summary>Who calls a request, resolved by the platform from the workspace's members.</summary>
public sealed class Caller
{
    private readonly string _plugin;

    private Caller(string plugin, Id<Platform.User>? userId, CallerKind kind, string displayName,
        IReadOnlyList<string> roles, IReadOnlyList<Id<Platform.Group>> groups, IReadOnlyList<string> scopes)
    {
        _plugin = plugin;
        UserId = userId;
        Kind = kind;
        DisplayName = displayName;
        Roles = roles;
        Groups = groups;
        Scopes = scopes;
    }

    /// <summary>A caller for unit tests of handlers: a person with this id and no roles.</summary>
    public static Caller TestUser(string userId) =>
        new("", new Id<Platform.User>(userId), CallerKind.Person, "Test User", [], [], []);

    /// <summary>The caller of a public endpoint without a token (<see cref="CallerKind.Anonymous"/>), for unit tests of handlers.</summary>
    public static Caller TestAnonymous() => new("", null, CallerKind.Anonymous, "", [], [], []);

    /// <summary>The same caller with these full role names added (<c>workspace.admin</c>, <c>&lt;plugin&gt;.&lt;role&gt;</c>); for tests.</summary>
    public Caller WithRoles(params string[] roles) =>
        new(_plugin, UserId, Kind, DisplayName, [.. Roles, .. roles], Groups, Scopes) { AgentRun = AgentRun, Actors = Actors };

    /// <summary>The same caller with these full scope names added (<c>&lt;plugin&gt;:&lt;scope&gt;</c>); for tests.</summary>
    public Caller WithScopes(params string[] scopes) =>
        new(_plugin, UserId, Kind, DisplayName, Roles, Groups, [.. Scopes, .. scopes]) { AgentRun = AgentRun, Actors = Actors };

    /// <summary>The same caller as an agent working on this run; for tests.</summary>
    public Caller WithAgentRun(string run) =>
        new(_plugin, UserId, Kind, DisplayName, Roles, Groups, Scopes) { AgentRun = run, Actors = Actors };

    /// <summary>
    /// The same person calling through agents' runs in delegated mode (tests): <see cref="Kind"/> becomes
    /// <see cref="CallerKind.Delegated"/> and <see cref="Actors"/> these agents, in delegation order (the first the
    /// agent the person started, the last the one making the call). The roles stay the person's; give the run's
    /// scopes with <see cref="WithScopes"/>:
    /// <c>Caller.TestUser("u1").WithRoles("crm.broker").ViaAgents(new(new("sa-1"), "Assistant", "crm.assistant"))
    /// .WithScopes("crm:read").WithAgentRun("run-1")</c>.
    /// </summary>
    public Caller ViaAgents(params CallerActor[] agents) =>
        new(_plugin, UserId, CallerKind.Delegated, DisplayName, Roles, Groups, Scopes) { AgentRun = AgentRun, Actors = [.. agents] };

    /// <summary>The same caller of this plugin (its roles and scopes read against it).</summary>
    internal Caller For(string plugin) =>
        new(plugin, UserId, Kind, DisplayName, Roles, Groups, Scopes) { AgentRun = AgentRun, Actors = Actors };

    internal Caller(string plugin, Principal? p)
    {
        _plugin = plugin;
        if (p is null) return;
        UserId = string.IsNullOrEmpty(p.UserId) ? null : new Id<Platform.User>(p.UserId);
        Kind = p.Kind switch
        {
            Principal.Types.Kind.Person => CallerKind.Person,
            Principal.Types.Kind.Service => CallerKind.Service,
            Principal.Types.Kind.Delegated => CallerKind.Delegated,
            Principal.Types.Kind.Anonymous => CallerKind.Anonymous,
            _ => CallerKind.None,
        };
        DisplayName = p.DisplayName;
        Roles = [.. p.Roles];
        Groups = [.. p.Groups.Select(g => new Id<Platform.Group>(g))];
        Scopes = [.. p.Scopes];
        AgentRun = string.IsNullOrEmpty(p.AgentRun) ? null : p.AgentRun;
        Actors = [.. p.Actors.Select(a => new CallerActor(new Id<Platform.User>(a.UserId), a.DisplayName, a.Agent))];
    }

    /// <summary>The user, or null without one.</summary>
    public Id<Platform.User>? UserId { get; }

    public CallerKind Kind { get; } = CallerKind.None;

    public string DisplayName { get; } = "";

    /// <summary>
    /// Effective roles: <c>workspace.*</c> and plugin roles <c>&lt;plugin&gt;.&lt;role&gt;</c>. Through an agent's
    /// delegated run, all the roles of the person the call acts for.
    /// </summary>
    public IReadOnlyList<string> Roles { get; } = [];

    public IReadOnlyList<Id<Platform.Group>> Groups { get; } = [];

    /// <summary>
    /// The caller's scopes for this plugin, <c>&lt;plugin&gt;:&lt;scope&gt;</c>. A person holds every scope; a call from
    /// an agent's run (either mode) only those both the agent and whoever wrote into the turn being served hold.
    /// </summary>
    public IReadOnlyList<string> Scopes { get; } = [];

    /// <summary>When the caller is an agent working on a run: that run's id (null otherwise). An agent calls the
    /// endpoints of the plugin whose code started its run only from that run, so a handler may tie what the agent
    /// does to the record the run was started for.</summary>
    public string? AgentRun { get; private init; }

    /// <summary>
    /// The agents the call came through, in delegation order: the first is the agent the person (or the plugin)
    /// started first, the last the agent making this call. Empty for a call that does not come from an agent's run.
    /// For a <see cref="CallerKind.Delegated"/> call <see cref="UserId"/> and <see cref="DisplayName"/> are the person
    /// the call acts for (the speaker: who wrote the turn the run serves); for a call of a run in service mode the last
    /// actor is the agent itself, whose account is also <see cref="UserId"/>.
    /// </summary>
    public IReadOnlyList<CallerActor> Actors { get; private init; } = [];

    /// <summary>
    /// A person calling themselves (<see cref="CallerKind.Person"/>); false for a person through an agent
    /// (<see cref="CallerKind.Delegated"/>), a service account and no caller.
    /// </summary>
    public bool IsPerson => Kind == CallerKind.Person;

    /// <summary>The caller of a public endpoint who sent no token (<see cref="CallerKind.Anonymous"/>); never the system.</summary>
    public bool IsAnonymous => Kind == CallerKind.Anonymous;

    /// <summary>The user; 401 <c>unauthenticated</c> without one.</summary>
    public Id<Platform.User> User() => UserId ?? throw PluginError.Unauthenticated();

    /// <summary>Holds the role (a plugin role of this plugin, or a <c>workspace.*</c> role), as <see cref="Roles"/> lists it.</summary>
    public bool Has(Role role) => Roles.Contains(FullName(role));

    private string FullName(Role role) => role.IsPlatform || role.Name.Contains('.') ? role.Name : $"{_plugin}.{role.Name}";

    /// <summary>The caller carries this plugin's scope (<see cref="Scopes"/>).</summary>
    public bool HasScope(Scope scope) => Scopes.Contains(scope.Name.Contains(':') ? scope.Name : $"{_plugin}:{scope.Name}");

    public override string ToString() => UserId is not { } u ? (IsAnonymous ? "(anonymous)" : "(nobody)")
        : Kind == CallerKind.Delegated && Actors.Count > 0 ? $"{u} via {Actors[^1].Agent}"
        : $"{Kind.ToString().ToLowerInvariant()}:{u}";
}

/// <summary>A workspace member from the directory.</summary>
public sealed record Member
{
    public required Id<Platform.User> UserId { get; init; }
    public required CallerKind Kind { get; init; }
    public string DisplayName { get; init; } = "";
    public IReadOnlyList<string> Roles { get; init; } = [];
    public IReadOnlyList<Id<Platform.Group>> Groups { get; init; } = [];

    /// <summary>Empty unless the plugin declares the permission <c>members.email</c>.</summary>
    public string Email { get; init; } = "";

    public string AvatarUrl { get; init; } = "";

    /// <summary>Unix seconds, hour resolution.</summary>
    public long LastActive { get; init; }

    public string Locale { get; init; } = "";

    internal static Member From(V1.Member m) => new()
    {
        UserId = new Id<Platform.User>(m.UserId),
        Kind = m.Kind == Principal.Types.Kind.Service ? CallerKind.Service : CallerKind.Person,
        DisplayName = m.DisplayName,
        Roles = [.. m.Roles],
        Groups = [.. m.Groups.Select(g => new Id<Platform.Group>(g))],
        Email = m.Email,
        AvatarUrl = m.AvatarUrl,
        LastActive = m.LastActive,
        Locale = m.Locale,
    };
}

/// <summary>A group of the workspace.</summary>
public sealed record GroupInfo
{
    public required Id<Platform.Group> Id { get; init; }
    public string Name { get; init; } = "";
    public IReadOnlyList<Id<Platform.User>> Members { get; init; } = [];
}

/// <summary>The workspace's members (<c>ctx.Members</c>).</summary>
public readonly struct Members
{
    private const uint PageSize = 500;
    private readonly Ctx _ctx;

    internal Members(Ctx ctx) { _ctx = ctx; }

    /// <summary>All members (pages through the directory).</summary>
    public async Task<IReadOnlyList<Member>> List()
    {
        var all = new List<Member>();
        var token = "";
        while (true)
        {
            var r = await _ctx.Syscall(new Syscall { MembersList = new MembersList { PageToken = token, Limit = PageSize } });
            var page = r.MembersPage ?? throw PluginError.Unavailable("platform: unexpected syscall result");
            all.AddRange(page.Members.Select(Member.From));
            if (string.IsNullOrEmpty(page.NextPageToken)) return all;
            token = page.NextPageToken;
        }
    }

    /// <summary>The member, or null when the user is not a member of the workspace.</summary>
    public async Task<Member?> Get(Id<Platform.User> userId)
    {
        var r = await _ctx.RawSyscall(new Syscall { MemberGet = new MemberGet { UserId = userId.Value } });
        if (r.Error == "not found") return null;
        if (!string.IsNullOrEmpty(r.Error)) throw Ctx.Refused(r);
        return Member.From(r.Member ?? throw PluginError.Unavailable("platform: unexpected syscall result"));
    }
}

/// <summary>The workspace's groups (<c>ctx.Groups</c>).</summary>
public readonly struct Groups
{
    private const uint PageSize = 500;
    private readonly Ctx _ctx;

    internal Groups(Ctx ctx) { _ctx = ctx; }

    /// <summary>All groups.</summary>
    public async Task<IReadOnlyList<GroupInfo>> List()
    {
        var all = new List<GroupInfo>();
        var token = "";
        while (true)
        {
            var r = await _ctx.Syscall(new Syscall { GroupsList = new GroupsList { PageToken = token, Limit = PageSize } });
            var page = r.GroupsPage ?? throw PluginError.Unavailable("platform: unexpected syscall result");
            all.AddRange(page.Groups.Select(g => new GroupInfo
            {
                Id = new Id<Platform.Group>(g.Id),
                Name = g.Name,
                Members = [.. g.Members.Select(m => new Id<Platform.User>(m))],
            }));
            if (string.IsNullOrEmpty(page.NextPageToken)) return all;
            token = page.NextPageToken;
        }
    }
}

/// <summary>Events: not available, <c>Emit</c> answers <c>unavailable</c>.</summary>
public sealed class Events
{
    internal Events() { }

    public Task Emit(object message) => Task.FromException(EventsUnavailable.Error());
}


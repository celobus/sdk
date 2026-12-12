// The runs of the plugin's own agents, from its code: an endpoint
// starts a run of an agent the plugin declares and answers its id; the screen reads the run through another endpoint
// of the plugin and re-reads when the agent's topic is invalidated (AgentOptions.Topic). The plugin also starts the
// agents of the workspace's other plugins its caller reaches, by <plugin>.<name> (Agents.Available lists them), and
// follows those runs on a topic of its own (AgentRunOptions.Topic).
using System.Text.Json;
using System.Text.Json.Nodes;
using Celobus.V1;

namespace Celobus.Sdk;

/// <summary>
/// Where a run is: <c>Starting</c> (the run is being prepared) → <c>Running</c> ⇄ <c>Idle</c> (a session between turns) →
/// one of the four ends.
/// </summary>
public enum AgentRunStatus
{
    /// <summary>A status this SDK does not know (a newer platform).</summary>
    Unknown,
    Starting,
    Running,
    Idle,
    Succeeded,
    Failed,
    Cancelled,
    TimedOut,
}

/// <summary>
/// A change of a run the plugin sees, as the run-change hook tells it (<see cref="Plugin.OnRunChange"/>): a run its code
/// started, any run of a group its code founded, or a run of one of its agents in service mode. It names the run, where
/// it stands and where it belongs (<see cref="Group"/>, <see cref="Parent"/>, <see cref="Chain"/>: a run an agent of the
/// group started is attached by them); the handler reads the rest with <c>ctx.Agents</c>. Delivered at least once and coalesced (the latest state of a burst): handle it idempotently,
/// and read the run rather than trust the order of deliveries.
/// </summary>
public sealed record RunChange
{
    public required string RunId { get; init; }

    /// <summary>The agent's name in its plugin.</summary>
    public string Agent { get; init; } = "";

    /// <summary>The agent's plugin.</summary>
    public string Plugin { get; init; } = "";

    public AgentRunStatus Status { get; init; }

    public int Turn { get; init; }

    /// <summary>The sequence number of the run's last event.</summary>
    public long LastSeq { get; init; }

    /// <summary>
    /// The topic the start named (<c>AgentRunOptions.Topic</c>; empty: none): only for a run this plugin's code started.
    /// </summary>
    public string Topic { get; init; } = "";

    /// <summary>The topic's canonical key (empty: every key).</summary>
    public string TopicKey { get; init; } = "";

    /// <summary>The run is over: nothing more is written to it.</summary>
    public bool Ended { get; init; }

    /// <summary>
    /// How the run acts; a delegated run whose speaker changed is told here too (read the run for its
    /// <see cref="AgentRun.Speaker"/>).
    /// </summary>
    public AgentMode Mode { get; init; }

    /// <summary>The group the run belongs to, as <see cref="AgentRun.Group"/>.</summary>
    public string Group { get; init; } = "";

    /// <summary>The agent run that started this one, as <see cref="AgentRun.Parent"/>; null: a person or a plugin's code did.</summary>
    public string? Parent { get; init; }

    /// <summary>The agents of the chain of hand-offs that started the run, as <see cref="AgentRun.Chain"/>: its own agent last.</summary>
    public IReadOnlyList<string> Chain { get; init; } = [];

    /// <summary>
    /// Reads the hook's body (<c>{run_id, agent, plugin, status, turn, last_seq, topic, topic_key, ended, mode, group,
    /// parent, chain}</c>).
    /// </summary>
    internal static RunChange FromJson(ReadOnlySpan<byte> body)
    {
        JsonElement v;
        try
        {
            var reader = new Utf8JsonReader(body.IsEmpty ? "{}"u8 : body);
            v = JsonElement.ParseValue(ref reader);
        }
        catch (JsonException x)
        {
            throw PluginError.Invalid($"malformed RunChange: {x.Message}");
        }
        if (v.ValueKind != JsonValueKind.Object) throw PluginError.Invalid("malformed RunChange: expected an object");
        string S(string k) => v.TryGetProperty(k, out var x) && x.ValueKind == JsonValueKind.String ? x.GetString()! : "";
        ulong N(string k) => v.TryGetProperty(k, out var x) && x.ValueKind == JsonValueKind.Number && x.TryGetUInt64(out var n) ? n : 0;
        var runId = S("run_id");
        if (runId.Length == 0) throw PluginError.Invalid("run_id is required");
        var status = AgentRun.StatusOf(S("status"));
        var ended = v.TryGetProperty("ended", out var e) && e.ValueKind is JsonValueKind.True or JsonValueKind.False
            ? e.GetBoolean()
            : status is AgentRunStatus.Succeeded or AgentRunStatus.Failed or AgentRunStatus.Cancelled or AgentRunStatus.TimedOut;
        return new RunChange
        {
            RunId = runId,
            Agent = S("agent"),
            Plugin = S("plugin"),
            Status = status,
            Turn = (int)Math.Min(N("turn"), int.MaxValue),
            LastSeq = (long)Math.Min(N("last_seq"), long.MaxValue),
            Topic = S("topic"),
            TopicKey = S("topic_key"),
            Ended = ended,
            Mode = AgentModes.Parse(S("mode")),
            // an earlier platform names no group: the run is its own
            Group = S("group") is { Length: > 0 } g ? g : runId,
            Parent = S("parent") is { Length: > 0 } p ? p : null,
            Chain = v.TryGetProperty("chain", out var c) && c.ValueKind == JsonValueKind.Array
                ? [.. c.EnumerateArray().Where(a => a.ValueKind == JsonValueKind.String).Select(a => a.GetString()!)]
                : [],
        };
    }
}

/// <summary>Who started a run, or sent it a message.</summary>
public sealed record AgentActor(Id<Platform.User> UserId, string DisplayName);

/// <summary>Why a run failed or timed out (<c>start_timeout</c>, <c>lost</c>, <c>agent_failed</c>, …).</summary>
public sealed record AgentRunError(string Code, string Message);

/// <summary>A run of one of the plugin's agents, or one its code started. Times are UTC.</summary>
public sealed record AgentRun
{
    public required string Id { get; init; }

    /// <summary>The agent's name in its plugin (<see cref="Plugin"/>).</summary>
    public required string Agent { get; init; }

    public required string Plugin { get; init; }
    public required string Engine { get; init; }

    /// <summary>Null: the engine's own model.</summary>
    public string? Model { get; init; }

    public required AgentRunStatus Status { get; init; }

    /// <summary>The run waits for follow-up messages after every turn.</summary>
    public bool Session { get; init; }

    /// <summary>The task it was started with.</summary>
    public string Input { get; init; } = "";

    /// <summary>The result of the last finished turn.</summary>
    public string? Result { get; init; }

    public AgentRunError? Error { get; init; }

    /// <summary>
    /// The caller of the request (or the member of the job run) the run was started in, or of the HTTP call that
    /// started it; the agent's own account when the plugin itself started it (<see cref="StartedByPlugin"/> names the
    /// plugin).
    /// </summary>
    public required AgentActor StartedBy { get; init; }

    /// <summary>The plugin whose code started it; null: started over HTTP (the CLI, a client).</summary>
    public string? StartedByPlugin { get; init; }

    public DateTimeOffset CreatedAt { get; init; }
    public DateTimeOffset UpdatedAt { get; init; }
    public DateTimeOffset DeadlineAt { get; init; }
    public int Turn { get; init; }

    /// <summary>The sequence number of the run's last event.</summary>
    public long LastSeq { get; init; }

    /// <summary>Where the run executes, an opaque name as the platform last reported it.</summary>
    public string Pod { get; init; } = "";

    /// <summary>
    /// The group the run belongs to: the id of the group's first run (its own id for a run that founded one). The
    /// agents of a group message each other by name; an agent never leaves its group.
    /// </summary>
    public string Group { get; init; } = "";

    /// <summary>The agent run that started this one; null: a person or a plugin's code did.</summary>
    public string? Parent { get; init; }

    /// <summary>The agent of <see cref="Parent"/>, <c>&lt;plugin&gt;.&lt;name&gt;</c>; null with it.</summary>
    public string? ParentAgent { get; init; }

    /// <summary>
    /// The person at the root: who started the run, the member its start named
    /// (<see cref="AgentRunOptions.OnBehalfOf"/>), or the one the run that started it works for; the agent's own account
    /// for a run the plugin itself started for no one (<see cref="StartedBy"/> when the platform names none).
    /// </summary>
    public required AgentActor OnBehalfOf { get; init; }

    /// <summary>
    /// How the run acts: as its agent's own account (service mode), or for the person who wrote the turn it serves
    /// (delegated mode, <see cref="Speaker"/>).
    /// </summary>
    public AgentMode Mode { get; init; }

    /// <summary>
    /// Delegated mode: the person the current turn acts for (the speaker: who wrote the inputs it serves), with all
    /// their roles. It changes only between turns (<see cref="Turn"/>). Null in service mode.
    /// </summary>
    public AgentActor? Speaker { get; init; }

    /// <summary>
    /// The agents of the chain of hand-offs that started the run, <c>&lt;plugin&gt;.&lt;name&gt;</c>, in delegation
    /// order: the agent started first, then each agent it handed off to, the run's own agent last (only it for a run
    /// a person or a plugin's code started).
    /// </summary>
    public IReadOnlyList<string> Chain { get; init; } = [];

    /// <summary>The run is over: nothing more is written to it.</summary>
    public bool Ended => Status is AgentRunStatus.Succeeded or AgentRunStatus.Failed or AgentRunStatus.Cancelled
        or AgentRunStatus.TimedOut;

    /// <summary>The platform's name of a status (<c>timed_out</c>) → the status.</summary>
    internal static AgentRunStatus StatusOf(string status) => status switch
    {
        "starting" or "queued" => AgentRunStatus.Starting,
        "running" => AgentRunStatus.Running,
        "idle" => AgentRunStatus.Idle,
        "succeeded" => AgentRunStatus.Succeeded,
        "failed" => AgentRunStatus.Failed,
        "cancelled" => AgentRunStatus.Cancelled,
        "timed_out" => AgentRunStatus.TimedOut,
        _ => AgentRunStatus.Unknown,
    };

    private static AgentActor Actor(AgentRunActor? a) => new(new Id<Platform.User>(a?.UserId ?? ""), a?.DisplayName ?? "");

    internal static AgentRun From(V1.AgentRun r) => new()
    {
        Id = r.Id,
        Agent = r.Agent,
        Plugin = r.Plugin,
        Engine = r.Engine,
        Model = r.Model.Length > 0 ? r.Model : null,
        Status = StatusOf(r.Status),
        Session = r.Session,
        Input = r.Input,
        Result = r.Result.Length > 0 ? r.Result : null,
        Error = r.Error is { } e ? new AgentRunError(e.Code, e.Message) : null,
        StartedBy = Actor(r.StartedBy),
        StartedByPlugin = r.StartedByPlugin.Length > 0 ? r.StartedByPlugin : null,
        CreatedAt = DateTimeOffset.FromUnixTimeMilliseconds(r.CreatedAt),
        UpdatedAt = DateTimeOffset.FromUnixTimeMilliseconds(r.UpdatedAt),
        DeadlineAt = DateTimeOffset.FromUnixTimeMilliseconds(r.DeadlineAt),
        Turn = (int)r.Turn,
        LastSeq = (long)r.LastSeq,
        Pod = r.Pod,
        Group = r.Group,
        Parent = r.Parent.Length > 0 ? r.Parent : null,
        ParentAgent = r.ParentAgent.Length > 0 ? r.ParentAgent : null,
        OnBehalfOf = Actor(r.OnBehalfOf ?? r.StartedBy),
        Mode = AgentModes.FromWire(r.Mode),
        Speaker = r.Speaker is { UserId.Length: > 0 } speaker ? Actor(speaker) : null,
        Chain = [.. r.Chain],
    };
}

/// <summary>
/// One event of a run: <see cref="Type"/> is <c>message</c>, <c>tool</c>, <c>turn</c>, <c>status</c>,
/// <c>progress</c> or <c>error</c>, and <see cref="Data"/> the whole event as the platform keeps it, with the fields
/// of its type.
/// </summary>
public sealed record AgentEvent(long Seq, DateTimeOffset At, string Type, JsonObject Data)
{
    /// <summary>A string field of the event (<c>text</c>, <c>role</c>, <c>name</c>, <c>phase</c>, <c>summary</c>, …), or null.</summary>
    public string? Str(string field) =>
        Data[field] is JsonValue v && v.GetValueKind() == JsonValueKind.String ? v.GetValue<string>() : null;

    /// <summary>The text of a <c>message</c>, <c>status</c> or <c>progress</c> event.</summary>
    public string? Text => Str("text");
}

/// <summary>The text of one message while the agent writes it.</summary>
public sealed record AgentPartialMessage(string MessageId, string Text);

/// <summary>
/// The messages being written right now: text, not events (the finished message arrives as an event and takes their
/// place). <see cref="Rev"/> counts the changes (0: nothing was written yet).
/// </summary>
public sealed record AgentPartial(long Rev, IReadOnlyList<AgentPartialMessage> Messages)
{
    /// <summary>The unfinished text, the messages joined by blank lines.</summary>
    public string Text => string.Join("\n\n", Messages.Select(m => m.Text));
}

/// <summary>A run with its events after a sequence number (oldest first) and its unfinished text.</summary>
public sealed record AgentEvents(AgentRun Run, IReadOnlyList<AgentEvent> Events, AgentPartial Partial);

/// <summary>How a run is started, when it differs from what the agent declares.</summary>
public sealed record AgentRunOptions
{
    public AgentEngine? Engine { get; init; }
    public string? Model { get; init; }

    /// <summary>The run is a session (it waits for follow-up messages after every turn), or is not.</summary>
    public bool? Session { get; init; }

    /// <summary>The longest the run takes, from a minute to six hours.</summary>
    public TimeSpan? Timeout { get; init; }

    /// <summary>
    /// The group the run joins: one this plugin's code founded, that is, the <see cref="AgentRun.Group"/> of a run
    /// its code started. Null: the run founds a new group (a run in service mode started while serving a call of a
    /// delegated run answers that run, joins its group and ends with it).
    /// </summary>
    public string? Group { get; init; }

    /// <summary>
    /// Tell the person the run works for, in their inbox, when it finishes (a run that fails or runs out of time
    /// always tells them).
    /// </summary>
    public bool Notify { get; init; }

    /// <summary>
    /// Where the notification of the run's end opens: <see cref="Sdk.NotifyLink.Screen{TParams}"/> or
    /// <see cref="Sdk.NotifyLink.Overlay{TParams}"/> of this plugin's UI (400 <c>bad_request</c> when the UI has no
    /// such target or params).
    /// </summary>
    public NotifyLink? NotifyLink { get; init; }

    /// <summary>
    /// The name of a topic of this plugin (declared with <c>Plugin.Topic</c>; <c>MyTopic.Name</c>) the platform
    /// invalidates, for every key, whenever the run changes, as it does the topic the agent declares: how a plugin
    /// follows the runs it starts of another plugin's agent. 400 <c>bad_request</c> when the plugin declares no such
    /// topic.
    /// </summary>
    public string? Topic { get; init; }

    /// <summary>
    /// The key of <see cref="Topic"/> to invalidate, as the platform matches it: only the screens that follow the topic
    /// for this key re-read. Made with <see cref="Agents.TopicKey{TKey}"/>; null: every key.
    /// </summary>
    public string? TopicKey { get; init; }

    /// <summary>
    /// Files the run is given (the plugin's own: a request's <c>File</c> fields, a row's, files it made; another id is
    /// 409 <c>file_unknown</c>). They are kept while the run lives, the agent may read them, and its input lists each
    /// one; it downloads those it needs.
    /// </summary>
    public IReadOnlyList<File>? Files { get; init; }

    /// <summary>
    /// The member the run works for (<see cref="AgentRun.OnBehalfOf"/>). In a request or a member's job run it may name
    /// only that caller (400 <c>bad_request</c> otherwise). When the plugin itself starts the run (no caller, or
    /// <c>ctx.AsSystem(..)</c>) it names an active person of the workspace who reaches the plugin (400
    /// <c>bad_request</c> otherwise): they are told of the run's end (<see cref="Notify"/>), see the run and its events
    /// with their own sign-in and may stop it. Null: such a run works for no one, and <see cref="Notify"/> and
    /// <see cref="NotifyLink"/> are 400 <c>bad_request</c>. In service mode it never changes what the agent may do: the
    /// agent works as its own account, with its own roles; in delegated mode they are the run's first speaker.
    /// </summary>
    public Id<Platform.User>? OnBehalfOf { get; init; }

    /// <summary>
    /// How the run acts: one of the modes the agent declares (<see cref="AgentOptions.Modes"/>; 400
    /// <c>mode_not_declared</c> otherwise). Null: service mode when the agent declares it, else delegated mode. A
    /// delegated run's first speaker is the person of the context: the caller of the request, the member of the job's run, or
    /// <see cref="OnBehalfOf"/> (400 <c>speaker_required</c> without one); they must be an active person who reaches the
    /// agent's plugin and holds one of its callers (403 <c>speaker_not_allowed</c>).
    /// <para>
    /// A start made while the plugin serves a call of a delegated run acts for the person that run serves (the
    /// initiator): an agent that declares delegated mode runs in delegated mode; one that declares only service mode
    /// runs as itself, and only when that person holds one of its callers (403 <c>speaker_not_allowed</c>); its result
    /// returns to the run that started it. Either way the new run's scopes are its agent's narrowed by those of the
    /// run that started it.
    /// </para>
    /// </summary>
    public AgentMode? Mode { get; init; }
}

/// <summary>What a follow-up message to a run carries besides its text (<see cref="Agents.Send(string, string, AgentSendOptions)"/>).</summary>
public sealed class AgentSendOptions
{
    /// <summary>Files given to the run, as <see cref="AgentRunOptions.Files"/> are.</summary>
    public IReadOnlyList<File>? Files { get; init; }

    /// <summary>
    /// Delegated mode, from code with no person (a job, the run-change hook): the person who wrote the message, its
    /// speaker. With a caller of the request it may name only that caller (400 <c>bad_request</c> otherwise).
    /// </summary>
    public Id<Platform.User>? OnBehalfOf { get; init; }
}

/// <summary>The names and wire values of <see cref="AgentMode"/>.</summary>
internal static class AgentModes
{
    /// <summary>The mode's name: <c>own</c>, <c>caller</c>.</summary>
    public static string Name(AgentMode mode) => mode == AgentMode.Delegated ? "delegated" : "service";

    /// <summary>The mode by its name; any other name (a newer platform's, or none) is <see cref="AgentMode.Service"/>.</summary>
    public static AgentMode Parse(string name) => name == "delegated" ? AgentMode.Delegated : AgentMode.Service;

    public static AgentMode FromWire(V1.AgentMode mode) => mode == V1.AgentMode.Delegated ? AgentMode.Delegated : AgentMode.Service;

    public static V1.AgentMode ToWire(AgentMode mode) => mode == AgentMode.Delegated ? V1.AgentMode.Delegated : V1.AgentMode.Service;
}

/// <summary>
/// An agent of the workspace the caller of the request may start a run of (<see cref="Agents.Available"/>), as its
/// installed package describes it.
/// </summary>
public sealed record AvailableAgent
{
    /// <summary><c>&lt;plugin&gt;.&lt;name&gt;</c>: what <see cref="Agents.Run"/> takes.</summary>
    public required string Agent { get; init; }

    public required string Plugin { get; init; }
    public required string Name { get; init; }

    /// <summary>Its display name: the declared title, else its name.</summary>
    public required string Title { get; init; }

    /// <summary>What it is for, in a sentence (empty: not said).</summary>
    public string Description { get; init; } = "";

    /// <summary>Its glyph, a lucide icon name; null: none.</summary>
    public string? Icon { get; init; }

    /// <summary>The engine its runs get in this workspace when a start names none: an owner's or admin's choice, else the one it declares, else its connection's; null: none can be resolved (it has no connection).</summary>
    public string? Engine { get; init; }

    /// <summary>Its runs are sessions by its declaration.</summary>
    public bool Session { get; init; }

    /// <summary>Its plugin's title, else the plugin's id.</summary>
    public required string PluginTitle { get; init; }

    internal static AvailableAgent From(V1.AvailableAgent a) => new()
    {
        Agent = a.Agent,
        Plugin = a.Plugin,
        Name = a.Name,
        Title = a.Title,
        Description = a.Description,
        Icon = a.Icon.Length > 0 ? a.Icon : null,
        Engine = a.Engine.Length > 0 ? a.Engine : null,
        Session = a.Session,
        PluginTitle = a.PluginTitle,
    };
}

/// <summary>
/// The runs of the plugin's agents (<c>ctx.Agents</c>). A plugin reaches the runs of its own agents, all of them,
/// whoever started them, and the runs its code started of other plugins' agents: its endpoints decide whom to show
/// which run. Who starts a run, and sends a message, is the context: the caller of the request being handled; the
/// member a job run runs as; or, with no caller (a scheduled job, a job that runs as the system, the run-change hook)
/// or in <c>ctx.AsSystem(..)</c>, the plugin itself, for its own agents only, as the agent's own account
/// (<see cref="AgentRunOptions.OnBehalfOf"/> names the member such a run works for).
/// </summary>
public readonly struct Agents
{
    private readonly Ctx _ctx;

    internal Agents(Ctx ctx) { _ctx = ctx; }

    private static PluginError Unexpected() => PluginError.Unavailable("platform: unexpected syscall result");

    private async Task<AgentRun> RunOf(Syscall call) =>
        AgentRun.From((await _ctx.Syscall(call)).AgentRun ?? throw Unexpected());

    /// <summary>
    /// Starts a run of the agent <paramref name="agent"/> with the task <paramref name="input"/>, as the agent
    /// declares its runs unless <paramref name="options"/> say otherwise: the plugin's own agent by its name, or an
    /// agent of another plugin of the workspace as <c>&lt;plugin&gt;.&lt;name&gt;</c> (403 <c>forbidden</c> when the
    /// caller does not reach that plugin or is an agent's account). It is started by this request's caller, or in a job
    /// run by the member it runs as, who must hold one of the agent's callers (<c>AgentOptions.Callers</c>; none: nobody
    /// may): 403 <c>missing_role</c> otherwise, and carry every scope of its <c>AgentOptions.CallScopes</c> (a person
    /// carries every scope; a call of an agent's run only the run's): 403 <c>missing_scope</c> otherwise. With no caller (a scheduled job, a job that runs as the system, the
    /// run-change hook) or in <c>ctx.AsSystem(..)</c> the plugin itself starts it, as the agent's own account, with no
    /// callers to hold: its own agents only (another plugin's: 403 <c>forbidden</c>), for the member
    /// <see cref="AgentRunOptions.OnBehalfOf"/> names or for no one. 404 <c>unknown_agent</c> when there is no such
    /// agent. Another plugin's agent needs the capability <c>agents:call</c> naming it (<see cref="Plugin.CallsAgents"/>),
    /// and so does each plugin whose call led to this code, unless it is the agent's own: 403 <c>capability_missing</c>
    /// otherwise. With
    /// <see cref="AgentRunOptions.Group"/> the run joins a group this plugin's code founded (the
    /// <see cref="AgentRun.Group"/> of a run its code started) instead of founding one: 404 <c>unknown_group</c> when
    /// the platform no longer remembers the group's first run or another plugin founded it, 409 <c>agent_in_group</c>
    /// when the agent has a live run in the group already, 409 <c>group_full</c> when the group has its eight live
    /// runs.
    /// </summary>
    public Task<AgentRun> Run(string agent, string input, AgentRunOptions? options = null)
    {
        var start = new AgentRunStart
        {
            Agent = agent,
            Input = input,
            Engine = options?.Engine?.ToString().ToLowerInvariant() ?? "",
            Model = options?.Model ?? "",
            TimeoutS = options?.Timeout is { } t ? (uint)Math.Clamp(t.TotalSeconds, 0, uint.MaxValue) : 0,
            RequestId = _ctx.Request.Id,
            OnBehalfOf = options?.OnBehalfOf?.ToString() ?? "",
            AsSystem = _ctx.System,
        };
        // left unset unless said: the agent's declaration decides
        if (options?.Session is { } session) start.Session = session;
        // empty: the run founds a new group
        if (options?.Group is { } group) start.Group = group;
        start.Notify = options?.Notify ?? false;
        if (options?.NotifyLink is { } link) start.NotifyLink = link.Wire();
        if (options?.Topic is { } topic) start.Topic = topic;
        if (options?.TopicKey is { } topicKey) start.TopicKey = topicKey;
        if (options?.Files is { } files) start.Files.AddRange(files.Select(Sdk.Files.Wire));
        // unset unless said: the agent's declaration decides
        if (options?.Mode is { } mode) start.Mode = AgentModes.ToWire(mode);
        return RunOf(new Syscall { AgentRun = start });
    }

    /// <summary>
    /// The key of <paramref name="topic"/> as the platform matches it, for <see cref="AgentRunOptions.TopicKey"/>:
    /// <c>new AgentRunOptions { Topic = Conversation.Name, TopicKey = Agents.TopicKey(Conversation, key) }</c>.
    /// </summary>
    public static string TopicKey<TKey>(Ui.Topic<TKey> topic, TKey key) where TKey : class =>
        Ctx.CanonicalKey(JsonSerializer.SerializeToNode(key, CelobusJson.Options));

    /// <summary>
    /// The agents of the workspace this request's caller may start a run of: those of the plugins they reach, this
    /// plugin's own among them, whose callers (<c>AgentOptions.Callers</c>) name a role the caller holds and whose call
    /// scopes (<c>AgentOptions.CallScopes</c>) it carries (for a call of an agent's run: the run's person now and the
    /// run's scopes), sorted by plugin and name; of other plugins' agents, only those the plugin declares
    /// (<c>agents:call</c>, <see cref="Plugin.CallsAgents"/>). 403 <c>forbidden</c> outside a request of a signed-in
    /// caller and for an agent's account.
    /// </summary>
    public async Task<IReadOnlyList<AvailableAgent>> Available()
    {
        var call = new Syscall { AgentsAvailable = new AgentsAvailable { RequestId = _ctx.Request.Id } };
        var page = (await _ctx.Syscall(call)).AgentsAvailable ?? throw Unexpected();
        return [.. page.Agents.Select(AvailableAgent.From)];
    }

    /// <summary>
    /// The run; 404 <c>not_found</c> when the plugin does not see it: neither a run its code started, nor one of a group
    /// its code founded, nor a run of its agents in service mode.
    /// </summary>
    public Task<AgentRun> Get(string runId) => RunOf(new Syscall { AgentGet = new AgentRunGet { RunId = runId } });

    /// <summary>
    /// The run, its events after the sequence number <paramref name="after"/> (0: from the first; oldest first, at
    /// most <paramref name="limit"/>, 0: all the run keeps) and the text being written. Answered at once: follow the
    /// agent's topic to know when to read again.
    /// </summary>
    public async Task<AgentEvents> Events(string runId, long after = 0, int limit = 0)
    {
        var call = new Syscall { AgentEvents = new AgentRunEvents { RunId = runId, After = (ulong)Math.Max(after, 0), Limit = (uint)Math.Max(limit, 0) } };
        var page = (await _ctx.Syscall(call)).AgentEvents ?? throw Unexpected();
        var events = page.Events.Select(e =>
        {
            JsonObject data;
            try { data = JsonNode.Parse(e.Json.Span) as JsonObject ?? []; }
            catch (JsonException) { data = []; }
            return new AgentEvent((long)e.Seq, DateTimeOffset.FromUnixTimeMilliseconds(e.At), e.Type, data);
        }).ToList();
        var partial = new AgentPartial((long)(page.Partial?.Rev ?? 0),
            [.. (page.Partial?.Messages ?? []).Select(m => new AgentPartialMessage(m.MessageId, m.Text))]);
        return new AgentEvents(AgentRun.From(page.Run ?? throw Unexpected()), events, partial);
    }

    /// <summary>
    /// The recent runs the plugin sees (its code started them, they belong to a group its code founded, or they are its
    /// agents' runs in service mode; a run in delegated mode outside the groups it founded no plugin sees), newest
    /// first: of one agent
    /// (its name, or <c>&lt;plugin&gt;.&lt;name&gt;</c> of another plugin's) or (null) of all, at most
    /// <paramref name="limit"/> (0: 50; the platform keeps 200), of one group (<see cref="AgentRun.Group"/>) when
    /// <paramref name="group"/> names it.
    /// </summary>
    public async Task<IReadOnlyList<AgentRun>> List(string? agent = null, int limit = 0, string? group = null)
    {
        var call = new Syscall
        {
            AgentRuns = new AgentRunList { Agent = agent ?? "", Limit = (uint)Math.Max(limit, 0), Group = group ?? "" },
        };
        var page = (await _ctx.Syscall(call)).AgentRuns ?? throw Unexpected();
        return [.. page.Runs.Select(AgentRun.From)];
    }

    /// <summary>
    /// Sends a follow-up message to a run that has not ended, as whoever starts runs in this context (<see cref="Run"/>);
    /// the sequence number of the input. A caller or member must hold one of the run's agent's callers
    /// (<c>AgentOptions.Callers</c>): 403 <c>missing_role</c> otherwise, and carry its call scopes
    /// (<c>AgentOptions.CallScopes</c>): 403 <c>missing_scope</c> otherwise; the plugin itself writes to the runs of its own
    /// agents only (403 <c>forbidden</c> otherwise), as the agent's account. 409 <c>run_ended</c> when the run is over. A
    /// run of another plugin's agent takes messages only from a plugin that declares the capability <c>agents:call</c>
    /// naming it (<see cref="Plugin.CallsAgents"/>), as <see cref="Run"/> starts it: 403 <c>capability_missing</c>
    /// otherwise.
    /// <para>
    /// Delegated mode: the person of this request (its caller, also in <c>ctx.AsSystem(..)</c>) wrote the message and is
    /// its speaker: the turn that serves it acts for them. Forward each person's message in that person's own request.
    /// Without a person (a job, the run-change hook) name them with <see cref="AgentSendOptions.OnBehalfOf"/> (400
    /// <c>speaker_required</c> otherwise). They must be an active person who reaches the agent's plugin and holds one
    /// of its callers (403 <c>speaker_not_allowed</c>). Sent from a call of another delegated run, the message is that
    /// run's speaker's and is taken only by a run serving the same person (409 <c>mode_mismatch</c> otherwise, as for a
    /// message into a service-mode run working for someone else). 429 <c>run_busy</c> when 50 inputs wait already. Each
    /// turn serves the inputs of one person, in the order they came; the speaker changes only between turns.
    /// </para>
    /// </summary>
    public Task<long> Send(string runId, string text) => Send(runId, text, new AgentSendOptions());

    /// <summary>
    /// Sends a follow-up message with <paramref name="files"/> given to the run as <see cref="AgentRunOptions.Files"/>
    /// are (the plugin's own files; 409 <c>file_unknown</c> otherwise).
    /// </summary>
    public Task<long> Send(string runId, string text, IEnumerable<File> files) =>
        Send(runId, text, new AgentSendOptions { Files = [.. files] });

    /// <summary>
    /// Sends a follow-up message with files and, from code with no person, the person who wrote it
    /// (<see cref="AgentSendOptions"/>), as <see cref="Send(string, string)"/> does.
    /// </summary>
    public async Task<long> Send(string runId, string text, AgentSendOptions options)
    {
        var send = new AgentRunSend
        {
            RunId = runId,
            Text = text,
            RequestId = _ctx.Request.Id,
            AsSystem = _ctx.System,
            OnBehalfOf = options.OnBehalfOf?.ToString() ?? "",
        };
        send.Files.AddRange((options.Files ?? []).Select(Sdk.Files.Wire));
        return (long)((await _ctx.Syscall(new Syscall { AgentSend = send })).AgentInput ?? throw Unexpected()).Seq;
    }

    /// <summary>Stops the run now; a run that ended stays as it is.</summary>
    public Task<AgentRun> Cancel(string runId) => RunOf(new Syscall { AgentCancel = new AgentRunCancel { RunId = runId } });

    /// <summary>Ends a session after the turn in progress.</summary>
    public Task<AgentRun> Close(string runId) => RunOf(new Syscall { AgentClose = new AgentRunClose { RunId = runId } });
}

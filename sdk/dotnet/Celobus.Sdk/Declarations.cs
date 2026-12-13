// Declarations a plugin writes: messages, entities, descriptions, and the plugin's identity (roles, scopes,
// capabilities). The SDK reads them by reflection; `partial` is accepted, not required.
namespace Celobus.Sdk;

/// <summary>What a <see cref="MessageAttribute"/> type is used for (the descriptor's <c>kind</c>).</summary>
public enum MessageKind
{
    Message,
    Event,
    Job,
    Settings,
}

/// <summary>
/// A message of the plugin's contract: a record (or class) whose public properties are its fields, or an enum whose
/// members are its values (snake_case). The protobuf message name is the type name.
/// </summary>
[AttributeUsage(AttributeTargets.Class | AttributeTargets.Enum, Inherited = false)]
public sealed class MessageAttribute : Attribute
{
    public MessageKind Kind { get; set; } = MessageKind.Message;
}

/// <summary>
/// On a <see cref="MessageAttribute"/> class (a view a screen reads often): its fields at their protobuf default —
/// <c>""</c>, <c>0</c>, <c>false</c>, an empty list, a message whose JSON is <c>{}</c> — are left out of the JSON it
/// is written as. An enum and an optional (nullable) field that has a value are still written; readers take a missing
/// field as its default, so only the wire changes. Not for entities.
/// </summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false)]
public sealed class OmitDefaultsAttribute : Attribute;

/// <summary>Who makes an entity's key <c>id</c>.</summary>
public enum KeyType
{
    /// <summary>A UUIDv7 made by the store (the default).</summary>
    Uuid,

    /// <summary>An identity made by the store.</summary>
    I64,

    /// <summary>A natural key the author supplies.</summary>
    String,
}

/// <summary>
/// An entity: a record whose fields are its columns, with an <c>Id</c> of type <c>Id&lt;Self&gt;</c>. Its name is the
/// snake_case type name (<c>OrderLine</c> → <c>order_line</c>); it is also a message. With <see cref="Plugin"/>, it is
/// another plugin's entity this plugin reads (<c>ctx.Query&lt;T&gt;()</c>), as the client <c>celobus plugin add</c>
/// generates declares it: never an entity of this plugin.
/// </summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false)]
public sealed class EntityAttribute : Attribute
{
    /// <summary>The provider's plugin id, for a dependency's entity (null: an entity of this plugin).</summary>
    public string? Plugin { get; set; }

    public KeyType Key { get; set; } = KeyType.Uuid;
    public bool SoftDelete { get; set; }
    public bool Version { get; set; }
    public bool AppendOnly { get; set; }

    /// <summary>The property that names a row (<c>nameof(Number)</c>); default <c>Name</c>, <c>Title</c>, <c>Number</c>, else <c>Id</c>.</summary>
    public string? Label { get; set; }

    /// <summary>
    /// <see cref="EntityStorage.Olap"/>: the rows are kept in the analytic copy only, filled by the entity's load
    /// (<c>.Load&lt;T&gt;(..)</c>) after the lake tables it reads change, or when the plugin asks
    /// (<c>ctx.Analytics().Snapshot().Load&lt;T&gt;().RequestAsync()</c>), and read with <c>ctx.Analytics().Query&lt;T&gt;()</c> only (<c>ctx.Db&lt;T&gt;()</c> and <c>ctx.Query&lt;T&gt;()</c>
    /// are refused: CELOBUS061 at compile time). Never written; no history, <c>SoftDelete</c>, <c>Version</c> nor
    /// <c>AppendOnly</c>.
    /// </summary>
    public EntityStorage Storage { get; set; }

    /// <summary>
    /// With <see cref="EntityStorage.Olap"/>: the properties that key a row (<c>[nameof(Day), nameof(Store)]</c>: required
    /// plain values), unique among the rows a load gives; the row's <c>Id</c> is a uuid made from their values.
    /// </summary>
    public string[] OlapKey { get; set; } = [];
}

/// <summary>Where an entity's rows are kept.</summary>
public enum EntityStorage
{
    /// <summary>The workspace's database (and the analytic copy, as every entity).</summary>
    Default,

    /// <summary>The analytic copy only, filled by the entity's load from the Data Lakehouse.</summary>
    Olap,
}

/// <summary>
/// The row of an analytic view of the plugin: a record whose public properties are its columns, declared with
/// <c>.View(from x in Views.From&lt;T&gt;() .. select new Sales(..))</c> and read with <c>ctx.Query&lt;Sales&gt;()</c> or
/// <c>ctx.Analytics().Query&lt;Sales&gt;()</c>, never written. Its name is the type's in snake_case unless
/// <see cref="Name"/> sets it; its <c>[Describe]</c> is the view's description (an agent of the plugin reads it to pick
/// the view).
/// </summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false)]
public sealed class ViewAttribute : Attribute
{
    /// <summary>The view's name (snake_case); null: the type's name in snake_case.</summary>
    public string? Name { get; set; }
}

/// <summary>
/// An entity's history in the workspace's Data Lakehouse (History.cs). On the entity, <c>[History("audit")]</c>: it keeps its
/// history in that layer of the lake (one the plugin declares with <c>.Layer(..)</c>): every change of its kept columns,
/// each its own row with when it was made and by whom. On a column, <c>[History]</c>: the history keeps that column's
/// changes. With <see cref="All"/> every column is kept, but the encrypted ones, the lists and messages and, unless
/// <see cref="Unmasked"/> is said too, the masked ones. Who reads it: <c>.HistoryRead&lt;T&gt;(roles)</c>,
/// <c>.HistoryReadAsSystem&lt;T&gt;()</c>, <c>.HistoryExport&lt;T&gt;()</c>.
/// </summary>
[AttributeUsage(AttributeTargets.Class | AttributeTargets.Property | AttributeTargets.Parameter, Inherited = false)]
public sealed class HistoryAttribute : Attribute
{
    /// <summary>On a column: the entity's history keeps its changes.</summary>
    public HistoryAttribute() { }

    /// <summary>On the entity: the layer of the lake its history goes to.</summary>
    public HistoryAttribute(string layer) => Layer = layer;

    /// <summary>The layer (on the entity).</summary>
    public string? Layer { get; }

    /// <summary>
    /// Every column is kept, the ones a later version adds too, but the encrypted ones, the lists and messages and,
    /// unless <see cref="Unmasked"/>, the masked ones (<c>celobus plugin check</c> lists what it left out).
    /// </summary>
    public bool All { get; set; }

    /// <summary>Masked columns may be kept: their values go to the lake as they are (the lake has no masks).</summary>
    public bool Unmasked { get; set; }
}

/// <summary>An entity column whose values are unique (among the rows that are not deleted, on a soft-delete entity).</summary>
[AttributeUsage(AttributeTargets.Property | AttributeTargets.Parameter, Inherited = false)]
public sealed class UniqueAttribute : Attribute;

/// <summary>
/// An entity column the platform keeps encrypted at rest with the workspace's key (never unique, indexed, filtered,
/// sorted, a ref, the id, the label or read by declared SQL).
/// </summary>
[AttributeUsage(AttributeTargets.Property | AttributeTargets.Parameter, Inherited = false)]
public sealed class EncryptedAttribute : Attribute;

/// <summary>
/// An index of an entity's table. On a property: an index of that column. On the entity: an index over several
/// columns in order, each a property name or a system column, optionally followed by <c>asc</c> (the default) or
/// <c>desc</c>, then by <c>nulls first</c> or <c>nulls last</c> (the default, in either direction)
/// (<c>[Index(nameof(OwnerId), "CreatedAt desc")]</c>, <c>[Index("DueAt desc nulls first")]</c>); other words are
/// an error. <c>Unique = true</c> makes it a unique one. On a
/// <c>Geometry</c> property: a spatial index that the analytic engine's spatial conditions against a value read
/// (<c>Within</c>, <c>Intersects</c>, <c>InBox</c>; <c>Contains</c> and <c>DWithin</c> of a point); a geometry is
/// never unique nor in an index over several columns.
/// </summary>
[AttributeUsage(AttributeTargets.Class | AttributeTargets.Property | AttributeTargets.Parameter, Inherited = false, AllowMultiple = true)]
public sealed class IndexAttribute(params string[] columns) : Attribute
{
    public IReadOnlyList<string> Columns { get; } = columns;
    public bool Unique { get; set; }
}

/// <summary>
/// A <c>string</c> entity column searched by full text (<c>Filter&lt;T&gt;.Search</c>), in a PostgreSQL text search
/// language (<c>[Searchable("english")]</c>; <c>simple</c> by default). At most 8 per entity; the platform indexes
/// it for full-text and substring search.
/// </summary>
[AttributeUsage(AttributeTargets.Property | AttributeTargets.Parameter, Inherited = false)]
public sealed class SearchableAttribute(string language = "simple") : Attribute
{
    public string Language { get; } = language;
}

/// <summary>
/// The navigations of a ref column (<c>Id&lt;Target&gt;</c>): <c>Nav</c>, the forward one (default: the column's
/// snake_case name without <c>_id</c>), and <c>Inverse</c>, the one on the target (an entity of this plugin) that
/// lists the rows pointing at it; both are what <c>.Include(..)</c> names. <c>OnDelete</c>: what the ref does when its
/// target is deleted for good (<see cref="Sdk.OnDelete"/>).
/// <c>[Ref(Nav = "order", Inverse = "lines", OnDelete = OnDelete.Cascade)] Id&lt;Order&gt; OrderId</c>.
/// </summary>
[AttributeUsage(AttributeTargets.Property | AttributeTargets.Parameter, Inherited = false)]
public sealed class RefAttribute : Attribute
{
    public string? Nav { get; set; }
    public string? Inverse { get; set; }
    public OnDelete OnDelete { get; set; }
}

/// <summary>
/// What a ref does when the row it names is deleted for good, alike for a ref to an entity of the plugin and to a
/// dependency's entity (one the plugin reads: <c>[Ref(OnDelete = OnDelete.Cascade)] Id&lt;Deps.Crm.Lead&gt; LeadId</c>):
/// <c>Restrict</c> (the default: the deletion is refused at once while rows refer to the target), <c>Cascade</c> (the
/// referring rows are deleted with it, theirs by their own refs), <c>SetNull</c> (an optional ref is cleared),
/// <c>NoAction</c> (as <c>Restrict</c>, but checked at the end of the statement, so a statement that also removes the
/// referring rows passes). A refused deletion is 409 <c>conflict</c> with <c>details.held_by</c>, the referring entity
/// (<c>&lt;plugin&gt;.&lt;entity&gt;</c>), and <c>details.count</c> when the caller may read it
/// (<see cref="PluginError.HeldBy"/>). A ref to the directory keeps the id (<c>Keep</c>, the default) or is cleared
/// (<c>SetNull</c>). A soft delete of the target does nothing: the rows go (or are cleared) when it is removed for
/// good.
/// </summary>
public enum OnDelete
{
    /// <summary>Not declared: the default of the ref's kind.</summary>
    Default,
    Restrict,
    Cascade,
    SetNull,
    NoAction,
    Keep,
}

/// <summary>The description of a message, entity, field or enum in the descriptor.</summary>
[AttributeUsage(AttributeTargets.Class | AttributeTargets.Enum | AttributeTargets.Property | AttributeTargets.Parameter |
                AttributeTargets.Field, Inherited = false)]
public sealed class DescribeAttribute(string text) : Attribute
{
    public string Text { get; } = text;
}

/// <summary>
/// A ref target outside the plugin: the directory's <c>platform.user</c> (the SDK's own marker types), or another
/// plugin's entity (<c>[RefTarget("catalog.product")]</c> on the marker classes of a generated dependency client), so
/// <c>Id&lt;T&gt;</c> of the marker is a <c>ref:catalog.product</c>.
/// </summary>
[AttributeUsage(AttributeTargets.Class, Inherited = false)]
public sealed class RefTargetAttribute(string target) : Attribute
{
    public string Target { get; } = target;
}

/// <summary>
/// A dependency's entity this plugin reads (<c>ctx.Query&lt;T&gt;()</c>) and the fields it reads, as the client
/// <c>celobus plugin add</c> generates lists them; declared with <c>.Reads(plugin, reads)</c>.
/// </summary>
public sealed record DependencyRead(string Entity, ReadField[] Fields);

/// <summary>A field of a dependency's entity this plugin reads, with its descriptor type (<c>optional string</c>).</summary>
public sealed record ReadField(string Name, string Type);

/// <summary>Which members a plugin role is given by default.</summary>
public enum RoleDefault
{
    None,
    Member,
    Admin,
}

/// <summary>
/// A plugin role: <c>new("manager") { Title = "Order manager", Strict = true }</c>. Declared on the plugin with
/// <c>.Role(..)</c>; an endpoint names the roles it admits. <c>Strict</c>: only an explicit assignment counts,
/// <c>workspace.admin</c> does not substitute.
/// </summary>
public sealed record Role(string Name)
{
    public string Title { get; init; } = "";
    public string Description { get; init; } = "";
    public bool Strict { get; init; }
    public RoleDefault DefaultFor { get; init; } = RoleDefault.None;

    /// <summary>The platform's base roles (a higher one implies the lower ones).</summary>
    public static readonly Role WorkspaceOwner = new("workspace.owner");

    public static readonly Role WorkspaceAdmin = new("workspace.admin");
    public static readonly Role WorkspaceMember = new("workspace.member");
    public static readonly Role WorkspaceGuest = new("workspace.guest");

    internal bool IsPlatform => Name.StartsWith("workspace.", StringComparison.Ordinal);
}

/// <summary>
/// A scope of the plugin's API: <c>Scope.Read</c>, <c>Scope.Write</c> (implicit; declare them to give them a title)
/// or <c>new Scope("export")</c>. The title is the consent text.
/// </summary>
public sealed record Scope(string Name)
{
    public string Title { get; init; } = "";
    public string Description { get; init; } = "";
    public bool Sensitive { get; init; }

    public static readonly Scope Read = new("read");
    public static readonly Scope Write = new("write");
}

/// <summary>A power beyond the plugin's own data, approved at install; declared with a reason.</summary>
public sealed record Capability(string Name)
{
    public static readonly Capability AuthzBypass = new("authz:bypass");
    public static readonly Capability IdentityManage = new("identity:manage");
    public static readonly Capability PushSend = new("push:send");
    public static readonly Capability SqlWrite = new("sql:write");
    public static readonly Capability SqlUnsafe = new("sql:unsafe");
    public static readonly Capability BlobsUse = new("blobs:use");
    public static readonly Capability McpTools = new("mcp:tools");
    /// <summary>
    /// Starts and messages agents of other plugins, those <see cref="Plugin.CallsAgents"/> names; its own agents need no
    /// capability.
    /// </summary>
    public static readonly Capability AgentsCall = new("agents:call");
    /// <summary>
    /// Runs SQL over the lake as its caller (<c>ctx.Lake().Sql(..)</c>): what the caller's roles let it read, nothing
    /// more.
    /// </summary>
    public static readonly Capability LakeSql = new("lake:sql");

    internal static readonly HashSet<string> Known =
    [
        "authz:bypass", "identity:manage", "push:send", "sql:write", "sql:unsafe", "blobs:use", "mcp:tools", "agents:call",
        "lake:sql",
    ];
}

/// <summary>The coding-agent CLI that runs an agent.</summary>
public enum AgentEngine
{
    /// <summary>Claude Code: the engine of an agent that names none.</summary>
    Claude,
    Codex,
    Pi,
}

/// <summary>
/// How an agent's run acts (<see cref="AgentOptions.Modes"/>, <see cref="AgentRunOptions.Mode"/>). In both modes the
/// agent's scopes (<see cref="AgentOptions.Scopes"/>) narrow what the run may do: a call of the run carries only the
/// scopes both the agent and whoever wrote into the turn being served hold (<see cref="Caller.Scopes"/>).
/// </summary>
public enum AgentMode
{
    /// <summary>
    /// As the agent's own account, with its declared roles, whoever asked: what it reads and writes is what its roles
    /// allow.
    /// </summary>
    Service,

    /// <summary>
    /// For one person at a time, the speaker: whoever wrote the turn it serves (<see cref="AgentRun.Speaker"/>). Each
    /// turn serves the inputs of one person, in the order they came, and the speaker changes only between turns. Every
    /// call acts as the speaker with all their roles, checked on every call, so a change of the person's rights
    /// applies to the next one; a speaker who left the workspace has that call refused (403 <c>speaker_left</c>), and a
    /// call of a turn that has ended is 409 <c>turn_ended</c>. A run started from it acts for the same person. What it
    /// writes is the person's, made via the agent: history entries name the person and the agent
    /// (<c>HistoryRow.Via</c>), and the plugin's handlers see the person as the caller
    /// (<see cref="CallerKind.Delegated"/>) with the agents the call came through in <see cref="Caller.Actors"/>.
    /// An agent that declares it declares its scopes.
    /// </summary>
    Delegated,
}

/// <summary>What a connection connects to.</summary>
public enum ConnectionKind
{
    /// <summary>A language model provider, for the plugin's agents (and its dependents').</summary>
    Llm,
    /// <summary>Speech recognition, for the workspace's dictation.</summary>
    Stt,
    /// <summary>A basemap provider, for the plugin's maps (and its dependents').</summary>
    Maps,
    /// <summary>An outside API the plugin's code (<c>ctx.Connection(name)</c>) and its agents call.</summary>
    Api,
}

/// <summary>
/// A connection the plugin declares: installing the plugin creates it, not set up, in the
/// workspace, and an owner or admin fills it in (provider, key, models; for an <c>api</c> one its URL, token, secret
/// headers or OAuth 2.0 sign-in). An agent names an <c>llm</c> one (<c>AgentOptions.Connection</c>), an <c>stt</c> one
/// serves the workspace's dictation, a map names a <c>maps</c> one (<c>Viz.Geo.Map().Connection(..)</c>), and the
/// plugin's code and its agents read an <c>api</c> one's credentials (<c>ctx.Connection(name)</c>) when they hold one of
/// its roles (<see cref="Roles"/>):
/// <code>
/// .Connection(Connection.Llm("anthropic").Title("Shared Anthropic"))
/// .Connection(Connection.Api("github").Title("GitHub").BaseUrl("https://api.github.com")
///     .OAuth(OAuth.DeviceCode().Scopes("repo")).Roles(Release, Role.WorkspaceAdmin))
/// </code>
/// </summary>
public sealed class Connection
{
    private Connection(string name, ConnectionKind kind) { Name = name; Kind = kind; }

    internal string Name { get; }
    internal ConnectionKind Kind { get; }
    internal string TitleText { get; private set; } = "";
    internal string Description { get; private set; } = "";
    internal string BaseUrlText { get; private set; } = "";
    internal OAuth? OAuthValue { get; private set; }
    internal List<string> RoleList { get; } = [];

    /// <summary>A language model provider for agents, named <paramref name="name"/> (snake_case).</summary>
    public static Connection Llm(string name) => new(name, ConnectionKind.Llm);

    /// <summary>Speech recognition for dictation, named <paramref name="name"/> (snake_case).</summary>
    public static Connection Stt(string name) => new(name, ConnectionKind.Stt);

    /// <summary>A basemap provider for maps, named <paramref name="name"/> (snake_case): a map
    /// (<c>Viz.Geo.Map().Connection(..)</c>) names it. Not set up, it draws OpenStreetMap; an owner or admin may choose
    /// another provider and give its key.</summary>
    public static Connection Maps(string name) => new(name, ConnectionKind.Maps);

    /// <summary>
    /// An outside API the plugin's code and its agents call with the credentials an owner or admin sets up, named
    /// <paramref name="name"/> (snake_case). It names the roles that may use it (<see cref="Roles"/>).
    /// </summary>
    public static Connection Api(string name) => new(name, ConnectionKind.Api);

    /// <summary>
    /// <c>api</c> (required): who may read its credentials, a role of this plugin or a workspace role
    /// (<c>Role.WorkspaceAdmin</c>; at most 32, each once). <c>ctx.Connection(name)</c> answers a caller holding one of
    /// them (code with no caller always) and refuses anyone else with <c>missing_role</c>; an agent reaches it when its
    /// own roles include one. Only a new version of the plugin changes the list; whoever installs it sees the list.
    /// Other kinds take no roles: the platform itself uses them.
    /// </summary>
    public Connection Roles(params Role[] roles)
    {
        RoleList.AddRange(roles.Select(r => r.Name));
        return this;
    }

    /// <summary>
    /// <c>api</c>: the API's URL (<c>https://api.github.com</c>), when the plugin knows it: an http(s) URL without a
    /// query. An owner or admin may change it; <c>ctx.Connection(name)</c> gives the one in effect.
    /// </summary>
    public Connection BaseUrl(string url)
    {
        BaseUrlText = url;
        return this;
    }

    /// <summary>
    /// <c>api</c>: the API signs in with OAuth 2.0: what the plugin's calls need, the grant, the scopes and the
    /// audience, defaults an owner or admin may change. The provider (where it is: a discovery URL, an issuer or the
    /// endpoints) and the client (its id and secret) are set up by the workspace's owner or admin; the platform signs
    /// in, keeps the tokens and refreshes them.
    /// </summary>
    public Connection OAuth(OAuth oauth)
    {
        OAuthValue = oauth;
        return this;
    }

    /// <summary>Its display name (at most 80 characters).</summary>
    public Connection Title(string title)
    {
        TitleText = title;
        return this;
    }

    /// <summary>What it is for, in a sentence (at most 500 characters).</summary>
    public Connection Describe(string text)
    {
        Description = text;
        return this;
    }
}

/// <summary>
/// The OAuth 2.0 an <c>api</c> connection signs in with (<c>Connection.OAuth</c>): what the plugin's calls need, the
/// grant, the scopes and the audience: <c>OAuth.AuthorizationCode().Scopes("read:jira-work").Audience("api.atlassian.com")</c>.
/// The provider itself, where it is and the client, is set up by the workspace's owner or admin on the connection.
/// </summary>
public sealed class OAuth
{
    private OAuth(string grant) { Grant = grant; }

    internal string Grant { get; }
    internal List<string> ScopeList { get; } = [];
    internal string AudienceText { get; private set; } = "";

    /// <summary>A person signs in in the browser (authorization code with PKCE).</summary>
    public static OAuth AuthorizationCode() => new("authorization_code");

    /// <summary>A person signs in on another device with a short code (the device authorization grant).</summary>
    public static OAuth DeviceCode() => new("device_code");

    /// <summary>No person signs in: the workspace's client gets its own tokens (client credentials).</summary>
    public static OAuth ClientCredentials() => new("client_credentials");

    /// <summary>The scopes asked for, each once (at most 32).</summary>
    public OAuth Scopes(params string[] scopes)
    {
        ScopeList.AddRange(scopes);
        return this;
    }

    /// <summary>The <c>audience</c> sent with the token requests, for providers that take one.</summary>
    public OAuth Audience(string audience)
    {
        AudienceText = audience;
        return this;
    }
}

/// <summary>The options of an agent, set in <c>Plugin.Agent(name, a =&gt; …)</c>.</summary>
public sealed class AgentOptions
{
    internal AgentOptions(string name) { Name = name; }

    internal string Name { get; }
    internal List<string> RoleList { get; } = [];
    internal List<string> WorkspaceList { get; } = [];
    internal string ConnectionName { get; private set; } = "";
    internal bool HasSshKey { get; private set; }
    internal bool IsAdmin { get; private set; }
    internal List<string> CallerList { get; } = [];
    internal List<AgentMode> ModeList { get; } = [];
    internal List<string> ScopeList { get; } = [];
    internal List<string> CallScopeList { get; } = [];
    internal string TitleText { get; private set; } = "";
    internal string Description { get; private set; } = "";
    internal string IconName { get; private set; } = "";
    internal AgentEngine? EngineValue { get; private set; }
    internal string ModelName { get; private set; } = "";
    internal bool IsSession { get; private set; }
    internal TimeSpan? TimeoutValue { get; private set; }
    internal List<string> SkillList { get; } = [];
    internal string TopicName { get; private set; } = "";

    /// <summary>The plugin's roles the agent holds.</summary>
    public AgentOptions Roles(params Role[] roles)
    {
        RoleList.AddRange(roles.Select(r => r.Name));
        return this;
    }

    /// <summary>
    /// The workspace permissions the agent asks for (<c>"plugins.install"</c>): with one, the agent does the
    /// workspace operations that take it as a workspace admin would. Whoever installs the plugin sees the list.
    /// </summary>
    public AgentOptions Workspace(params string[] permissions)
    {
        WorkspaceList.AddRange(permissions);
        return this;
    }

    /// <summary>
    /// The <c>llm</c> connection its runs use: a connection of this plugin by its name (<c>"research"</c>), or
    /// <c>&lt;dependency&gt;.&lt;name&gt;</c> (<c>"ai.anthropic"</c>). An owner or admin may choose another one of the
    /// plugin or its dependencies in the agent's settings. Whoever installs the plugin sees it.
    /// </summary>
    public AgentOptions Connection(string connection)
    {
        ConnectionName = connection;
        return this;
    }

    /// <summary>
    /// Who may start the agent and write to its runs, on every path (the web client, the CLI, <c>ctx.Agents</c>, A2A,
    /// another agent bringing it into its group or writing to it): a role of this plugin or a workspace role
    /// (<c>Role.WorkspaceMember</c>; at most 32, each once). Without any, nobody may (the plugin's own code with no
    /// caller may still start it). Owners and admins are not exempt: name <c>Role.WorkspaceAdmin</c> to let them in.
    /// For a call made by another agent's run the caller is that run's person now: in service mode the agent's
    /// account, in delegated mode the current speaker. The pickers show a person only the agents they may start; a
    /// caller who holds none of the roles is refused (403 <c>missing_role</c>).
    /// </summary>
    public AgentOptions Callers(params Role[] roles)
    {
        CallerList.AddRange(roles.Select(r => r.Name));
        return this;
    }

    /// <summary>
    /// How its runs may act: <see cref="AgentMode.Service"/>, <see cref="AgentMode.Delegated"/> or both, each once
    /// (none declared: service only). Whoever installs the plugin sees how the agent acts.
    /// <para>
    /// A run is started in one of the declared modes (<see cref="AgentRunOptions.Mode"/>; a start naming another is 400
    /// <c>mode_not_declared</c>); a start that names none is service mode when the agent declares it, else delegated
    /// mode. A person starting an agent that declares delegated mode (the web client, the CLI, A2A) gets delegated
    /// mode; a service account gets service mode. A run started while serving a call of a delegated run acts for that
    /// run's person: in delegated mode when the agent declares it, else as itself, when that person holds one of its
    /// callers.
    /// </para>
    /// <para>
    /// An agent that declares <see cref="AgentMode.Delegated"/> declares its <see cref="Scopes"/>, calls the workspace
    /// only from its own live runs, and does workspace operations only through its plugin's code
    /// (<c>ctx.Workspace</c>), never directly.
    /// </para>
    /// </summary>
    public AgentOptions Modes(params AgentMode[] modes)
    {
        ModeList.AddRange(modes);
        return this;
    }

    /// <summary>
    /// The scopes of this plugin that narrow what its runs may do, in both modes (<c>.Scopes(Scope.Read, Propose)</c>):
    /// a call of a run carries only the scopes both the agent and the run's caller hold, so an endpoint, a masked
    /// column or a guarded change that needs a scope the run lacks is refused (403 <c>missing_scope</c>) or not
    /// shown. A scope never grants anything by itself. None declared (with <see cref="DependencyScopes"/>): no
    /// narrowing beyond what the agent's account reaches, allowed only for an agent that acts in service mode only.
    /// At most 32 with the dependencies' ones, each once. Whoever installs the plugin sees them.
    /// </summary>
    public AgentOptions Scopes(params Scope[] scopes)
    {
        ScopeList.AddRange(scopes.Select(s => s.Name));
        return this;
    }

    /// <summary>
    /// Scopes of a dependency the agent's runs keep (<c>.DependencyScopes("crm", "read")</c>, described as
    /// <c>crm:read</c>): a call of a run into that dependency carries only these of its scopes. The dependency is
    /// declared with <c>Plugin.DependsOn(..)</c>; its scopes are checked against its contract in <c>celobus.lock</c>.
    /// </summary>
    public AgentOptions DependencyScopes(string dependency, params string[] scopes)
    {
        ScopeList.AddRange(scopes.Select(s => $"{dependency}:{s}"));
        return this;
    }

    /// <summary>
    /// The scopes of this plugin a caller must carry to start the agent or write to its runs
    /// (<c>.CallScopes(Setup)</c>): a person carries every scope, another agent's run only its own. A caller without
    /// one is refused (403 <c>missing_scope</c>). None: no scope is needed.
    /// </summary>
    public AgentOptions CallScopes(params Scope[] scopes)
    {
        CallScopeList.AddRange(scopes.Select(s => s.Name));
        return this;
    }

    /// <summary>
    /// The agent has an SSH key of its own (ed25519, one per workspace), in <c>~/.ssh</c> of its runs: its public key is
    /// shown in the workspace's settings, to add to the agent's account at GitHub or GitLab.
    /// </summary>
    public AgentOptions SshKey()
    {
        HasSshKey = true;
        return this;
    }

    /// <summary>
    /// The agent's service account asks for base role admin instead of member: it does whatever a workspace admin
    /// does, not only the operations of its <see cref="Workspace"/> permissions. Only an owner installs or upgrades to
    /// a version that asks for it, and whoever installs the plugin sees it; an owner may still change the account's
    /// role. Never owner.
    /// </summary>
    public AgentOptions Admin()
    {
        IsAdmin = true;
        return this;
    }

    /// <summary>The agent's display name.</summary>
    public AgentOptions Title(string title)
    {
        TitleText = title;
        return this;
    }

    /// <summary>What the agent is for, in a sentence.</summary>
    public AgentOptions Describe(string text)
    {
        Description = text;
        return this;
    }

    /// <summary>
    /// The agent's own glyph, a lucide icon's name (<c>"rocket"</c>, <c>"git-pull-request"</c>): the client draws it over
    /// its engine's mark wherever the agent is shown, so two agents on one engine are told apart.
    /// </summary>
    public AgentOptions Icon(string icon)
    {
        IconName = icon;
        return this;
    }

    /// <summary>
    /// The engine of its runs, unless whoever starts one names another (default: the one its connection's protocol
    /// picks: Claude Code for <c>anthropic</c>, Codex for <c>openai_responses</c>, Pi for <c>openai_chat</c>).
    /// </summary>
    public AgentOptions Engine(AgentEngine engine)
    {
        EngineValue = engine;
        return this;
    }

    /// <summary>
    /// The model of its runs when its connection lists it, unless whoever starts a run or the workspace's settings name
    /// another (default: the connection's default model).
    /// </summary>
    public AgentOptions Model(string model)
    {
        ModelName = model;
        return this;
    }

    /// <summary>Its runs are sessions: they wait for follow-up messages after every turn.</summary>
    public AgentOptions Session()
    {
        IsSession = true;
        return this;
    }

    /// <summary>The longest a run takes, in whole seconds from a minute to six hours (default: 30 minutes).</summary>
    public AgentOptions Timeout(TimeSpan timeout)
    {
        TimeoutValue = timeout;
        return this;
    }

    /// <summary>The shared skills of the plugin (<c>skills/&lt;name&gt;/</c>) the agent has besides its own.</summary>
    public AgentOptions Skills(params string[] skills)
    {
        SkillList.AddRange(skills);
        return this;
    }

    /// <summary>
    /// A topic of the plugin (declared with <c>Plugin.Topic</c>) the platform invalidates, for every key, whenever a run
    /// of the agent changes: its status, a new event, the text being written. Screens that follow it re-read the run
    /// through the plugin's endpoints (<c>ctx.Agents.Get</c>, <c>ctx.Agents.Events</c>).
    /// </summary>
    public AgentOptions Topic<TKey>(Ui.Topic<TKey> topic) where TKey : class
    {
        TopicName = topic.Name;
        return this;
    }
}

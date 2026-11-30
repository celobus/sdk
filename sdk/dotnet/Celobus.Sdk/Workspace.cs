// Workspace operations from a plugin's code: what the
// workspace API does — invite people, change groups, grant roles — done as the caller of the request, never as the
// plugin. The plugin declares each operation it does (`Plugin.WorkspaceOperations`), whoever installs it sees the list,
// and the caller's own workspace permissions apply; the audit log names the caller, the plugin and, from an agent's
// run, the chain of agents it came through.
//
//   Plugin.Create("crm").WorkspaceOperations("groups_add_member", "invitations_create")
//   await ctx.Workspace.Groups.AddMember(sales, user);
//   var sent = await ctx.Workspace.Invitations.Create(["anna@example.com"], "member", grants: ["crm.manager"]);
//   var reply = await ctx.Workspace.Call("groups_list", new JsonObject());
using System.Text.Json;
using System.Text.Json.Nodes;
using Celobus.V1;

namespace Celobus.Sdk;

/// <summary>The answer of a workspace operation: its HTTP status (2xx) and its body, a JSON value.</summary>
public sealed record WorkspaceReply(int Status, JsonNode? Body);

/// <summary>An invitation <see cref="WorkspaceInvitations.Create"/> made: it is mailed and expires after 30 days.</summary>
/// <param name="Id">The invitation's id (what <see cref="WorkspaceInvitations.Revoke"/> takes).</param>
/// <param name="Email">The address invited.</param>
/// <param name="Role">The base role the person gets: <c>member</c> or <c>admin</c>.</param>
/// <param name="ExpiresAt">When it expires.</param>
public sealed record Invitation(string Id, string Email, string Role, DateTimeOffset ExpiresAt);

/// <summary>An address <see cref="WorkspaceInvitations.Create"/> did not invite, and why.</summary>
/// <param name="Email">The address as given.</param>
/// <param name="Reason"><c>invalid</c> (not an address), <c>member</c> (already a member), <c>invited</c> (already invited).</param>
public sealed record SkippedInvitation(string Email, string Reason);

/// <summary>What <see cref="WorkspaceInvitations.Create"/> did: the invitations made and the addresses skipped.</summary>
public sealed record InvitationsCreated(IReadOnlyList<Invitation> Invited, IReadOnlyList<SkippedInvitation> Skipped);

/// <summary>
/// Workspace operations as the caller of the request (<c>ctx.Workspace</c>). Each operation must be one the plugin
/// declares (<c>Plugin.WorkspaceOperations</c>; 403 <c>forbidden</c> otherwise) and is done with the caller's workspace
/// permissions: the operation's own refusals come back as a <see cref="PluginError"/> with its status and code (403
/// <c>forbidden</c> when the caller may not do it). Only in a request of a caller: a job's run, a schedule or
/// <c>ctx.AsSystem(..)</c> is 403 <c>forbidden</c>. From an agent's delegated run the operation is the person's the run
/// acts for (the speaker), by their base role and permissions; the agent's own permissions add nothing. A repeated idempotency key answers the
/// first result for 24 hours (by default the key is the request and the call's place in it). 503 <c>unavailable</c>:
/// the outcome is unknown, call again with the same key to learn it.
/// </summary>
public readonly struct Workspace
{
    private readonly Ctx _ctx;

    internal Workspace(Ctx ctx) { _ctx = ctx; }

    /// <summary>Invitations to the workspace: <c>invitations_create</c>, <c>invitations_revoke</c>.</summary>
    public WorkspaceInvitations Invitations => new(this);

    /// <summary>
    /// The workspace's groups: <c>groups_create</c>, <c>groups_rename</c>, <c>groups_delete</c>,
    /// <c>groups_add_member</c>, <c>groups_remove_member</c> (<c>ctx.Groups</c> reads them).
    /// </summary>
    public WorkspaceGroups Groups => new(this);

    /// <summary>The grants of plugin roles: <c>access_grant</c>, <c>access_revoke</c>.</summary>
    public WorkspaceAccess Access => new(this);

    /// <summary>
    /// Does the workspace operation <paramref name="operation"/> (<c>groups_add_member</c>, <c>invitations_create</c>,
    /// <c>access_grant</c>, …) with <paramref name="input"/>, a JSON object of its path placeholders and its body's
    /// fields as the workspace API takes them (<c>{"group": "…", "user": "…"}</c>), and answers its status and body. A
    /// status other than 2xx is thrown as a <see cref="PluginError"/> with the operation's code, message and details.
    /// <paramref name="idempotencyKey"/>: a key of the plugin's own; a repeated key answers the first result for 24
    /// hours (null: this request and the call's place in it).
    /// </summary>
    public async Task<WorkspaceReply> Call(string operation, JsonNode? input, string? idempotencyKey = null)
    {
        if (input is not null and not JsonObject) throw PluginError.Invalid($"the input of {operation} is a JSON object");
        // a system context has no caller to act as: never sent
        if (_ctx.System.Length > 0)
            throw PluginError.Forbidden($"{operation}: a workspace operation is done as the request's caller, never in a system context");
        var call = new WorkspaceCall
        {
            Operation = operation,
            InputJson = input?.ToJsonString() ?? "{}",
            IdempotencyKey = idempotencyKey ?? "",
            RequestId = _ctx.Request.Id,
        };
        var r = await _ctx.RawSyscall(new Syscall { WorkspaceCall = call });
        if (!string.IsNullOrEmpty(r.Error))
        {
            // an `unavailable` refusal comes as `unavailable: <why>`: keep the why
            const string unavailable = "unavailable: ";
            throw r.Error.StartsWith(unavailable, StringComparison.Ordinal)
                ? PluginError.Unavailable(r.Error[unavailable.Length..])
                : Ctx.SyscallFailed(r.Error, r.ErrorDetails);
        }
        var result = r.WorkspaceCall ?? throw PluginError.Unavailable("platform: unexpected syscall result");
        var status = (int)result.Status;
        var body = System.Text.Encoding.UTF8.GetBytes(result.BodyJson);
        if (status is >= 200 and < 300)
        {
            JsonNode? json;
            try { json = result.BodyJson.Length > 0 ? JsonNode.Parse(result.BodyJson) : null; }
            catch (JsonException) { throw PluginError.Unavailable($"platform: {operation} answered a body that is not JSON"); }
            return new WorkspaceReply(status, json);
        }
        throw PluginError.FromBody(status, body)
              ?? new PluginError(status, status >= 500 ? "unavailable" : "invalid", $"{operation} answered {status}");
    }

    /// <summary><see cref="Call"/> with an input built from fields; answers the body as an object (empty without one).</summary>
    internal async Task<JsonObject> Do(string operation, JsonObject input) =>
        (await Call(operation, input)).Body as JsonObject ?? [];

    /// <summary>A plugin role as the workspace names it: <c>&lt;plugin&gt;.&lt;role&gt;</c>; a bare name is this plugin's.</summary>
    internal string RoleName(Role role) => RoleName(role.Name);

    /// <summary>A plugin role's name as the workspace names it: <c>&lt;plugin&gt;.&lt;role&gt;</c>; a bare name is this plugin's.</summary>
    internal string RoleName(string role) => role.Contains('.') ? role : $"{_ctx.Plugin.Id}.{role}";
}

/// <summary>Invitations to the workspace, as the caller of the request (<c>ctx.Workspace.Invitations</c>).</summary>
public readonly struct WorkspaceInvitations
{
    private readonly Workspace _ws;

    internal WorkspaceInvitations(Workspace ws) { _ws = ws; }

    /// <summary>
    /// <c>invitations_create</c>: invites people by email, 1 to 20 addresses per call; each invitation is mailed,
    /// reserves a seat and expires after 30 days. <paramref name="role"/> is the base role they get, <c>member</c> or
    /// <c>admin</c> (<c>Role.WorkspaceMember.Name</c> and <c>Role.WorkspaceAdmin.Name</c> are taken too; only an owner
    /// invites admins; nobody is invited as owner); <paramref name="grants"/> the plugin roles they get on accepting,
    /// another plugin's as <c>&lt;plugin&gt;.&lt;role&gt;</c> (<c>crm.manager</c>), this plugin's by its name too; <paramref name="groups"/>
    /// the groups they join on accepting. Answers the invitations made and the addresses skipped (invalid, already
    /// members or already invited). Needs the caller's permission <c>invitations.write</c>.
    /// </summary>
    public async Task<InvitationsCreated> Create(IReadOnlyList<string> emails, string role,
        IReadOnlyList<string>? grants = null, IReadOnlyList<Id<Platform.Group>>? groups = null)
    {
        var input = new JsonObject
        {
            ["emails"] = new JsonArray([.. emails.Select(e => (JsonNode)e)]),
            ["role"] = role.StartsWith("workspace.", StringComparison.Ordinal) ? role["workspace.".Length..] : role,
        };
        // left out when not given: the operation takes no nulls
        var ws = _ws;
        if (grants is { Count: > 0 }) input["grants"] = new JsonArray([.. grants.Select(g => (JsonNode)ws.RoleName(g))]);
        if (groups is { Count: > 0 }) input["groups"] = new JsonArray([.. groups.Select(g => (JsonNode)g.Value)]);
        var body = await _ws.Do("invitations_create", input);
        static string S(JsonNode? o, string k) => o?[k] is JsonValue v && v.TryGetValue<string>(out var s) ? s : "";
        var invited = (body["invited"] as JsonArray ?? []).Select(i => new Invitation(
            S(i, "id"), S(i, "email"), S(i, "role"),
            DateTimeOffset.TryParse(S(i, "expires_at"), System.Globalization.CultureInfo.InvariantCulture,
                System.Globalization.DateTimeStyles.RoundtripKind, out var at) ? at : default)).ToList();
        var skipped = (body["skipped"] as JsonArray ?? []).Select(i => new SkippedInvitation(S(i, "email"), S(i, "reason"))).ToList();
        return new InvitationsCreated(invited, skipped);
    }

    /// <summary>
    /// <c>invitations_revoke</c>: revokes a pending invitation (<see cref="Invitation.Id"/>): it can no longer be
    /// accepted and its seat is free again. Needs the caller's permission <c>invitations.write</c>.
    /// </summary>
    public Task Revoke(string invitationId) => _ws.Do("invitations_revoke", new JsonObject { ["invitation"] = invitationId });
}

/// <summary>The workspace's groups, changed as the caller of the request (<c>ctx.Workspace.Groups</c>).</summary>
public readonly struct WorkspaceGroups
{
    private readonly Workspace _ws;

    internal WorkspaceGroups(Workspace ws) { _ws = ws; }

    /// <summary>
    /// <c>groups_create</c>: creates an empty group named <paramref name="name"/> (1 to 80 characters, once per
    /// workspace: 409 <c>taken</c>; at most 200 groups) and answers it. Needs the caller's permission
    /// <c>groups.write</c>.
    /// </summary>
    public async Task<GroupInfo> Create(string name)
    {
        var body = await _ws.Do("groups_create", new JsonObject { ["name"] = name });
        var id = body["id"] is JsonValue v && v.TryGetValue<string>(out var s) && s.Length > 0
            ? s : throw PluginError.Unavailable("platform: groups_create answered no id");
        return new GroupInfo
        {
            Id = new Id<Platform.Group>(id),
            Name = body["name"] is JsonValue n && n.TryGetValue<string>(out var named) ? named : name,
        };
    }

    /// <summary>
    /// <c>groups_rename</c>: gives a group a new name; its members and the roles granted to it stay. Needs the caller's
    /// permission <c>groups.write</c>.
    /// </summary>
    public Task Rename(Id<Platform.Group> group, string name) =>
        _ws.Do("groups_rename", new JsonObject { ["group"] = group.Value, ["name"] = name });

    /// <summary>
    /// <c>groups_delete</c>: deletes a group and the roles granted to it, so its members lose the access they had only
    /// through it. Needs the caller's permission <c>groups.write</c>.
    /// </summary>
    public Task Delete(Id<Platform.Group> group) => _ws.Do("groups_delete", new JsonObject { ["group"] = group.Value });

    /// <summary>
    /// <c>groups_add_member</c>: puts an active member into a group, which gives them the roles granted to it; one who
    /// is in it already changes nothing. Needs the caller's permission <c>groups.write</c>.
    /// </summary>
    public Task AddMember(Id<Platform.Group> group, Id<Platform.User> user) =>
        _ws.Do("groups_add_member", new JsonObject { ["group"] = group.Value, ["user"] = user.Value });

    /// <summary>
    /// <c>groups_remove_member</c>: takes a member out of a group; they lose the roles they had only through it and
    /// stay a member of the workspace. Needs the caller's permission <c>groups.write</c>.
    /// </summary>
    public Task RemoveMember(Id<Platform.Group> group, Id<Platform.User> user) =>
        _ws.Do("groups_remove_member", new JsonObject { ["group"] = group.Value, ["user"] = user.Value });
}

/// <summary>The grants of plugin roles, changed as the caller of the request (<c>ctx.Workspace.Access</c>).</summary>
public readonly struct WorkspaceAccess
{
    private readonly Workspace _ws;

    internal WorkspaceAccess(Workspace ws) { _ws = ws; }

    /// <summary>
    /// <c>access_grant</c>: grants a plugin role to a member: a role of this plugin, or another's by its full name
    /// (<c>new Role("crm.manager")</c>). Granting what is granted changes nothing; the <c>workspace.*</c> roles come from
    /// the base role and cannot be granted. Needs the caller's permission <c>access.write</c>.
    /// </summary>
    public Task Grant(Id<Platform.User> user, Role role) => Change("access_grant", "member", user.Value, role);

    /// <summary><c>access_grant</c> to a group: every member of the group holds the role.</summary>
    public Task Grant(Id<Platform.Group> group, Role role) => Change("access_grant", "group", group.Value, role);

    /// <summary>
    /// <c>access_revoke</c>: removes the grant of a plugin role from a member. Only that grant: one who holds the role
    /// through a group or as the plugin's default keeps it. Needs the caller's permission <c>access.write</c>.
    /// </summary>
    public Task Revoke(Id<Platform.User> user, Role role) => Change("access_revoke", "member", user.Value, role);

    /// <summary><c>access_revoke</c> of a group's grant.</summary>
    public Task Revoke(Id<Platform.Group> group, Role role) => Change("access_revoke", "group", group.Value, role);

    private Task Change(string operation, string kind, string id, Role role) => _ws.Do(operation, new JsonObject
    {
        ["role"] = _ws.RoleName(role),
        ["subject"] = new JsonObject { ["kind"] = kind, ["id"] = id },
    });
}

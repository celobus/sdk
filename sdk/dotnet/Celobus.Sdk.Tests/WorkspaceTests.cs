using System.Text.Json.Nodes;
using Celobus.V1;
using Microsoft.Extensions.Logging.Abstractions;

namespace Celobus.Sdk.Tests;

/// <summary><c>ctx.Workspace</c>: workspace operations as the caller of the request, against syscalls answered in memory.</summary>
public class WorkspaceTests
{
    private static Ctx Context(FakeSyscalls syscalls) => new(
        syscalls, new PluginInfo("crm", "1.0.0"),
        new RequestInfo(77, "Invite", DateTimeOffset.UtcNow.AddSeconds(30), null),
        new Caller("crm", new Principal { UserId = "u-1", Kind = Principal.Types.Kind.Person }), NullLogger.Instance,
        CancellationToken.None);

    private static FakeSyscalls Answering(uint status, string body) =>
        new(_ => new SyscallResult { WorkspaceCall = new WorkspaceCallResult { Status = status, BodyJson = body } });

    private static (string Operation, JsonNode Input) Sent(FakeSyscalls s, int i) =>
        (s.Calls[i].WorkspaceCall.Operation, JsonNode.Parse(s.Calls[i].WorkspaceCall.InputJson)!);

    [Fact]
    public async Task InvitesPeopleAsTheCaller()
    {
        var syscalls = Answering(200, """
            {"invited":[{"id":"inv-1","email":"anna@example.com","role":"member","expires_at":"2026-12-29T10:00:00Z"}],
             "skipped":[{"email":"sarah@example.com","reason":"member"}]}
            """);
        var ws = Context(syscalls).Workspace;
        var sales = new Id<Platform.Group>("g-1");
        var sent = await ws.Invitations.Create(["anna@example.com", "sarah@example.com"], "member", ["crm.manager"], [sales]);
        Assert.Equal([new Invitation("inv-1", "anna@example.com", "member", DateTimeOffset.Parse("2026-12-29T10:00:00Z"))], sent.Invited);
        Assert.Equal([new SkippedInvitation("sarah@example.com", "member")], sent.Skipped);
        var (op, input) = Sent(syscalls, 0);
        Assert.Equal("invitations_create", op);
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            {"emails":["anna@example.com","sarah@example.com"],"role":"member","grants":["crm.manager"],"groups":["g-1"]}
            """), input), input.ToJsonString());
        var call = syscalls.Calls[0].WorkspaceCall;
        Assert.Equal((77ul, ""), (call.RequestId, call.IdempotencyKey));

        // grants and groups not given: left out
        await ws.Invitations.Create(["anna@example.com"], "admin");
        Assert.Equal("""{"emails":["anna@example.com"],"role":"admin"}""", Sent(syscalls, 1).Input.ToJsonString());
        // the base role by the platform's role, a grant of this plugin by its name
        await ws.Invitations.Create(["anna@example.com"], Role.WorkspaceMember.Name, ["manager"]);
        Assert.Equal("""{"emails":["anna@example.com"],"role":"member","grants":["crm.manager"]}""", Sent(syscalls, 2).Input.ToJsonString());
        await ws.Invitations.Revoke("inv-1");
        Assert.Equal(("invitations_revoke", """{"invitation":"inv-1"}"""), (Sent(syscalls, 3).Operation, Sent(syscalls, 3).Input.ToJsonString()));
    }

    [Fact]
    public async Task ChangesGroupsAndGrants()
    {
        var syscalls = Answering(200, """{"id":"g-7","name":"Sales","members":[]}""");
        var ws = Context(syscalls).Workspace;
        var group = await ws.Groups.Create("Sales");
        Assert.Equal((new Id<Platform.Group>("g-7"), "Sales"), (group.Id, group.Name));
        var user = new Id<Platform.User>("u-2");
        await ws.Groups.Rename(group.Id, "Sales EU");
        await ws.Groups.AddMember(group.Id, user);
        await ws.Groups.RemoveMember(group.Id, user);
        await ws.Groups.Delete(group.Id);
        // a role of this plugin by its name, another's by its full name
        await ws.Access.Grant(user, new Role("manager"));
        await ws.Access.Grant(group.Id, new Role("chat.reader"));
        await ws.Access.Revoke(user, new Role("manager"));
        await ws.Access.Revoke(group.Id, new Role("chat.reader"));
        string[] expected =
        [
            """groups_create {"name":"Sales"}""",
            """groups_rename {"group":"g-7","name":"Sales EU"}""",
            """groups_add_member {"group":"g-7","user":"u-2"}""",
            """groups_remove_member {"group":"g-7","user":"u-2"}""",
            """groups_delete {"group":"g-7"}""",
            """access_grant {"role":"crm.manager","subject":{"kind":"member","id":"u-2"}}""",
            """access_grant {"role":"chat.reader","subject":{"kind":"group","id":"g-7"}}""",
            """access_revoke {"role":"crm.manager","subject":{"kind":"member","id":"u-2"}}""",
            """access_revoke {"role":"chat.reader","subject":{"kind":"group","id":"g-7"}}""",
        ];
        Assert.Equal(expected, syscalls.Calls.Select((_, i) => $"{Sent(syscalls, i).Operation} {Sent(syscalls, i).Input.ToJsonString()}"));
    }

    [Fact]
    public async Task AnyDeclaredOperationIsCalledByName()
    {
        var syscalls = Answering(200, """[{"id":"g-1","name":"Sales","members":["u-1"]}]""");
        var reply = await Context(syscalls).Workspace.Call("groups_list", new JsonObject(), idempotencyKey: "sync-1");
        Assert.Equal(200, reply.Status);
        Assert.Equal("Sales", (string)reply.Body![0]!["name"]!);
        Assert.Equal(("groups_list", "{}", "sync-1"), (syscalls.Calls[0].WorkspaceCall.Operation, syscalls.Calls[0].WorkspaceCall.InputJson, syscalls.Calls[0].WorkspaceCall.IdempotencyKey));
        // no body
        var empty = await Context(Answering(204, "")).Workspace.Call("groups_delete", new JsonObject { ["group"] = "g-1" });
        Assert.Equal((204, null), (empty.Status, empty.Body));
    }

    [Fact]
    public async Task TheOperationsRefusalsKeepTheirStatusCodeAndDetails()
    {
        var ws = Context(Answering(409, """{"code":"taken","message":"a group named Sales exists","details":{"name":"Sales"}}""")).Workspace;
        var e = await Assert.ThrowsAsync<PluginError>(() => ws.Groups.Create("Sales"));
        Assert.Equal((409, "taken", "a group named Sales exists", "Sales"), (e.Status, e.Code, e.Message, (string?)e.Details!["name"]));

        e = await Assert.ThrowsAsync<PluginError>(() => Context(Answering(403, """{"code":"forbidden","message":"admins only","details":{"reason":"role"}}""")).Workspace.Groups.Delete(new Id<Platform.Group>("g-1")));
        Assert.Equal((403, "forbidden"), (e.Status, e.Code));

        // a body that is not an error of the workspace API
        e = await Assert.ThrowsAsync<PluginError>(() => Context(Answering(502, "bad gateway")).Workspace.Call("groups_list", null));
        Assert.Equal((502, "unavailable"), (e.Status, e.Code));

        // an input that is not an object: never sent
        var none = new FakeSyscalls(_ => new SyscallResult());
        e = await Assert.ThrowsAsync<PluginError>(() => Context(none).Workspace.Call("groups_list", new JsonArray()));
        Assert.Equal((400, "invalid"), (e.Status, e.Code));
        Assert.Empty(none.Calls);
    }

    [Fact]
    public async Task ASystemContextIsRefusedBeforeAnythingIsSent()
    {
        var syscalls = Answering(200, "{}");
        var system = Context(syscalls).AsSystem("nightly sync");
        var e = await Assert.ThrowsAsync<PluginError>(() => system.Workspace.Groups.AddMember(new Id<Platform.Group>("g-1"), new Id<Platform.User>("u-2")));
        Assert.Equal((403, "forbidden"), (e.Status, e.Code));
        e = await Assert.ThrowsAsync<PluginError>(() => system.Workspace.Call("groups_list", null));
        Assert.Equal((403, "forbidden"), (e.Status, e.Code));
        Assert.Empty(syscalls.Calls);
    }

    [Theory]
    [InlineData("forbidden: the plugin crm declares no workspace operation groups_delete", 403, "forbidden", "the plugin crm declares no workspace operation groups_delete")]
    [InlineData("forbidden: a workspace operation needs a request's caller", 403, "forbidden", "a workspace operation needs a request's caller")]
    [InlineData("unavailable: no answer in time; call again with the same key", 503, "unavailable", "no answer in time; call again with the same key")]
    public async Task ThePlatformsRefusalsKeepTheirCodes(string error, int status, string code, string message)
    {
        var ws = Context(new FakeSyscalls(_ => new SyscallResult { Error = error })).Workspace;
        var e = await Assert.ThrowsAsync<PluginError>(() => ws.Groups.Delete(new Id<Platform.Group>("g-1")));
        Assert.Equal((status, code, message), (e.Status, e.Code, e.Message));
    }

    [Fact]
    public async Task UnderTheTestContextAWorkspaceCallAnswersUnavailable()
    {
        var ctx = Ctx.Test("crm", "1.0.0").WithCaller(Caller.TestUser("u1"));
        var e = await Assert.ThrowsAsync<PluginError>(() => ctx.Workspace.Groups.AddMember(new Id<Platform.Group>("g-1"), new Id<Platform.User>("u2")));
        Assert.Equal((503, "unavailable"), (e.Status, e.Code));
        e = await Assert.ThrowsAsync<PluginError>(() => ctx.Agents.Send("run-1", "hi"));
        Assert.Equal((503, "unavailable"), (e.Status, e.Code));
    }
}

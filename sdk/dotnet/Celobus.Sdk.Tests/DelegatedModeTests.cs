using System.Text.Json.Nodes;
using Celobus.Sdk.Linq;
using Celobus.V1;
using Google.Protobuf;
using Microsoft.Extensions.Logging.Abstractions;

namespace Celobus.Sdk.Tests;

/// <summary>
/// Agent runs in delegated mode: the declaration of modes, scopes and call scopes, starts in delegated mode and the
/// run's speaker, a message's person, the caller of a call made through agents, the refusals, and history entries made
/// via an agent.
/// </summary>
public class DelegatedModeTests
{
    private static readonly Role Clerk = new("clerk");
    private static readonly Role External = new("external");
    private static readonly Scope Propose = new("propose");
    private static readonly Scope Setup = new("setup");

    private static Ctx Context(FakeSyscalls syscalls, Caller? caller = null) => new(
        syscalls, new PluginInfo("tests", "1.0.0"),
        new RequestInfo(77, "Ask", DateTimeOffset.UtcNow.AddSeconds(30), null),
        caller ?? new Caller("tests", null), NullLogger.Instance, CancellationToken.None);

    private static V1.AgentRun DelegatedRun(string id) => new()
    {
        Id = id, Agent = "assistant", Plugin = "tests", Engine = "claude", Status = "running",
        StartedBy = new AgentRunActor { UserId = "u-1", DisplayName = "Sarah Bennett" },
        OnBehalfOf = new AgentRunActor { UserId = "u-1", DisplayName = "Sarah Bennett" },
        Mode = V1.AgentMode.Delegated,
        Speaker = new AgentRunActor { UserId = "u-2", DisplayName = "Anna Price" },
        Turn = 3,
        Chain = { "crm.helper", "tests.assistant" },
    };

    private static Plugin Shop() => Plugin.Create("shop").Version("1.0.0").Role(Clerk)
        .Scope(Propose with { Title = "Propose changes" }).Scope(Setup with { Title = "Set the shop up" })
        .DependsOn("crm", "GetDeal");

    [Fact]
    public void AnAgentDeclaresItsModesScopesAndCallScopesAndThePluginItsWorkspaceOperations()
    {
        var d = JsonNode.Parse(Shop()
            .Agent("assistant", a => a.Roles(Clerk).Callers(Clerk).Modes(AgentMode.Service, AgentMode.Delegated)
                .Scopes(Scope.Read, Propose).DependencyScopes("crm", "read").CallScopes(Setup))
            .Agent("plain", a => a.Roles(Clerk))
            .WorkspaceOperations("groups_add_member", "invitations_create")
            .DescriptorJson())!;
        var assistant = d["agents"]![0]!;
        Assert.Equal("""["service","delegated"]""", assistant["modes"]!.ToJsonString());
        Assert.Equal("""["read","propose","crm:read"]""", assistant["scopes"]!.ToJsonString());
        Assert.Equal("""["setup"]""", assistant["call_scopes"]!.ToJsonString());
        // none declared: left out (service only, no narrowing, no call scopes); the removed keys are gone
        var plain = d["agents"]![1]!.AsObject();
        Assert.Equal(["name", "roles"], plain.Select(x => x.Key));
        Assert.Equal("""["groups_add_member","invitations_create"]""", d["workspace_operations"]!.ToJsonString());
        Assert.Null(JsonNode.Parse(Plugin.Create("shop").Version("1.0.0").DescriptorJson())!["workspace_operations"]);

        // a mode listed twice; delegated mode without scopes
        var errors = Shop().Agent("assistant", a => a.Roles(Clerk).Modes(AgentMode.Delegated, AgentMode.Delegated)).Check();
        Assert.Contains(errors, e => e.Code == "E_AGENT_MODE_UNKNOWN" && e.Path == "agents.assistant.modes[1]");
        Assert.Contains(errors, e => e.Code == "E_AGENT_SCOPES" && e.Path == "agents.assistant.scopes");
    }

    [Fact]
    public void AnAgentsScopesAreThePluginsOrADeclaredDependencys()
    {
        var errors = Shop().Agent("assistant", a => a
                .Scopes(Propose, new Scope("unknown"), Propose).DependencyScopes("billing", "read").DependencyScopes("crm", "read")
                .CallScopes(new Scope("crm:read"), new Scope("nope"), Setup))
            .Check()
            .Select(e => $"{e.Code} {e.Path}").ToList();
        Assert.Equal([
            "E_AGENT_SCOPES agents.assistant.scopes[1]",
            "E_AGENT_SCOPES agents.assistant.scopes[2]",
            "E_AGENT_SCOPES agents.assistant.scopes[3]",
            "E_AGENT_CALL_SCOPES agents.assistant.call_scopes[0]",
            "E_AGENT_CALL_SCOPES agents.assistant.call_scopes[1]",
        ], errors);
        var many = Shop().Agent("assistant", a => a.Scopes([.. Enumerable.Range(0, 33).Select(_ => Propose)])).Check();
        Assert.Contains(many, e => e.Code == "E_AGENT_SCOPES" && e.Path == "agents.assistant.scopes");
    }

    [Fact]
    public async Task ARunStartsInDelegatedModeAndNamesTheSpeakerOfItsTurn()
    {
        var syscalls = new FakeSyscalls(c => c.AgentSend is not null
            ? new SyscallResult { AgentInput = new AgentRunInput { Seq = 5 } }
            : new SyscallResult { AgentRun = DelegatedRun("run-1") });
        var agents = Context(syscalls).Agents;
        var anna = new Id<Platform.User>("u-2");

        var run = await agents.Run("assistant", "what did we sell?", new AgentRunOptions { Mode = AgentMode.Delegated, Session = true });
        Assert.Equal(V1.AgentMode.Delegated, syscalls.Calls[0].AgentRun.Mode);
        Assert.Equal(AgentMode.Delegated, run.Mode);
        Assert.Equal((new AgentActor(anna, "Anna Price"), 3), (run.Speaker, run.Turn));
        Assert.Equal(["crm.helper", "tests.assistant"], run.Chain);

        // unsaid: the agent's declaration decides
        await agents.Run("assistant", "x");
        Assert.Equal(V1.AgentMode.Unspecified, syscalls.Calls[1].AgentRun.Mode);
        await agents.Run("assistant", "x", new AgentRunOptions { Mode = AgentMode.Service });
        Assert.Equal(V1.AgentMode.Service, syscalls.Calls[2].AgentRun.Mode);

        // from a job: the person who wrote the message is named; in a request it is the caller
        Assert.Equal(5, await agents.Send("run-1", "and Anna's deals?", new AgentSendOptions { OnBehalfOf = anna }));
        var send = syscalls.Calls[3].AgentSend;
        Assert.Equal(("run-1", "u-2", 77ul), (send.RunId, send.OnBehalfOf, send.RequestId));
        await agents.Send("run-1", "thanks");
        Assert.Equal("", syscalls.Calls[4].AgentSend.OnBehalfOf);
    }

    [Fact]
    public void AServiceRunAndARunOfAnEarlierPlatformReadAsService()
    {
        var service = AgentRun.From(new V1.AgentRun(DelegatedRun("run-1")) { Mode = V1.AgentMode.Service, Speaker = null });
        Assert.Equal((AgentMode.Service, null), (service.Mode, service.Speaker));
        var plain = AgentRun.From(new V1.AgentRun { Id = "run-2", Status = "running", StartedBy = new AgentRunActor { UserId = "u-1" } });
        Assert.Equal((AgentMode.Service, null, 0), (plain.Mode, plain.Speaker, plain.Chain.Count));

        Assert.Equal(AgentMode.Delegated, RunChange.FromJson("""{"run_id":"run-1","status":"running","mode":"delegated"}"""u8).Mode);
        Assert.Equal(AgentMode.Service, RunChange.FromJson("""{"run_id":"run-1","status":"running","mode":"service"}"""u8).Mode);
        // absent, or a mode this SDK does not know: service
        Assert.Equal(AgentMode.Service, RunChange.FromJson("""{"run_id":"run-1","status":"running"}"""u8).Mode);
        Assert.Equal(AgentMode.Service, RunChange.FromJson("""{"run_id":"run-1","status":"running","mode":"later"}"""u8).Mode);
    }

    [Fact]
    public void ThePersonThroughAnAgentIsNeverTakenForAPerson()
    {
        var caller = new Caller("tests", new Principal
        {
            UserId = "u-1", DisplayName = "Sarah Bennett", Kind = Principal.Types.Kind.Delegated,
            Roles = { "tests.clerk", "tests.external" }, Scopes = { "tests:read" }, AgentRun = "run-1",
            Actors =
            {
                new PrincipalActor { UserId = "sa-2", DisplayName = "Helper", Agent = "crm.helper" },
                new PrincipalActor { UserId = "sa-1", DisplayName = "Assistant", Agent = "tests.assistant" },
            },
        });
        Assert.Equal((CallerKind.Delegated, false), (caller.Kind, caller.IsPerson));
        Assert.Equal([
            new CallerActor(new Id<Platform.User>("sa-2"), "Helper", "crm.helper"),
            new CallerActor(new Id<Platform.User>("sa-1"), "Assistant", "tests.assistant"),
        ], caller.Actors);
        Assert.Equal(("u-1", "run-1"), (caller.User().Value, caller.AgentRun));
        // all the person's roles; the run's scopes only
        Assert.True(caller.Has(Clerk) && caller.Has(External));
        Assert.True(caller.HasScope(Scope.Read) && !caller.HasScope(Scope.Write));
        Assert.Equal("u-1 via tests.assistant", caller.ToString());

        // a person calling themselves: no actors
        var person = new Caller("tests", new Principal { UserId = "u-1", Kind = Principal.Types.Kind.Person, Roles = { "tests.clerk" } });
        Assert.Equal((true, 0), (person.IsPerson, person.Actors.Count));
        // a service run's call: the agent itself is the last actor
        var service = new Caller("tests", new Principal
        {
            UserId = "sa-1", Kind = Principal.Types.Kind.Service,
            Actors = { new PrincipalActor { UserId = "sa-1", DisplayName = "Assistant", Agent = "tests.assistant" } },
        });
        Assert.Equal((false, "tests.assistant"), (service.IsPerson, service.Actors[^1].Agent));
        Assert.Equal("service:sa-1", service.ToString());
        Assert.False(new Caller("tests", null).IsPerson);
    }

    [Fact]
    public void ATestCallerCallsThroughAgentsAndKeepsThemThroughTheRest()
    {
        var assistant = new CallerActor(new Id<Platform.User>("sa-1"), "Assistant", "tests.assistant");
        var ctx = Ctx.Test("tests", "1.0.0").WithCaller(Caller.TestUser("u1")
            .WithRoles("tests.clerk").ViaAgents(assistant).WithScopes("tests:read").WithAgentRun("run-1"));
        Assert.Equal((CallerKind.Delegated, false), (ctx.Caller.Kind, ctx.Caller.IsPerson));
        Assert.Equal([assistant], ctx.Caller.Actors);
        Assert.Equal("run-1", ctx.Caller.AgentRun);
        Assert.True(ctx.Caller.Has(Clerk) && !ctx.Caller.Has(External));
        Assert.True(ctx.Caller.HasScope(Scope.Read) && !ctx.Caller.HasScope(Propose));
        var added = ctx.Caller.WithRoles("tests.external");
        Assert.Equal((CallerKind.Delegated, true, 1), (added.Kind, added.Has(External), added.Actors.Count));
    }

    [Theory]
    [InlineData("mode_not_declared: the agent assistant declares no mode delegated", 400)]
    [InlineData("speaker_required: no person to act for", 400)]
    [InlineData("speaker_not_allowed: u-9 holds none of the agent's callers", 403)]
    [InlineData("speaker_left: u-2 left the workspace", 403)]
    [InlineData("turn_ended: turn 3 has ended", 409)]
    [InlineData("mode_not_supported: the agent packer does not act for a person", 409)]
    [InlineData("missing_scope: shop.assistant takes calls with the scope shop:setup, which this call does not carry", 403)]
    [InlineData("missing_role: u-9 holds none of the agent's callers", 403)]
    [InlineData("mode_mismatch: the runs serve different people", 409)]
    [InlineData("run_busy: 50 inputs wait", 429)]
    public async Task DelegatedModeRefusalsKeepTheirCodes(string error, int status)
    {
        var agents = Context(new FakeSyscalls(_ => new SyscallResult { Error = error })).Agents;
        var e = await Assert.ThrowsAsync<PluginError>(() => agents.Send("run-1", "hi"));
        var i = error.IndexOf(": ", StringComparison.Ordinal);
        Assert.Equal((status, error[..i], error[(i + 2)..]), (e.Status, e.Code, e.Message));
    }

    [Fact]
    public async Task AHistoryEntryNamesTheAgentItWasMadeVia()
    {
        const string row = """
            {"id":"0190f3c2-0000-7000-8000-000000000101","status":"open","validFrom":"2026-11-01T10:00:00Z",
             "change":"update","changedBy":"u-1","changedByKind":"person","changedByPlugin":"helpdesk","viaUserId":"sa-1"}
            """;
        var ctx = LakeModelTests.CtxWith(_ => new SyscallResult { DbRows = new DbRows { Rows = { ByteString.CopyFromUtf8(row) } } },
            out var platform);
        var rows = await (from h in ctx.Lake().History<Ticket>() where h.Via != null select h).ToListAsync();
        var r = Assert.Single(rows);
        Assert.Equal((new Id<Platform.User>("u-1"), new Id<Platform.User>("sa-1")), (r.ChangedBy, r.Via));
        // the column a query names
        Assert.Equal("via_user_id", platform.Calls[0].Query.Query.Filter.Compare.Left.Column.Field);
    }
}

using Microsoft.Extensions.Logging.Abstractions;

namespace Celobus.Sdk.Tests;

/// <summary><c>ctx.Access</c>: the permission names, the call it sends, the answer it reads, the refusals it keeps.</summary>
public class IntrospectionTests
{
    private static Ctx Context(FakeSyscalls syscalls, string system = "") => new(
        syscalls, new PluginInfo("tests", "1.0.0"),
        new RequestInfo(77, "Readers", DateTimeOffset.UtcNow.AddSeconds(30), null),
        new Caller("tests", null), NullLogger.Instance, CancellationToken.None, system: system);

    private static V1.SyscallResult List()
    {
        var agent = new V1.AccessHolder { UserId = "u1", Name = "Sarah Bennett", Kind = V1.AccessHolder.Types.Kind.Agent, Agent = "crm.assistant" };
        var via = new V1.AccessReason { Text = "leader_id → employee.oversee → supervisor", Kind = V1.AccessReason.Types.Kind.Via };
        via.Path.Add(["leader_id → employee.oversee", "supervisor"]);
        agent.Reasons.Add(via);
        var service = new V1.AccessHolder { UserId = "u2", Name = "Tom", Kind = V1.AccessHolder.Types.Kind.Service };
        service.Reasons.Add(new V1.AccessReason { Text = "role tests.manager", Kind = V1.AccessReason.Types.Kind.Role });
        var person = new V1.AccessHolder { UserId = "u3", Name = "Zoe", Kind = V1.AccessHolder.Types.Kind.Person };
        person.Reasons.Add(new V1.AccessReason { Text = "every member", Kind = V1.AccessReason.Types.Kind.Everyone });
        var list = new V1.AccessList { Total = 3, Truncated = true };
        list.People.Add([agent, service, person]);
        return new V1.SyscallResult { AccessList = list };
    }

    [Fact]
    public void PermissionsAreNamedAsThePlatformNamesThem()
    {
        Assert.Equal("read", ((AccessPerm)Perm.Read).Name);
        Assert.Equal("delete", ((AccessPerm)Perm.Delete).Name);
        Assert.Equal("edit", ((AccessPerm)new Perm("edit")).Name);
        Assert.Equal("mask:salary", AccessPerm.Mask("salary").Name);
        Assert.Equal("mask:owner_id", AccessPerm.Mask("OwnerId").Name);
        Assert.Equal(AccessPerm.Mask("secret"), AccessPerm.Mask("Secret"));
    }

    [Fact]
    public async Task WhoSendsTheRequestAndReadsKindsAgentsAndPaths()
    {
        var syscalls = new FakeSyscalls(_ => List());
        var who = await Context(syscalls).Access.Who<Rack>(new Id<Rack>("42"), Perm.Read);
        Assert.Equal((3, true), (who.Total, who.Truncated));
        var sarah = who.People[0];
        Assert.Equal(("u1", "Sarah Bennett", HolderKind.Agent, "crm.assistant"), (sarah.User.Value, sarah.Name, sarah.Kind, sarah.Agent));
        var reason = Assert.Single(sarah.Reasons);
        Assert.Equal(ReasonKind.Via, reason.Kind);
        Assert.Equal(["leader_id → employee.oversee", "supervisor"], reason.Path);
        Assert.Equal((HolderKind.Service, (string?)null, ReasonKind.Role), (who.People[1].Kind, who.People[1].Agent, who.People[1].Reasons[0].Kind));
        Assert.Equal((HolderKind.Person, ReasonKind.Everyone), (who.People[2].Kind, who.People[2].Reasons[0].Kind));
        var call = Assert.Single(syscalls.Calls).AccessWho;
        Assert.Equal((77UL, "rack", "42", "read", "", 0U, ""),
            (call.RequestId, call.Entity, call.Id, call.Perm, call.Search, call.Limit, call.AsSystem));
    }

    [Fact]
    public async Task WhoSendsTheSearchTheLimitAndTheSystemContext()
    {
        var syscalls = new FakeSyscalls(_ => List());
        await Context(syscalls).AsSystem("directory").Access.Who<Rack>(new Id<Rack>("42"), AccessPerm.Mask("Title"),
            new WhoOptions { Search = "ann", Limit = 20 });
        var call = Assert.Single(syscalls.Calls).AccessWho;
        Assert.Equal(("mask:title", "ann", 20U, "directory"), (call.Perm, call.Search, call.Limit, call.AsSystem));
    }

    [Fact]
    public async Task ExplainSendsTheMemberAndReadsWhy()
    {
        var syscalls = new FakeSyscalls(_ =>
        {
            var x = new V1.AccessExplanation { Allowed = false };
            x.Reasons.Add(new V1.AccessReason { Text = "owner", Kind = V1.AccessReason.Types.Kind.Relation });
            return new V1.SyscallResult { AccessExplanation = x };
        });
        var why = await Context(syscalls, "audit").Access.Explain<Rack>(new Id<Rack>("42"), new Perm("share"), new Id<Platform.User>("u9"));
        Assert.False(why.Allowed);
        Assert.Equal("owner", Assert.Single(why.Reasons).Text);
        Assert.Equal(ReasonKind.Relation, why.Reasons[0].Kind);
        Assert.Empty(why.Reasons[0].Path);
        var call = Assert.Single(syscalls.Calls).AccessWhy;
        Assert.Equal((77UL, "rack", "42", "share", "u9", "audit"),
            (call.RequestId, call.Entity, call.Id, call.Perm, call.UserId, call.AsSystem));
    }

    [Theory]
    [InlineData("not_found: no such rack", 404, "not_found")]
    [InlineData("invalid: rack has no action publish", 400, "invalid")]
    [InlineData("capability_missing: authz:bypass does not cover rack", 403, "capability_missing")]
    [InlineData("unavailable: try again", 503, "unavailable")]
    public async Task RefusalsKeepTheDbCallsStatuses(string error, int status, string code)
    {
        var ctx = Context(new FakeSyscalls(_ => new V1.SyscallResult { Error = error }));
        var e = await Assert.ThrowsAsync<PluginError>(() => ctx.Access.Who<Rack>(new Id<Rack>("1"), Perm.Read));
        Assert.Equal((status, code), (e.Status, e.Code));
        e = await Assert.ThrowsAsync<PluginError>(() => ctx.Access.Explain<Rack>(new Id<Rack>("1"), Perm.Read, new Id<Platform.User>("u1")));
        Assert.Equal((status, code), (e.Status, e.Code));
    }

    [Fact]
    public async Task ADependencysEntityIsRefusedBeforeAnythingIsSent()
    {
        var syscalls = new FakeSyscalls(_ => List());
        var id = new Id<Deps.Customers.Customer>("c1");
        var e = await Assert.ThrowsAsync<PluginError>(() => Context(syscalls).Access.Who(id, Perm.Read));
        Assert.Equal((400, "invalid"), (e.Status, e.Code));
        e = await Assert.ThrowsAsync<PluginError>(() => Context(syscalls).Access.Explain(id, Perm.Read, new Id<Platform.User>("u1")));
        Assert.Equal((400, "invalid"), (e.Status, e.Code));
        Assert.Empty(syscalls.Calls);
    }

    [Fact]
    public async Task ATestContextAnswersUnavailable()
    {
        var ctx = Ctx.Test("tests", "1.0.0").WithCaller(Caller.TestUser("u1"));
        var e = await Assert.ThrowsAsync<PluginError>(() => ctx.Access.Who<Rack>(new Id<Rack>("1"), Perm.Read));
        Assert.Equal((503, "unavailable"), (e.Status, e.Code));
        e = await Assert.ThrowsAsync<PluginError>(() => ctx.Access.Explain<Rack>(new Id<Rack>("1"), Perm.Update, new Id<Platform.User>("u1")));
        Assert.Equal((503, "unavailable"), (e.Status, e.Code));
    }
}

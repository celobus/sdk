using Celobus.V1;
using Microsoft.Extensions.Logging.Abstractions;

namespace Celobus.Sdk.Tests;

/// <summary><c>ctx.Connection</c>: the call it sends, the answer it reads, the refusals it keeps.</summary>
public class ConnectionTests
{
    private static Ctx Context(FakeSyscalls syscalls) => new(
        syscalls, new PluginInfo("release", "1.0.0"),
        new RequestInfo(77, "Sync", DateTimeOffset.UtcNow.AddSeconds(30), null),
        new Caller("release", null), NullLogger.Instance, CancellationToken.None);

    [Fact]
    public async Task AConnectionIsAskedForWithTheRequestAndReadBack()
    {
        var syscalls = new FakeSyscalls(_ =>
        {
            var auth = new V1.ConnectionAuth { Name = "github", BaseUrl = "https://api.github.com", ExpiresAtMs = 1_800_000_000_000 };
            auth.Headers.Add("Authorization", "Bearer t-1");
            return new SyscallResult { Connection = auth };
        });
        var gh = await Context(syscalls).Connection("github");
        Assert.Equal(("github", "https://api.github.com", 1_800_000_000_000L), (gh.Name, gh.BaseUrl, gh.ExpiresAtMs));
        Assert.Equal("Bearer t-1", gh.Headers["Authorization"]);
        // the values stay out of its text
        Assert.DoesNotContain("t-1", gh.ToString());
        var call = Assert.Single(syscalls.Calls).Connection;
        Assert.Equal(("github", 77UL), (call.Name, call.RequestId));
    }

    [Theory]
    [InlineData("unknown_connection: jira.cloud is not a connection you may use", 404, "unknown_connection", "jira.cloud is not a connection you may use")]
    [InlineData("missing_role: github needs one of the roles release, workspace.admin: the caller holds none", 403, "missing_role",
        "github needs one of the roles release, workspace.admin: the caller holds none")]
    [InlineData("not_set_up: github is not set up", 409, "not_set_up", "github is not set up")]
    [InlineData("needs_sign_in: github needs a sign-in", 409, "needs_sign_in", "github needs a sign-in")]
    [InlineData("cancelled: the request has ended", 503, "cancelled", "the request has ended")]
    [InlineData("unavailable: try again in a moment", 503, "unavailable", "try again in a moment")]
    public async Task RefusalsKeepTheirCode(string error, int status, string code, string message)
    {
        var ctx = Context(new FakeSyscalls(_ => new SyscallResult { Error = error }));
        var e = await Assert.ThrowsAsync<PluginError>(() => ctx.Connection("github"));
        Assert.Equal((status, code, message), (e.Status, e.Code, e.Message));
    }
}

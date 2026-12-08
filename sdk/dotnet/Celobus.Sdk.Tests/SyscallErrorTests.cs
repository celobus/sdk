namespace Celobus.Sdk.Tests;

public class SyscallErrorTests
{
    [Fact]
    public void AdmissionRefusalsAre403WithTheirCode()
    {
        var e = Ctx.SyscallFailed("call_undeclared: the calling plugin does not declare /c.v1.C/D among its calls");
        Assert.Equal((403, "call_undeclared"), (e.Status, e.Code));
        var other = Ctx.SyscallFailed("membership_stale: the member table is not current");
        Assert.Equal(503, other.Status);
    }

    [Theory]
    [InlineData("analytic_time_limit: the query ran past 10 s", 422)]
    [InlineData("analytic_memory_limit: the query needs more memory than the copy has", 422)]
    [InlineData("analytic_busy: four queries of the workspace are running", 503)]
    [InlineData("unavailable: the analytic copy is being made", 503)]
    [InlineData("lake_rows_limit: a write holds at most 1000000 rows", 422)]
    [InlineData("lake_time_limit: the query took longer than 10 s", 422)]
    [InlineData("lake_memory_limit: the query needs more memory than the lake's engine has", 422)]
    [InlineData("lake_busy: other writes of this table ran for more than 60 s", 503)]
    public void TheAnalyticEnginesRefusalsComeBackTyped(string error, int status)
    {
        var e = Ctx.SyscallFailed(error);
        Assert.Equal((status, error[..error.IndexOf(':')]), (e.Status, e.Code));
    }

    /// <summary>The wire class (0 unspecified, 1 transient, 2 permanent, 3 throttled, 42 one this SDK does not know).</summary>
    [Theory]
    [InlineData("lake_duplicate_key: 3 keys", 2, "lake_duplicate_key", true)]
    [InlineData("lake_novel_refusal: new", 2, "unavailable", true)]
    [InlineData("lake_busy: retry", 1, "lake_busy", false)]
    [InlineData("unavailable: down", 3, "unavailable", false)]
    [InlineData("invalid: no", 1, "invalid", true)]
    [InlineData("invalid: no", 0, "invalid", true)]
    [InlineData("unavailable: down", 0, "unavailable", false)]
    [InlineData("unavailable: down", 42, "unavailable", false)]
    public void TheClassThePlatformGivesARefusalMakesItPermanentWhateverItsCode(string error, int wire, string code,
        bool permanent)
    {
        var e = Ctx.Refused(new V1.SyscallResult { Error = error, ErrorClass = (V1.ErrorClass)wire });
        Assert.Equal((code, permanent), (e.Code, e.IsPermanent));
        var want = wire switch
        {
            2 => ErrorClass.Permanent,
            1 => ErrorClass.Transient,
            3 => ErrorClass.Throttled,
            _ => ErrorClass.Unspecified,
        };
        Assert.Equal(want, e.ErrorClass);
        // a job's run failing with it ends permanent by the same rule
        Assert.Equal(permanent, JobPool.Done("run-9", 1, e).Error.Permanent);
        // the plugin's own errors have no class
        Assert.Equal(ErrorClass.Unspecified, PluginError.Conflict("x").ErrorClass);
    }
}

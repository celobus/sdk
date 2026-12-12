using System.Text.Json.Nodes;
using Celobus.V1;
using Google.Protobuf;
using Microsoft.Extensions.Logging.Abstractions;
using Q = Celobus.Sdk.Linq.Query;
using Platform = Celobus.Sdk.Platform;

namespace Celobus.Sdk.Tests;

/// <summary>The entities of the conformance query (sdk/conformance/query/revenue.json), as a C# plugin declares them.</summary>
public static class Revenue
{
    public static class Crm
    {
        [Entity(Plugin = "crm", Key = KeyType.Uuid)]
        public sealed partial record Customer(Id<Customer> Id, string Name, Id<Platform.User> OwnerId);
    }

    public enum OrderStatus { Placed, Paid }

    [Entity]
    public sealed partial record Order(Id<Order> Id, string Number, OrderStatus Status, decimal Total,
        Id<Platform.User> CreatedBy, Id<Crm.Customer>? CustomerId, int Qty = 0);

    [Entity]
    public sealed partial record OrderLine(Id<OrderLine> Id, Id<Order> OrderId, string Sku, decimal Amount);

    /// <summary>The paid lines of orders over 10.50 placed by a clerk, per clerk and customer.</summary>
    public static IQueryable<Row> Build(Ctx ctx) =>
        (from l in ctx.Query<OrderLine>()
         join o in ctx.Query<Order>() on l.OrderId equals o.Id
         join c in ctx.Query<Crm.Customer>() on o.CustomerId equals (Id<Crm.Customer>?)c.Id into cs
         from c in cs.DefaultIfEmpty()
         where o.Status == OrderStatus.Paid && o.Total >= 10.50m
         where ctx.Query<Platform.RoleAssignment>().Any(r => r.UserId == o.CreatedBy && r.Role == "shop.clerk")
         group l by new { o.CreatedBy, CustomerId = c!.Id, c.Name } into g
         where g.Count() > 1
         orderby g.Sum(x => x.Amount) descending
         select new Row(Q.Label(g.Key.CreatedBy), g.Key.Name, g.Sum(x => x.Amount), g.Count()))
        .Take(20);

    /// <summary>The same query on the analytic copy: every source from <c>ctx.Analytics()</c>.</summary>
    public static IQueryable<Row> BuildAnalytic(Ctx ctx)
    {
        var a = ctx.Analytics();
        return (from l in a.Query<OrderLine>()
                join o in a.Query<Order>() on l.OrderId equals o.Id
                join c in a.Query<Crm.Customer>() on o.CustomerId equals (Id<Crm.Customer>?)c.Id into cs
                from c in cs.DefaultIfEmpty()
                where o.Status == OrderStatus.Paid && o.Total >= 10.50m
                where a.Query<Platform.RoleAssignment>().Any(r => r.UserId == o.CreatedBy && r.Role == "shop.clerk")
                group l by new { o.CreatedBy, CustomerId = c!.Id, c.Name } into g
                where g.Count() > 1
                orderby g.Sum(x => x.Amount) descending
                select new Row(Q.Label(g.Key.CreatedBy), g.Key.Name, g.Sum(x => x.Amount), g.Count()))
            .Take(20);
    }

    public sealed record Row(Label? Clerk, string? Customer, decimal Revenue, int Lines);
}

/// <summary><c>ctx.Query&lt;T&gt;()</c> as LINQ: the tree its expression becomes, the rows it reads, what it refuses.</summary>
public class QueryLinqTests
{
    private static Ctx Context(FakeSyscalls syscalls) => new(
        syscalls, new PluginInfo("shop", "1.0.0"),
        new RequestInfo(77, "Read", DateTimeOffset.UtcNow.AddSeconds(30), null),
        new Caller("shop", null), NullLogger.Instance, CancellationToken.None);

    private static readonly FakeSyscalls Nothing = new(_ => new SyscallResult { Ok = new Empty() });

    [Fact]
    public void TheConformanceQueryIsTheSharedTree()
    {
        var tree = JsonNode.Parse(Revenue.Build(Context(Nothing)).TreeJson());
        var expected = JsonNode.Parse(System.IO.File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "conformance/revenue.json")));
        Assert.True(JsonNode.DeepEquals(expected, tree), tree!.ToJsonString());
    }

    [Fact]
    public async Task TheConformanceQueryIsTheSharedTreeOnTheAnalyticEngine()
    {
        var platform = new FakeSyscalls(_ => new SyscallResult { DbRows = new DbRows() });
        var q = Revenue.BuildAnalytic(Context(platform));
        var expected = JsonNode.Parse(System.IO.File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "conformance/revenue.json")));
        var tree = JsonNode.Parse(q.TreeJson());
        Assert.True(JsonNode.DeepEquals(expected, tree), tree!.ToJsonString());
        await q.ToListAsync();
        var sent = platform.Calls.Single().Query;
        Assert.Equal((Engine.Analytic, QueryRead.Types.Mode.All), (sent.Engine, sent.Mode));
        var wire = JsonNode.Parse(JsonFormatter.Default.Format(sent.Query));
        Assert.True(JsonNode.DeepEquals(expected, wire), wire!.ToJsonString());
    }

    [Fact]
    public async Task AnAnalyticReadNamesItsEngineAndSaysWhenItsDataIsFrom()
    {
        const long at = 1_795_000_000_123;
        var platform = new FakeSyscalls(call =>
        {
            var analytic = call.Query.Engine == Engine.Analytic;
            long asOf = analytic ? at : 0;
            ulong generation = analytic ? 4UL : 0UL;
            return call.Query.Mode == QueryRead.Types.Mode.Count
                ? new SyscallResult { DbCount = new DbCountResult { Count = 1, AsOf = asOf, Generation = generation } }
                : new SyscallResult { DbRows = new DbRows { Rows = { ByteString.CopyFromUtf8("""["SO-1"]""") }, AsOf = asOf, Generation = generation } };
        });
        var ctx = Context(platform);
        var q = ctx.Analytics().Query<Revenue.Order>().Select(o => new { o.Number });
        var got = await q.ToListAsOfAsync();
        Assert.Equal("SO-1", got.Rows.Single().Number);
        Assert.Equal(DateTimeOffset.FromUnixTimeMilliseconds(at), got.AsOf);
        Assert.Equal(4UL, got.Generation);
        var counted = await q.CountAsOfAsync();
        Assert.Equal((1L, (DateTimeOffset?)DateTimeOffset.FromUnixTimeMilliseconds(at)), (counted.Rows, counted.AsOf));
        Assert.Equal(1, await q.CountAsync());
        var page = await q.PageAsync();
        Assert.Equal(DateTimeOffset.FromUnixTimeMilliseconds(at), page.AsOf);
        // the store's reads carry no time
        var plain = await ctx.Query<Revenue.Order>().Select(o => new { o.Number }).ToListAsOfAsync();
        Assert.Equal((null, null), (plain.AsOf, plain.Generation));
        Assert.Null((await ctx.Query<Revenue.Order>().Select(o => new { o.Number }).PageAsync()).AsOf);
        Assert.Equal(
            [Engine.Analytic, Engine.Analytic, Engine.Analytic, Engine.Analytic, Engine.Store, Engine.Store],
            platform.Calls.Select(c => c.Query.Engine));
    }

    [Fact]
    public async Task AnAnalyticQueryNeverReadsTheWorkspacesDataAndNeverMixesEngines()
    {
        var none = new FakeSyscalls(_ => new SyscallResult { Ok = new Empty() });
        var ctx = Context(none);
        var q = ctx.Analytics().Query<Revenue.Order>();
        // the repository's reads are of the workspace's data: refused on the analytic copy, before anything is sent
        Assert.Throws<InvalidOperationException>(() => q.Find());
        await Assert.ThrowsAsync<InvalidOperationException>(() => q.All());
        await Assert.ThrowsAsync<InvalidOperationException>(() => q.Count());
        Assert.Throws<InvalidOperationException>(() => { _ = q.Get(new Id<Revenue.Order>("0190f3c2-0000-7000-8000-0000000000aa")); });
        // one query reads one engine
        var mixed =
            from o in ctx.Analytics().Query<Revenue.Order>()
            join l in ctx.Query<Revenue.OrderLine>() on o.Id equals l.OrderId
            select new { o.Number, l.Sku };
        var e = await Assert.ThrowsAsync<PluginError>(() => mixed.ToListAsync());
        Assert.Equal((500, "query_invalid"), (e.Status, e.Code));
        Assert.Contains("ctx.Analytics().Query<T>()", e.Message);
        var exists = ctx.Query<Revenue.Order>().Where(o => ctx.Analytics().Query<Revenue.OrderLine>().Any(l => l.OrderId == o.Id));
        Assert.Equal(500, (await Assert.ThrowsAsync<PluginError>(() => exists.CountAsync())).Status);
        Assert.Empty(none.Calls);
    }

    [Fact]
    public async Task RowsComeBackTypedAndReadsSayTheirMode()
    {
        const string clerk = "0190f3c2-0000-7000-8000-000000000011";
        var platform = new FakeSyscalls(call => call.Query.Mode == QueryRead.Types.Mode.Count
            ? new SyscallResult { DbCount = new DbCountResult { Count = 2 } }
            : new SyscallResult
            {
                DbRows = new DbRows
                {
                    Rows =
                    {
                        ByteString.CopyFromUtf8($$"""[{"id":"{{clerk}}","text":"Sarah","avatarUrl":"https://a"},"Ada","30.00","3"]"""),
                        ByteString.CopyFromUtf8("""[null,null,"0","2"]"""),
                    },
                    NextPageToken = "next",
                },
            });
        var q = Revenue.Build(Context(platform));
        var rows = await q.ToListAsync();
        Assert.Equal(new Revenue.Row(new Label(clerk, "Sarah", "https://a"), "Ada", 30.00m, 3), rows[0]);
        Assert.Equal(new Revenue.Row(null, null, 0m, 2), rows[1]);
        var page = await q.PageAsync("t1");
        Assert.Equal("next", page.Next);
        Assert.NotNull(await q.FirstOrDefaultAsync());
        Assert.Equal(2, await q.CountAsync());
        Assert.Equal(
            [(QueryRead.Types.Mode.All, ""), (QueryRead.Types.Mode.Page, "t1"), (QueryRead.Types.Mode.First, ""), (QueryRead.Types.Mode.Count, "")],
            platform.Calls.Select(c => (c.Query.Mode, c.Query.PageToken)));
        Assert.All(platform.Calls, c => Assert.Equal(77UL, c.Query.RequestId));
        Assert.Matches(@"QueryLinqTests\.cs:\d+$", platform.Calls[0].Query.Source);
    }

    [Fact]
    public async Task ARootsRowsAndADirectoryQuery()
    {
        var platform = new FakeSyscalls(_ => new SyscallResult
        {
            DbRows = new DbRows
            {
                Rows =
                {
                    ByteString.CopyFromUtf8("""{"id":"0190f3c2-0000-7000-8000-0000000000aa","number":"SO-1","status":"paid","total":"1","createdBy":"u1","createdAt":"2026-11-12T10:00:00Z","updatedAt":"2026-11-12T10:00:00Z"}"""),
                },
            },
        });
        var ctx = Context(platform);
        var paid = await ctx.Query<Revenue.Order>().Where(o => o.Status == Revenue.OrderStatus.Paid).ToListAsync();
        Assert.Equal(("SO-1", Revenue.OrderStatus.Paid, null), (paid[0].Number, paid[0].Status, paid[0].CustomerId));

        var managers =
            from m in ctx.Query<Platform.GroupMember>()
            join u in ctx.Query<Platform.User>() on m.UserId equals u.Id
            where m.GroupId == new Id<Platform.Group>("g1") && u.Status == Platform.UserStatus.Active
            orderby u.DisplayName
            select new { u.Id, u.DisplayName, Group = Q.Label(m.GroupId) };
        var tree = JsonNode.Parse(managers.TreeJson())!;
        Assert.Equal("platform.group_member", (string?)tree["sources"]![0]!["entity"]);
        Assert.Equal("platform_user", (string?)tree["sources"]![1]!["alias"]);
        Assert.Equal("active", (string?)tree["filter"]!["and"]!["items"]![1]!["compare"]!["values"]![0]!["stringValue"]);
        Assert.Equal("display_name", (string?)tree["order"]![0]!["term"]!["column"]!["field"]);
    }

    [Fact]
    public void EntitiesJoinedTwiceAreNamedByTheirRangeVariables()
    {
        var ctx = Context(Nothing);
        var q =
            from o in ctx.Query<Revenue.Order>()
            join creator in ctx.Query<Platform.User>() on o.CreatedBy equals creator.Id
            join c in ctx.Query<Revenue.Crm.Customer>() on o.CustomerId equals (Id<Revenue.Crm.Customer>?)c.Id
            join owner in ctx.Query<Platform.User>() on c.OwnerId equals owner.Id into owners
            from owner in owners.DefaultIfEmpty()
            where o.Number.Contains("SO") && !ctx.Query<Revenue.OrderLine>().Any(l => l.OrderId == o.Id)
            select new { o.Number, By = creator.DisplayName, Owner = owner!.DisplayName };
        var tree = JsonNode.Parse(q.TreeJson())!;
        var sources = tree["sources"]!.AsArray();
        Assert.Equal(["order", "platform_user", "crm_customer", "owner"], sources.Select(s => (string?)s!["alias"]));
        Assert.Equal("LEFT", (string?)sources[3]!["join"]);
        Assert.Equal("CONTAINS", (string?)tree["filter"]!["and"]!["items"]![0]!["compare"]!["op"]);
        Assert.Equal("order_line", (string?)tree["filter"]!["and"]!["items"]![1]!["not"]!["exists"]!["source"]!["entity"]);
    }

    [Fact]
    public async Task AnOrderPutsItsNullsLastUnlessFirst()
    {
        var platform = new FakeSyscalls(_ => new SyscallResult { DbRows = new DbRows() });
        var ctx = Context(platform);
        var first = Nulls.First;
        var rows = ctx.Query<Revenue.Order>()
            .OrderBy(o => o.CustomerId, first)
            .ThenByDescending(o => o.Total, Nulls.First)
            .ThenBy(o => o.Number, Nulls.Last)
            .ThenByDescending(o => o.Qty)
            .Select(o => o.Number);
        await rows.ToListAsync();
        var sent = platform.Calls.Single().Query.Query.Order;
        Assert.Equal(
            [("customer_id", false, true), ("total", true, true), ("number", false, false), ("qty", true, false)],
            sent.Select(o => (o.Term.Column.Field, o.Desc, o.NullsFirst)).ToArray());
        // in the tree's JSON, only where set
        var order = JsonNode.Parse(rows.TreeJson())!["order"]!.AsArray();
        Assert.Equal([true, true, null, null], order.Select(o => (bool?)o!["nullsFirst"]));

        // an aggregate's order
        var groups = from o in ctx.Query<Revenue.Order>()
                     group o by o.CustomerId into g
                     select new { g.Key, Total = g.Sum(x => x.Total) };
        var byTotal = groups.OrderByDescending(g => g.Total, Nulls.First);
        var agg = JsonNode.Parse(byTotal.TreeJson())!["order"]![0]!;
        Assert.Equal((true, true, "SUM"), ((bool?)agg["desc"], (bool?)agg["nullsFirst"], (string?)agg["term"]!["aggregate"]!["fn"]));
    }

    [Fact]
    public async Task WhatTheTranslationRefusesIsQueryInvalidAndNothingIsSent()
    {
        var platform = new FakeSyscalls(_ => new SyscallResult { Ok = new Empty() });
        var ctx = Context(platform);
        var q = ctx.Query<Revenue.Order>().Where(o => o.Number.ToUpperInvariant() == "X");
        var e = await Assert.ThrowsAsync<PluginError>(() => q.ToListAsync());
        Assert.Equal((500, "query_invalid"), (e.Status, e.Code));
        Assert.Empty(platform.Calls);
        Assert.Throws<NotSupportedException>(() => ctx.Query<Revenue.Order>().ToList());
    }

    [Fact]
    public async Task ThePlatformsQueryRefusalsComeBackTyped()
    {
        var platform = new FakeSyscalls(_ => new SyscallResult { Error = "query_join_limit: at most 8 entities" });
        var e = await Assert.ThrowsAsync<PluginError>(() => Context(platform).Query<Revenue.Order>().CountAsync());
        Assert.Equal((422, "query_join_limit"), (e.Status, e.Code));
    }
}

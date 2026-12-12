using System.Text.Json.Nodes;
using Hello;

namespace Celobus.Sdk.Tests;

public class DescriptorTests
{
    [Fact]
    public void ConformancePluginMatchesItsFixture()
    {
        var plugin = HelloPlugin.Define();
        Assert.Empty(plugin.Check());
        var actual = JsonNode.Parse(plugin.DescriptorJson());
        var expected = JsonNode.Parse(System.IO.File.ReadAllText(Path.Combine(AppContext.BaseDirectory, "conformance", "expected.json")));
        Assert.True(JsonNode.DeepEquals(expected, actual), actual!.ToJsonString());
    }

    [Fact]
    public void VersionComesFromTheCallingAssembly() =>
        Assert.Equal("0.1.0", JsonNode.Parse(HelloPlugin.Define().DescriptorJson())!["version"]!.GetValue<string>());

    [Fact]
    public void EndpointNameIsTheRequestTypeMinusRequest()
    {
        var d = JsonNode.Parse(TestPlugin.Define().Version("1.0.0").DescriptorJson())!;
        var endpoints = d["endpoints"]!.AsArray().Select(e => e!["name"]!.GetValue<string>()).ToList();
        Assert.Equal(["Fail", "Slow", "Gate", "PlaceOrder"], endpoints);
        Assert.Equal("/tests.v1.Tests/PlaceOrder", Names.Path("tests", "PlaceOrder"));
        Assert.Equal("Tests", d["title"]!.GetValue<string>());
    }

    [Fact]
    public void ConnectionsDescribeTheirKind()
    {
        var d = JsonNode.Parse(Plugin.Create("broker").Version("1.0.0")
            .Connection(Connection.Llm("anthropic").Title("Shared Anthropic"))
            .Connection(Connection.Stt("speech"))
            .Connection(Connection.Maps("maps").Title("Maps").Describe("The basemap of the deals map."))
            .DescriptorJson())!;
        var expected = JsonNode.Parse("""
            [{"name":"anthropic","kind":"llm","title":"Shared Anthropic"},
             {"name":"speech","kind":"stt"},
             {"name":"maps","kind":"maps","title":"Maps","description":"The basemap of the deals map."}]
            """);
        Assert.True(JsonNode.DeepEquals(expected, d["connections"]), d["connections"]!.ToJsonString());
    }

    [Fact]
    public void AnAgentSaysHowItRunsAndWhatItLeavesOutIsLeftOut()
    {
        var clerk = new Role("clerk");
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .Role(clerk)
            .Agent("sync", clerk)
            .Agent("builder", ["plugins.install"], clerk)
            .Agent("assistant", a => a.Title("Assistant").Describe("Answers questions about prices.")
                .Engine(AgentEngine.Pi).Model("claude-opus-5-5").Session().Timeout(TimeSpan.FromMinutes(15))
                .Skills("money"))
            .DescriptorJson())!;
        var expected = JsonNode.Parse("""
            [{"name":"sync","roles":["clerk"]},
             {"name":"builder","roles":["clerk"],"workspace":["plugins.install"]},
             {"name":"assistant","roles":[],"title":"Assistant","description":"Answers questions about prices.",
              "engine":"pi","model":"claude-opus-5-5","session":true,"timeout_s":900,"skills":["money"]}]
            """);
        Assert.True(JsonNode.DeepEquals(expected, d["agents"]), d["agents"]!.ToJsonString());
    }

    [Fact]
    public void ApiConnectionsTheirOAuthAndWhoUsesThemAreDescribed()
    {
        var releaser = new Role("releaser");
        var d = JsonNode.Parse(Plugin.Create("release").Version("1.0.0")
            .Role(releaser)
            .DependsOn("jira")
            .Connection(Connection.Llm("model"))
            .Connection(Connection.Api("github").Title("GitHub").BaseUrl("https://api.github.com")
                .OAuth(OAuth.DeviceCode().Scopes("repo", "read:org")).Roles(releaser, Role.WorkspaceAdmin))
            .Connection(Connection.Api("internal").OAuth(OAuth.ClientCredentials().Audience("api")).Roles(Role.WorkspaceMember))
            .Connection(Connection.Api("entra").OAuth(OAuth.AuthorizationCode()).Roles(releaser))
            .Connection(Connection.Api("status").Roles(Role.WorkspaceMember))
            .UsesConnection("jira.cloud")
            .Agent("release", a => a.Roles(releaser).Connection("model")
                .Callers(releaser, Role.WorkspaceAdmin))
            .DescriptorJson())!;
        var connections = JsonNode.Parse("""
            [{"name":"model","kind":"llm"},
             {"name":"github","kind":"api","title":"GitHub","base_url":"https://api.github.com",
              "oauth":{"grant":"device_code","scopes":["repo","read:org"]},"roles":["releaser","workspace.admin"]},
             {"name":"internal","kind":"api","oauth":{"grant":"client_credentials","audience":"api"},"roles":["workspace.member"]},
             {"name":"entra","kind":"api","oauth":{"grant":"authorization_code"},"roles":["releaser"]},
             {"name":"status","kind":"api","roles":["workspace.member"]}]
            """);
        Assert.True(JsonNode.DeepEquals(connections, d["connections"]), d["connections"]!.ToJsonString());
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""["jira.cloud"]"""), d["uses_connections"]), d.ToJsonString());
        var agents = JsonNode.Parse("""
            [{"name":"release","roles":["releaser"],"connection":"model",
              "callers":["releaser","workspace.admin"]}]
            """);
        Assert.True(JsonNode.DeepEquals(agents, d["agents"]), d["agents"]!.ToJsonString());
        // without them a plugin describes itself as before
        var bare = JsonNode.Parse(Plugin.Create("release").Version("1.0.0")
            .Connection(Connection.Llm("model")).Agent("release", a => a.Connection("model")).DescriptorJson())!;
        Assert.Null(bare["uses_connections"]);
        Assert.Null(bare["agents"]![0]!["callers"]);
        // a role list names roles of the plugin or base roles, each once
        static List<string> Codes(Plugin p) => [.. p.Check().Select(e => $"{e.Code} {e.Path}")];
        Assert.Equal(["E_CONNECTION_ROLES connections.github.roles[0]", "E_CONNECTION_ROLES connections.github.roles[1]"],
            Codes(Plugin.Create("release").Version("1.0.0").Role(releaser)
                .Connection(Connection.Api("github").Roles(new Role("clerk"), Role.WorkspaceGuest))));
        Assert.Equal(["E_AGENT_CALLERS agents.release.callers[1]", "E_AGENT_CALLERS agents.release.callers[2]"],
            Codes(Plugin.Create("release").Version("1.0.0").Role(releaser)
                .Agent("release", a => a.Callers(releaser, releaser, new Role("clerk")))));
    }

    [Fact]
    public void AnAgentAsksForBaseRoleAdmin()
    {
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .Agent("builder", a => a.Workspace("plugins.install").Admin())
            .Agent("packer", a => a.Describe("Says how an order is packed."))
            .DescriptorJson())!;
        // written only when asked for, so an agent that does not ask describes itself as before
        var expected = JsonNode.Parse("""
            [{"name":"builder","roles":[],"workspace":["plugins.install"],"admin":true},
             {"name":"packer","roles":[],"description":"Says how an order is packed."}]
            """);
        Assert.True(JsonNode.DeepEquals(expected, d["agents"]), d["agents"]!.ToJsonString());
    }

    [Fact]
    public void AnAgentNamesTheTopicItsRunsInvalidate()
    {
        var clerk = new Role("clerk");
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .Role(clerk)
            .Topic(LineTopics.Lines.Roles(clerk))
            .Agent("assistant", a => a.Roles(clerk).Topic(LineTopics.Lines))
            .DescriptorJson())!;
        var expected = JsonNode.Parse("""[{"name":"assistant","roles":["clerk"],"topic":"lines"}]""");
        Assert.True(JsonNode.DeepEquals(expected, d["agents"]), d["agents"]!.ToJsonString());
        Assert.Equal("lines", d["topics"]![0]!["name"]!.GetValue<string>());

        // a topic the plugin does not declare
        var errors = Plugin.Create("shop").Version("1.0.0")
            .Agent("assistant", a => a.Topic(LineTopics.Lines))
            .Check();
        Assert.Equal(["E_AGENT_TOPIC_UNKNOWN agents.assistant.topic"], errors.Select(e => $"{e.Code} {e.Path}"));
    }

    [Fact]
    public void FieldsAndMessagesFollowDeclarationAndFirstUse()
    {
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .Endpoint<PlaceOrder>()
            .Message<Props>()
            .Message<Sample>()
            .DescriptorJson())!;
        Assert.Equal(["PlaceOrderRequest", "PlaceOrderReply", "Props", "Sample", "Line"],
            d["messages"]!.AsArray().Select(m => m!["name"]!.GetValue<string>()));

        var props = d["messages"]![2]!;
        Assert.Equal("Init-only properties.", props["description"]!.GetValue<string>());
        Assert.Equal(["zeta", "alpha"], props["fields"]!.AsArray().Select(f => f!["name"]!.GetValue<string>()));
        Assert.Equal("The second field.", props["fields"]![1]!["description"]!.GetValue<string>());
        Assert.Equal("How many.", d["messages"]![0]!["fields"]![1]!["description"]!.GetValue<string>());

        var sample = d["messages"]![3]!["fields"]!.AsArray()
            .ToDictionary(f => f!["name"]!.GetValue<string>(), f => f!);
        Assert.Equal(Enumerable.Range(1, 18), sample.Values.Select(f => f["number"]!.GetValue<int>()));
        string Type(string name) => sample[name]["type"]!.GetValue<string>();
        Assert.Equal("int64", Type("big"));
        Assert.Equal("int32", Type("small"));
        Assert.Equal("decimal", Type("amount"));
        Assert.Equal("uuid", Type("uuid"));
        Assert.Equal("timestamp", Type("at"));
        Assert.Equal("date", Type("day"));
        Assert.Equal("bytes", Type("data"));
        Assert.Equal("enum:Status", Type("status"));
        Assert.Equal("message:Line", Type("lines"));
        Assert.True(sample["lines"]["repeated"]!.GetValue<bool>());
        Assert.False(sample["lines"]["optional"]!.GetValue<bool>());
        Assert.True(sample["single"]["optional"]!.GetValue<bool>());
        Assert.True(sample["maybe"]["optional"]!.GetValue<bool>());
        Assert.Equal("ref:shop.thing", Type("thing_id"));
        Assert.Equal("ref:platform.user", Type("owner"));
        Assert.True(sample["owner"]["optional"]!.GetValue<bool>());
        Assert.Equal("int64", Type("numbers"));
        Assert.True(sample["numbers"]["repeated"]!.GetValue<bool>());

        Assert.Equal(["Status"], d["enums"]!.AsArray().Select(e => e!["name"]!.GetValue<string>()));
        Assert.Equal(["placed", "on_hold"], d["enums"]![0]!["values"]!.AsArray().Select(v => v!.GetValue<string>()));
        // scopes: write by default
        Assert.Equal("write", d["endpoints"]![0]!["scopes"]![0]!.GetValue<string>());
    }

    [Fact]
    public void EntitiesAreDescribed()
    {
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0").Entity<Thing>().DescriptorJson())!;
        var thing = d["entities"]![0]!;
        Assert.Equal("thing", thing["name"]!.GetValue<string>());
        Assert.Equal("uuid", thing["key"]!.GetValue<string>());
        Assert.Equal("name", thing["label"]!.GetValue<string>());
        Assert.True(thing["soft_delete"]!.GetValue<bool>());
        Assert.Equal("Thing", d["messages"]![0]!["name"]!.GetValue<string>());
    }

    [Fact]
    public void ColumnModifiersArePrintedOnTheEntitysFieldsOnlyWhenSet()
    {
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0").Entity<Sku>().DescriptorJson())!;
        var fields = d["entities"]![0]!["fields"]!.AsArray();
        Assert.True(fields[1]!["unique"]!.GetValue<bool>());
        Assert.True(fields[2]!["index"]!.GetValue<bool>());
        Assert.True(fields[3]!["encrypted"]!.GetValue<bool>());
        Assert.Null(fields[1]!["encrypted"]);
        Assert.Null(fields[2]!["encrypted"]);
        Assert.Null(fields[3]!["index"]);
        foreach (var f in d["messages"]![0]!["fields"]!.AsArray())
            Assert.True(f!["unique"] is null && f["index"] is null && f["encrypted"] is null, f["name"]!.GetValue<string>());
    }

    [Entity]
    [Index("DueAt desc nulls first", "Title asc nulls last", "CreatedAt")]
    [Index("DueAt NULLS FIRST")]
    public sealed partial record Chore(Id<Chore> Id, string Title, DateTimeOffset? DueAt);

    [Entity]
    [Index("DueAt nulls")]
    [Index("DueAt first", "Title desc foo", "Title nulls first desc", "Title asc desc")]
    public sealed partial record BadChore(Id<BadChore> Id, string Title, DateTimeOffset? DueAt);

    [Fact]
    public void AnIndexColumnSaysItsDirectionAndWhereItsNullsGo()
    {
        var plugin = Plugin.Create("chores").Version("1.0.0").Entity<Chore>();
        Assert.Empty(plugin.Check());
        var indexes = JsonNode.Parse(plugin.DescriptorJson())!["entities"]![0]!["indexes"];
        var expected = JsonNode.Parse("""
            [{"columns":[{"name":"due_at","desc":true,"nulls_first":true},{"name":"title"},{"name":"created_at"}]},
             {"columns":[{"name":"due_at","nulls_first":true}]}]
            """);
        Assert.True(JsonNode.DeepEquals(expected, indexes), indexes!.ToJsonString());
    }

    [Fact]
    public void AnIndexColumnRefusesOtherWords()
    {
        var errors = Plugin.Create("chores").Version("1.0.0").Entity<BadChore>().Check()
            .Where(e => e.Code == "E_IDX_COLUMN").ToList();
        Assert.Equal(
            ["entities.bad_chore.indexes[0].columns[0]", "entities.bad_chore.indexes[1].columns[0]",
             "entities.bad_chore.indexes[1].columns[1]", "entities.bad_chore.indexes[1].columns[2]",
             "entities.bad_chore.indexes[1].columns[3]"],
            errors.Select(e => e.Path).ToArray());
        Assert.Contains("a column is followed by asc or desc, then nulls first or nulls last", errors[0].Message);
    }

    [Fact]
    public void AgentsCallNamesTheAgentsOfOtherPlugins()
    {
        var every = Plugin.Create("shop").Version("1.0.0")
            .Capability(Capability.AgentsCall, "Offers every agent the person may call.")
            .CallsAgents("*");
        Assert.Empty(every.Check());
        var caps = JsonNode.Parse(every.DescriptorJson())!["capabilities"];
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse(
            """[{ "name": "agents:call", "reason": "Offers every agent the person may call.", "agents": ["*"] }]"""), caps),
            caps!.ToJsonString());
        // several calls add up; another capability names no agents
        var narrow = Plugin.Create("shop").Version("1.0.0")
            .Capability(Capability.PushSend, "Tells clerks of new orders.")
            .Capability(Capability.AgentsCall, "Hands questions to the CRM's helper and billing's clerk.")
            .CallsAgents("crm.helper")
            .CallsAgents("billing.clerk");
        Assert.Empty(narrow.Check());
        caps = JsonNode.Parse(narrow.DescriptorJson())!["capabilities"];
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""
            [
              { "name": "push:send", "reason": "Tells clerks of new orders." },
              { "name": "agents:call", "reason": "Hands questions to the CRM's helper and billing's clerk.",
                "agents": ["crm.helper", "billing.clerk"] }
            ]
            """), caps), caps!.ToJsonString());
        // a plugin without it writes no agents
        var hello = JsonNode.Parse(HelloPlugin.Define().DescriptorJson())!["capabilities"]!.AsArray();
        Assert.Equal(2, hello.Count);
        Assert.All(hello, c => Assert.Null(c!["agents"]));

        string[] Errors(params string[] agents) => [.. Plugin.Create("shop").Version("1.0.0")
            .Capability(Capability.AgentsCall, "Asks other plugins' agents.")
            .CallsAgents(agents)
            .Check()
            .Select(e => $"{e.Code} {e.Path}")];
        static string At(int j) => $"E_CAPABILITY_SCOPE capabilities[0].agents[{j}]";
        foreach (var (agents, expected) in new (string[], string[])[]
        {
            (["crm.*"], [At(0)]),
            (["crm"], [At(0)]),
            (["helper"], [At(0)]),
            (["shop.helper"], [At(0)]),
            (["platform.helper"], [At(0)]),
            (["lake.helper"], [At(0)]),
            (["pgstore.helper"], [At(0)]),
            (["Crm.helper"], [At(0)]),
            (["crm.Helper"], [At(0)]),
            (["crm.help-er"], [At(0)]),
            (["crm.helper.x"], [At(0)]),
            (["crm.helper", "crm.helper"], [At(1)]),
            (["*", "crm.helper"], [At(0)]),
            (["*", "*"], [At(0), At(1)]),
            ([], ["E_CAPABILITY_SCOPE capabilities[0].agents"]),
            ([.. Enumerable.Range(0, 33).Select(i => $"crm.agent{i}")], ["E_CAPABILITY_SCOPE capabilities[0].agents"]),
            ([.. Enumerable.Range(0, 32).Select(i => $"crm.agent{i}")], []),
        })
            Assert.True(expected.SequenceEqual(Errors(agents)), $"{string.Join(",", agents)}: {string.Join("; ", Errors(agents))}");
        // the messages say what is wrong and how to name the agents
        var own = Assert.Single(Plugin.Create("shop").Version("1.0.0")
            .Capability(Capability.AgentsCall, "Asks.").CallsAgents("shop.helper").Check());
        Assert.StartsWith("\"shop.helper\" is an agent of this plugin: its own agents need no entry", own.Message);
        // agents need the capability; the capability is declared once, with a reason
        var missing = Assert.Single(Plugin.Create("shop").Version("1.0.0").CallsAgents("crm.helper").Check());
        Assert.Equal(("E_CAPABILITY_SCOPE", "capabilities", "the agents of .CallsAgents(..) need the capability agents:call"),
            (missing.Code, missing.Path, missing.Message));
        var twice = Plugin.Create("shop").Version("1.0.0")
            .Capability(Capability.AgentsCall, "Asks the CRM.")
            .Capability(Capability.AgentsCall, "Asks billing.")
            .CallsAgents("crm.helper")
            .Check();
        Assert.Equal(["E_CAPABILITY_SCOPE capabilities[1]"], twice.Select(e => $"{e.Code} {e.Path}"));
        var reasonless = Plugin.Create("shop").Version("1.0.0").Capability(Capability.AgentsCall, " ").CallsAgents("*").Check();
        Assert.Equal(["E_CAPABILITY_REASON"], reasonless.Select(e => e.Code));
    }

    [Fact]
    public void CollectsDefinitionErrors()
    {
        var errors = Plugin.Create("platform").Version("one")
            .Role(new Role("Clerk"))
            .Role(new Role("Clerk"))
            .Capability(Capability.PushSend, "")
            .Capability(new Capability("net:any"), "because")
            .DependsOn("platform")
            .Message<Unsupported>()
            .Endpoint<BadName>()
            .Endpoint<TooSlow>()
            .Check();
        var codes = errors.Select(e => e.Code).ToHashSet();
        Assert.Subset(codes, new HashSet<string>
        {
            "E_PLUGIN_ID_RESERVED", "E_PLUGIN_VERSION", "E_ROLE_NAME", "E_ROLE_DUP", "E_CAPABILITY_REASON",
            "E_CAPABILITY_UNKNOWN", "E_DEP_SELF", "E_FIELD_TYPE", "E_ENDPOINT_INPUT_NAME", "E_ENDPOINT_ROLE_UNKNOWN",
            "E_ENDPOINT_SCOPE_UNKNOWN", "E_ENDPOINT_TIMEOUT_RANGE",
        });
        var field = errors.First(e => e.Code == "E_FIELD_TYPE");
        Assert.Equal("error[E_FIELD_TYPE] at messages.Unsupported.fields.tags: `Dictionary<String, String>` is not a field type " +
                     "(a scalar, Id<T>, File, an enum, a [Message] type or a list of them)", field.ToString());
        Assert.Contains(errors, e => e.Code == "E_PLUGIN_ID" || e.Code == "E_PLUGIN_ID_RESERVED");
        Assert.Contains(Plugin.Create("Bad_Id").Version("1.0.0").Check(), e => e.Code == "E_PLUGIN_ID");
    }

    [Fact]
    public void ReadsAreWrittenOnlyWhenDeclared()
    {
        var bare = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0").DependsOn("customers", "GetCustomer").DescriptorJson())!;
        Assert.Null(bare["statements"]);
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse("""[{"plugin":"customers","calls":["GetCustomer"]}]"""), bare["dependencies"]));

        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .DependsOn(Deps.Customers.Plugin, Deps.Customers.Calls)
            .Reads(Deps.Customers.Plugin, Deps.Customers.Reads)
            // reads of a plugin it does not call: an entry with no calls
            .Reads("catalog", [new DependencyRead("product", [new ReadField("id", "ref:catalog.product")])])
            .DescriptorJson())!;
        var dependencies = JsonNode.Parse("""
            [{"plugin":"customers","calls":["GetCustomer"],"reads":[{"entity":"customer","fields":[
                {"name":"id","type":"ref:customers.customer"},{"name":"name","type":"string"},
                {"name":"email","type":"optional string"}]}]},
             {"plugin":"catalog","calls":[],"reads":[{"entity":"product","fields":[{"name":"id","type":"ref:catalog.product"}]}]}]
            """);
        Assert.True(JsonNode.DeepEquals(dependencies, d["dependencies"]), d["dependencies"]!.ToJsonString());
        Assert.Null(d["statements"]); // SQL is sent as text: nothing of it is in the descriptor
        Assert.Empty(d["entities"]!.AsArray());

        // DependsOn after Reads fills the entry Reads made
        var late = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .Reads(Deps.Customers.Plugin, Deps.Customers.Reads)
            .DependsOn(Deps.Customers.Plugin, Deps.Customers.Calls)
            .DescriptorJson())!;
        Assert.Single(late["dependencies"]!.AsArray());
        Assert.Equal("GetCustomer", late["dependencies"]![0]!["calls"]![0]!.GetValue<string>());
    }

    [Fact]
    public void EntityMessagesComeAfterTheEndpointsAndBeforeTheExtraOnes()
    {
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0")
            .Message<Props>()
            .Entity<Thing>()
            .Endpoint<PlaceOrder>()
            .Message<Tally>()
            .DescriptorJson())!;
        Assert.Equal(["PlaceOrderRequest", "PlaceOrderReply", "Thing", "Props", "Tally"],
            d["messages"]!.AsArray().Select(m => m!["name"]!.GetValue<string>()));
    }

    [Fact]
    public void AnotherPluginsEntityIsNeverThisPluginsEntity()
    {
        var d = JsonNode.Parse(Plugin.Create("shop").Version("1.0.0").Endpoint<ReadCustomer>().DescriptorJson())!;
        // a message the endpoint answers with, not an entity of the plugin; its id refers to the provider's entity
        Assert.Empty(d["entities"]!.AsArray());
        var customer = d["messages"]!.AsArray().Single(m => m!["name"]!.GetValue<string>() == "Customer")!;
        Assert.Equal("ref:customers.customer", customer["fields"]![0]!["type"]!.GetValue<string>());
        Assert.Equal("ref:customers.customer", d["messages"]![0]!["fields"]![0]!["type"]!.GetValue<string>());

        var errors = Plugin.Create("shop").Version("1.0.0").Entity<Deps.Customers.Customer>().Check();
        Assert.Equal(["E_ENT_NAME entities.Customer"], errors.Select(e => $"{e.Code} {e.Path}"));
    }

    [Message] public sealed record ReadCustomerRequest(Id<Deps.Customers.Customer> Id);

    public sealed class ReadCustomer : Endpoint<ReadCustomerRequest, Deps.Customers.Customer>
    {
        public override async Task<Deps.Customers.Customer> Handle(Ctx ctx, ReadCustomerRequest req) =>
            await ctx.Query<Deps.Customers.Customer>().Get(req.Id);
    }

    [Theory]
    [InlineData("OwnerId", "owner_id")]
    [InlineData("HTTPStatus", "http_status")]
    [InlineData("Line2Total", "line2_total")]
    [InlineData("Id", "id")]
    [InlineData("OrderLine", "order_line")]
    public void SnakeCase(string pascal, string snake) => Assert.Equal(snake, Names.Snake(pascal));

    [Message] public sealed record Unsupported(Dictionary<string, string> Tags);
    [Message] public sealed record Bad(string X);
    [Message] public sealed record TooSlowRequest(string X);

    public sealed class BadName : Endpoint<Bad, Bad>
    {
        public override Task<Bad> Handle(Ctx ctx, Bad req) => Task.FromResult(req);
    }

    public sealed class TooSlow : Endpoint<TooSlowRequest, Bad>
    {
        public override void Configure(EndpointOptions e) =>
            e.Timeout(TimeSpan.FromMinutes(11)).Roles(new Role("ghost")).Scopes(new Scope("export"));

        public override Task<Bad> Handle(Ctx ctx, TooSlowRequest req) => Task.FromResult(new Bad(req.X));
    }
}

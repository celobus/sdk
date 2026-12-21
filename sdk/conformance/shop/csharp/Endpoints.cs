using Celobus.Sdk;

namespace Shop;

public sealed class ListOrders : Endpoint<ListOrdersRequest, ListOrdersResponse>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<ListOrdersResponse> Handle(Ctx ctx, ListOrdersRequest req) =>
        Task.FromResult(new ListOrdersResponse([], "", 0));
}

public sealed class GetOrder : Endpoint<GetOrderRequest, Order>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<Order> Handle(Ctx ctx, GetOrderRequest req) => throw PluginError.NotFound("no such order");
}

public sealed class CancelOrder : Endpoint<CancelOrderRequest, Order>
{
    public override void Configure(EndpointOptions e) => e
        .Ui()
        .Roles(ShopPlugin.Clerk)
        .Idempotency(IdempotencyMode.Optional)
        .Invalidates(Topics.Orders)
        .Invalidates(Topics.Order.By(k => k.Id, (Order o) => o.Id));

    public override Task<Order> Handle(Ctx ctx, CancelOrderRequest req) => throw PluginError.NotFound("no such order");
}

public sealed class ExportOrders : Endpoint<ExportOrdersRequest, ExportOrdersReply>
{
    public override void Configure(EndpointOptions e) => e.Ui().Roles(ShopPlugin.Clerk).Idempotency(IdempotencyMode.Optional);

    public override Task<ExportOrdersReply> Handle(Ctx ctx, ExportOrdersRequest req) =>
        throw PluginError.NotFound("no export");
}

public sealed class CountOpen : Endpoint<CountOpenRequest, CountResponse>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<CountResponse> Handle(Ctx ctx, CountOpenRequest req) => Task.FromResult(new CountResponse(0));
}

public sealed class Sales : Endpoint<SalesRequest, SalesResponse>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<SalesResponse> Handle(Ctx ctx, SalesRequest req) => Task.FromResult(new SalesResponse([], 0));
}

public sealed class TopProducts : Endpoint<TopProductsRequest, TopProductsResponse>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<TopProductsResponse> Handle(Ctx ctx, TopProductsRequest req) =>
        Task.FromResult(new TopProductsResponse([]));
}

public sealed class GetActivity : Endpoint<GetActivityRequest, ActivityView>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<ActivityView> Handle(Ctx ctx, GetActivityRequest req) =>
        Task.FromResult(new ActivityView("", "", 0, [], [], "", 0, false, "", false));
}

public sealed class GetLive : Endpoint<GetLiveRequest, LiveView>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<LiveView> Handle(Ctx ctx, GetLiveRequest req) => Task.FromResult(new LiveView([], [], [], "", "", false));
}

public sealed class GetWatchers : Endpoint<GetWatchersRequest, WatchersView>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<WatchersView> Handle(Ctx ctx, GetWatchersRequest req) => Task.FromResult(new WatchersView([], ""));
}

public sealed class PreviewNote : Endpoint<PreviewNoteRequest, PreviewView>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<PreviewView> Handle(Ctx ctx, PreviewNoteRequest req) => Task.FromResult(new PreviewView(""));
}

public sealed class GetJob : Endpoint<GetJobRequest, JobView>
{
    public override void Configure(EndpointOptions e) => e.Ui().ReadOnly();

    public override Task<JobView> Handle(Ctx ctx, GetJobRequest req) => Task.FromResult(new JobView("", null));
}

public sealed class AddNote : Endpoint<AddNoteRequest, AddNoteResponse>
{
    public override void Configure(EndpointOptions e) => e.Ui().Idempotency(IdempotencyMode.Optional).Invalidates(Topics.Orders);

    public override Task<AddNoteResponse> Handle(Ctx ctx, AddNoteRequest req) => Task.FromResult(new AddNoteResponse(null));
}

public sealed class NoteAction : Endpoint<NoteActionRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Ui().Idempotency(IdempotencyMode.Optional);

    public override Task<Done> Handle(Ctx ctx, NoteActionRequest req) => Task.FromResult(new Done(false));
}

public sealed class Watch : Endpoint<WatchRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Ui().Idempotency(IdempotencyMode.Optional);

    public override Task<Done> Handle(Ctx ctx, WatchRequest req) => Task.FromResult(new Done(false));
}

public sealed class Assign : Endpoint<AssignRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Ui().Idempotency(IdempotencyMode.Optional);

    public override Task<Done> Handle(Ctx ctx, AssignRequest req) => Task.FromResult(new Done(false));
}

/// <summary>A newsletter sign-up: anyone may call it, with JSON or a form; it writes nothing.</summary>
public sealed class Subscribe : Endpoint<SubscribeRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Auth(AuthKind.Public).Describe("Signs up for the newsletter.");

    public override Task<Done> Handle(Ctx ctx, SubscribeRequest req)
    {
        if (ctx.Caller.IsAnonymous && !req.Consent) throw PluginError.Invalid("consent required");
        return Task.FromResult(new Done(true));
    }
}

/// <summary>
/// The payment provider's webhook: a GET echoes its URL check's <c>challenge</c>; a POST is checked against the
/// <c>x-signature</c> header (<c>sha256=</c> and the hex HMAC-SHA-256 of the body) and answers 400 when it does not match.
/// </summary>
public sealed class PaymentHook : RawEndpoint
{
    /// <summary>The payment provider's signing secret (a test constant: the plugin has no settings).</summary>
    private const string Secret = "shop-conformance-secret";

    public override void Configure(RawOptions o) =>
        o.Auth(AuthKind.Public).Methods("POST", "GET").Describe("Takes the payment provider's events.");

    public override Task<HttpResponse> Handle(Ctx ctx, HttpRequest req)
    {
        if (req.Method == "GET") return Task.FromResult(HttpResponse.Ok().Text(req.QueryValue("challenge") ?? ""));
        var ok = Webhook.VerifyHmac(HmacAlg.Sha256, Secret, req.Body.Span, req.Header("x-signature"), SigEncoding.Hex, "sha256=");
        return Task.FromResult(ok ? HttpResponse.Ok() : HttpResponse.Status(400).Text("bad signature"));
    }
}

// Every weekday morning (a schedule: no caller) the plugin itself asks its helper about yesterday's open orders, once
// for each clerk: a run of its own agent that works for that clerk, who is told when it ends.
public sealed class MorningDigestJob : Job<MorningDigest>
{
    public override void Configure(JobOptions j) =>
        j.Describe("Asks the helper about open orders for each clerk").Cron("0 8 * * 1-5").AsSystem();

    public override async Task Run(Ctx ctx, MorningDigest p)
    {
        foreach (var member in await ctx.Members.List())
        {
            if (member.Kind != CallerKind.Person || !member.Roles.Contains("shop.clerk")) continue;
            await ctx.Agents.Run("helper", "Which orders from yesterday are still open?",
                new AgentRunOptions { OnBehalfOf = member.UserId, Notify = true });
        }
    }
}

// The SDK conformance plugin `atlas`: time travel and maps (catalog revision 4) as one small plugin, the same as the
// Rust and TypeScript versions. A board of cards over a quarters clock: every read (flow, state, scheduled), every
// control, every grain, a window, a second pin with what Compare offers first, the cut of a running period, a state's
// date and a grid's compared column; two maps over the plugin's `maps` connection with every layer type, their roles,
// options and selections, one of them comparing two dates. A sessions screen with an assistant in delegated mode,
// narrowed by its scopes (the plugin's `read` and `propose`, the dependency's `crm:read`) and taking calls only with
// `propose`: a new session starts it for the person who writes, a message to an open one is forwarded in its writer's
// request, and the head shows whose rights the run acts with (the speaker's). Offers whose update and win need
// `propose` and whose commission reads only with `sensitive`, which the assistant does not hold; an endpoint that
// writes to the dependency `crm`, which refuses the assistant's runs (`crm:write` is not among its scopes). A listings
// screen of catalog revision 5: a board with columns and lanes from queries (every column part, a rule reading the
// target column, totals, per-column pages, a card with a cover, open, move, add and a menu; editable for the members
// holding `manager` or `workspace.admin`, each card as its row says, its menu item for managers), a board with listed
// columns and fixed lanes (a tone, a collapsed column, a warning and a blocking limit, a column without add and with
// its own rule) whose move opens a dialog, a record header with a cover, a gallery with every slot, editable as the
// record says, and covers on a table, its compact row, a list and a map's popup. A documents screen of catalog
// revision 6: a file store with every option (folders, crumbs and counts, list and grid, columns, upload and New
// folder into the open folder, moves by drag and Move to, rename by dialog and a bulk Move to Trash, details and
// history, search, a notice, editable as a query and each row say) over an entity of documents, and a client's
// attachments as a flat, compact store. Its `--describe` must equal ../descriptor.json.
using System.Text.Json.Nodes;
using Celobus.Sdk;
using Celobus.Sdk.Ui;
using Platform = Celobus.Sdk.Platform;

namespace Atlas;

public static class Roles
{
    public static readonly Role Manager = new("manager") { Title = "Deal manager" };
}

public static class Scopes
{
    public static readonly Scope Propose = new("propose") { Title = "Propose and change offers" };
    public static readonly Scope Sensitive = new("sensitive") { Title = "See commissions", Sensitive = true };
}

// Where an offer is.
[Message] public enum OfferStage { Open, Won, Lost }

// A lead of the dependency `crm`, which the plugin reads (as `celobus plugin add crm --reads lead` generates it).
[Entity(Plugin = "crm", Key = KeyType.Uuid)]
public sealed partial record Lead(Id<Lead> Id, string Name);

// An offer on a deal: its owner, its stage and the commission only managers holding `sensitive` read; the CRM's lead
// it is made to, which takes its offers when it is deleted for good, and the lead that referred it, cleared then.
[Entity(Label = nameof(Name))]
public sealed partial record Offer(Id<Offer> Id, Id<Platform.User> OwnerId, string Name, OfferStage Stage, decimal? Commission,
    [Ref(OnDelete = OnDelete.Cascade)] Id<Lead> LeadId, [Ref(OnDelete = OnDelete.SetNull)] Id<Lead>? ReferrerId);

[Message] public sealed record ForwardRequest(string Id);
[Message] public sealed record Forwarded(bool Ok);

// A period of the clock: a quarter, its total, whether it still runs.
[Message] public sealed record Quarter(string Key, string Label, string Ends, decimal Total, bool Running);
[Message] public sealed record QuartersRequest;
[Message] public sealed record QuartersResponse(IReadOnlyList<Quarter> Quarters);

// A deal at a place: where it is and where it goes, its price, its district's outline (GeoJSON text) and how the map
// colours it.
[Message] public sealed record Deal(string Id, string Name, double Lat, double Lon, double ToLat, double ToLon,
    decimal Price, string Outline, bool Ours, string Group, string Stage, bool Flag, string Frame,
    string State); // State: new, still or gone
[Message] public sealed record DealsRequest(string Quarter, int Window, string Area, int Upto);
[Message] public sealed record DealsResponse(IReadOnlyList<Deal> Deals);

[Message] public sealed record DaySales(DateOnly Day, decimal Total);
[Message] public sealed record DaysRequest(string Quarter, int Upto);
[Message] public sealed record DaysResponse(IReadOnlyList<DaySales> Days, decimal Total);

// A session with an agent in a sidebar (catalog 4): its title, line, time, agent tile and section.
[Message] public sealed record Session(string Id, string Title, string Line, string When, string Icon, string Engine, string Section);
[Message] public sealed record SessionsRequest(string Q, string PageToken, int PageSize);
[Message] public sealed record SessionsResponse(IReadOnlyList<Session> Sessions, string NextPageToken);

// Someone in a session: a person (avatar) or an agent (icon, engine).
[Message] public sealed record Member(string Name, string Title, string Avatar, string Icon, string Engine);
[Message] public sealed record SessionRequest(string Id);
[Message] public sealed record SessionView(string Title, string Icon, string Engine, IReadOnlyList<Member> Members, IReadOnlyList<Member> Agents,
    IReadOnlyList<string> Rights);
[Message] public sealed record PostRequest(string Id, string To, string Text);
[Message] public sealed record Posted(bool Ok);
[Message] public sealed record SessionsParams(string? Id);

// Where a listing is (catalog 5): the columns of the listings board.
[Message] public enum ListingStage { Lead, Listed, Offer, Sold }

// A listing on the board: its stage and agent (the board's columns and lanes), a price, labels, a cover.
[Message] public sealed record Listing(string Id, string Title, string Line, ListingStage Stage, string Agent, string OwnerId,
    decimal Price, string Currency, IReadOnlyList<string> Labels, bool Signed, File? Cover, double Lat, double Lon,
    bool CanEdit);
[Message] public sealed record ListingsRequest(ListingStage Stage, string PageToken, int PageSize);
[Message] public sealed record ListingsResponse(IReadOnlyList<Listing> Listings, string NextPageToken);

// A stage as the plugin's members define it: the board's columns from a query.
[Message] public sealed record StageRow(ListingStage Id, string Name, string Tone, int Position, bool Folded, int Wip,
    string WipMode, bool Open, bool NeedsSigned);
[Message] public sealed record StagesResponse(IReadOnlyList<StageRow> Stages);

// An agent of the office: the board's lanes from a query.
[Message] public sealed record AgentRow(string Id, string Name);
[Message] public sealed record AgentsResponse(IReadOnlyList<AgentRow> Agents);

// A column's numbers: how many listings and their sum.
[Message] public sealed record StageTotal(ListingStage Stage, long Count, decimal Price);
[Message] public sealed record TotalsResponse(IReadOnlyList<StageTotal> Totals);

[Message] public sealed record MoveListingRequest(string Id, ListingStage Stage, string Agent, string Before, int Index,
    string Note);
[Message] public sealed record NewListingRequest(ListingStage Stage, string Agent);
[Message] public sealed record ListingStagesRequest;
[Message] public sealed record ListingAgentsRequest;
[Message] public sealed record ListingTotalsRequest;
[Message] public sealed record ListingRequest(string Id);
[Message] public sealed record PhotosRequest(string Id);
[Message] public sealed record ArchiveListingRequest(string Id);
[Message] public sealed record SetCoverRequest(string Id);
[Message] public sealed record DeletePhotoRequest(string Id);
[Message] public sealed record ListingView(string Title, File? Cover, bool CanEdit);

// A listing's photo: its file, caption and whether it is the cover.
[Message] public sealed record Photo(string Id, File File, string Caption, bool IsCover);
[Message] public sealed record PhotosResponse(IReadOnlyList<Photo> Photos);
[Message] public sealed record AddPhotosRequest(string Listing, IReadOnlyList<File> Files);
[Message] public sealed record MovePhotoRequest(string Id, string After, int Index);
[Message] public sealed record Done(bool Ok);
[Message] public sealed record ListingsParams(string? Listing);

// What a move by dialog passes to its dialog: the card and the column it was dropped in.
[Message] public sealed record WhyMoveParams(string Id, ListingStage Stage);

// A document of the firm (catalog 6): folders and files in one entity, a folder a row with `IsFolder` set, each in its
// parent folder (none: the root).
[Entity(Label = nameof(Name))]
public sealed partial record Document(Id<Document> Id, string Name, bool IsFolder, Id<Document>? Parent, File? File,
    Id<Platform.User> UpdatedBy, string Client, IReadOnlyList<string> Tags);

// An item of the file store as the documents query answers it: the stored document with what the store also shows (a
// folder's count, when and by whom it changed, where a search found it, whether the caller may change it).
[Message] public sealed record DocumentRow(Id<Document> Id, string Name, bool IsFolder, File? File, int Items, DateTimeOffset UpdatedAt,
    Id<Platform.User> UpdatedBy, string Client, IReadOnlyList<string> Tags, string Location, bool CanEdit);
// A folder by its key and name: a crumb of the path and a folder of Move to.
[Message] public sealed record Crumb(Id<Document> Id, string Name);
[Message] public sealed record DocumentsRequest(Id<Document>? Folder, string Q, string PageToken, int PageSize);
[Message] public sealed record DocumentsReply(IReadOnlyList<DocumentRow> Documents, IReadOnlyList<Crumb> Path, string NextPageToken);
[Message] public sealed record FoldersRequest(Id<Document>? Parent);
[Message] public sealed record FoldersReply(IReadOnlyList<Crumb> Folders);
// What happened to a document: who, what and when.
[Message] public sealed record DocumentEvent(Id<Platform.User> Actor, string What, DateTimeOffset At);
[Message] public sealed record DocumentHistoryRequest(Id<Document> Id);
[Message] public sealed record DocumentHistoryReply(IReadOnlyList<DocumentEvent> Events);
[Message] public sealed record FolderInfoRequest;
// Whether the caller may change the documents, and the line saying why not.
[Message] public sealed record FolderInfo(string Notice, bool CanEdit);
[Message] public sealed record AttachmentsRequest(string Client);
[Message] public sealed record AttachmentsReply(IReadOnlyList<DocumentRow> Attachments);
[Message] public sealed record AddDocumentsRequest(Id<Document>? Folder, string Client, IReadOnlyList<File> Files);
[Message] public sealed record NewFolderRequest(Id<Document>? Parent);
[Message] public sealed record MoveDocumentRequest(Id<Document> Id, Id<Document>? Folder);
[Message] public sealed record RenameDocumentRequest(Id<Document> Id, string Name);
[Message] public sealed record TrashDocumentRequest(Id<Document> Id);
[Message] public sealed record DocumentsParams(string? Client);

// What the rename dialog gets: the item.
[Message] public sealed record RenameParams(Id<Document> Id);

[Message] public sealed record AtlasParams(string? Quarter, int? Window, string? Then, string? Area, string? District, int? Upto);

public sealed class Quarters : Endpoint<QuartersRequest, QuartersResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The quarters, oldest first.").Ui().ReadOnly();
    public override Task<QuartersResponse> Handle(Ctx ctx, QuartersRequest req) => Task.FromResult(new QuartersResponse([]));
}

public sealed class Deals : Endpoint<DealsRequest, DealsResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The deals of a quarter.").Ui().ReadOnly();
    public override Task<DealsResponse> Handle(Ctx ctx, DealsRequest req) => Task.FromResult(new DealsResponse([]));
}

public sealed class Days : Endpoint<DaysRequest, DaysResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The revenue of a quarter by day.").Ui().ReadOnly();
    public override Task<DaysResponse> Handle(Ctx ctx, DaysRequest req) => Task.FromResult(new DaysResponse([], 0m));
}

public sealed class Sessions : Endpoint<SessionsRequest, SessionsResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The caller's sessions, newest first.").Ui().ReadOnly();
    public override Task<SessionsResponse> Handle(Ctx ctx, SessionsRequest req) => Task.FromResult(new SessionsResponse([], ""));
}

public sealed class Listings : Endpoint<ListingsRequest, ListingsResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The listings of a stage.").Ui().ReadOnly();
    public override Task<ListingsResponse> Handle(Ctx ctx, ListingsRequest req) => Task.FromResult(new ListingsResponse([], ""));
}

public sealed class ListingStages : Endpoint<ListingStagesRequest, StagesResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The stages of the listings board.").Ui().ReadOnly();
    public override Task<StagesResponse> Handle(Ctx ctx, ListingStagesRequest req) => Task.FromResult(new StagesResponse([]));
}

public sealed class ListingAgents : Endpoint<ListingAgentsRequest, AgentsResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("The agents of the office.").Ui().ReadOnly();
    public override Task<AgentsResponse> Handle(Ctx ctx, ListingAgentsRequest req) => Task.FromResult(new AgentsResponse([]));
}

public sealed class ListingTotals : Endpoint<ListingTotalsRequest, TotalsResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("How many listings each stage holds and their sum.").Ui().ReadOnly();
    public override Task<TotalsResponse> Handle(Ctx ctx, ListingTotalsRequest req) => Task.FromResult(new TotalsResponse([]));
}

public sealed class ListingHead : Endpoint<ListingRequest, ListingView>
{
    public override void Configure(EndpointOptions e) => e.Describe("A listing's head.").Ui().ReadOnly();
    public override Task<ListingView> Handle(Ctx ctx, ListingRequest req) => Task.FromResult(new ListingView("", null, false));
}

public sealed class Photos : Endpoint<PhotosRequest, PhotosResponse>
{
    public override void Configure(EndpointOptions e) => e.Describe("A listing's photos, the cover first.").Ui().ReadOnly();
    public override Task<PhotosResponse> Handle(Ctx ctx, PhotosRequest req) => Task.FromResult(new PhotosResponse([]));
}

public sealed class MoveListing : Endpoint<MoveListingRequest, Done>
{
    public override void Configure(EndpointOptions e) =>
        e.Describe("Moves a listing to a stage and an agent.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, MoveListingRequest req) => Task.FromResult(new Done(true));
}

public sealed class NewListing : Endpoint<NewListingRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Adds a listing to a stage.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, NewListingRequest req) => Task.FromResult(new Done(true));
}

public sealed class ArchiveListing : Endpoint<ArchiveListingRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Archives a listing.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, ArchiveListingRequest req) => Task.FromResult(new Done(true));
}

public sealed class AddPhotos : Endpoint<AddPhotosRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Adds uploaded photos to a listing.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, AddPhotosRequest req) => Task.FromResult(new Done(true));
}

public sealed class MovePhoto : Endpoint<MovePhotoRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Moves a photo after another.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, MovePhotoRequest req) => Task.FromResult(new Done(true));
}

public sealed class SetCover : Endpoint<SetCoverRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Makes a photo the listing's cover.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, SetCoverRequest req) => Task.FromResult(new Done(true));
}

public sealed class DeletePhoto : Endpoint<DeletePhotoRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Deletes a photo.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, DeletePhotoRequest req) => Task.FromResult(new Done(true));
}

public sealed class Documents : Endpoint<DocumentsRequest, DocumentsReply>
{
    public override void Configure(EndpointOptions e) => e.Describe("The documents of a folder, folders first, or those a search finds.").Ui().ReadOnly();
    public override Task<DocumentsReply> Handle(Ctx ctx, DocumentsRequest req) => Task.FromResult(new DocumentsReply([], [], ""));
}

public sealed class Folders : Endpoint<FoldersRequest, FoldersReply>
{
    public override void Configure(EndpointOptions e) => e.Describe("The folders in a folder, for Move to.").Ui().ReadOnly();
    public override Task<FoldersReply> Handle(Ctx ctx, FoldersRequest req) => Task.FromResult(new FoldersReply([]));
}

public sealed class DocumentHistory : Endpoint<DocumentHistoryRequest, DocumentHistoryReply>
{
    public override void Configure(EndpointOptions e) => e.Describe("A document's history, newest first.").Ui().ReadOnly();
    public override Task<DocumentHistoryReply> Handle(Ctx ctx, DocumentHistoryRequest req) => Task.FromResult(new DocumentHistoryReply([]));
}

public sealed class FolderInfoHead : Endpoint<FolderInfoRequest, FolderInfo>
{
    public override void Configure(EndpointOptions e) => e.Describe("Whether the caller may change the documents.").Ui().ReadOnly();
    public override Task<FolderInfo> Handle(Ctx ctx, FolderInfoRequest req) => Task.FromResult(new FolderInfo("", false));
}

public sealed class Attachments : Endpoint<AttachmentsRequest, AttachmentsReply>
{
    public override void Configure(EndpointOptions e) => e.Describe("A client's attachments.").Ui().ReadOnly();
    public override Task<AttachmentsReply> Handle(Ctx ctx, AttachmentsRequest req) => Task.FromResult(new AttachmentsReply([]));
}

public sealed class AddDocuments : Endpoint<AddDocumentsRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Adds uploaded files to a folder or to a client.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, AddDocumentsRequest req) => Task.FromResult(new Done(true));
}

public sealed class NewFolder : Endpoint<NewFolderRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Makes a folder in a folder.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, NewFolderRequest req) => Task.FromResult(new Done(true));
}

public sealed class MoveDocument : Endpoint<MoveDocumentRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Moves a document to a folder.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, MoveDocumentRequest req) => Task.FromResult(new Done(true));
}

public sealed class RenameDocument : Endpoint<RenameDocumentRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Renames a document.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, RenameDocumentRequest req) => Task.FromResult(new Done(true));
}

public sealed class TrashDocument : Endpoint<TrashDocumentRequest, Done>
{
    public override void Configure(EndpointOptions e) => e.Describe("Moves a document to the Trash.").Ui().Idempotency(IdempotencyMode.Optional);
    public override Task<Done> Handle(Ctx ctx, TrashDocumentRequest req) => Task.FromResult(new Done(true));
}

// The assistant of the sessions: it acts in delegated mode, for the person who wrote the turn it answers.
public static class Assistant
{
    public const string Name = "assistant";
    public const string Title = "Assistant";
}

/// <summary>A session (its id is its run's) and whom a message goes to; whose rights its run acts with: the speaker of
/// the turn ("Laura"), none while no one has written.</summary>
public sealed class SessionHead : Endpoint<SessionRequest, SessionView>
{
    public override void Configure(EndpointOptions e) => e.Describe("A session's head, members and agents.").Ui().ReadOnly();

    public override async Task<SessionView> Handle(Ctx ctx, SessionRequest req)
    {
        Member[] agents = [new Member(Assistant.Name, Assistant.Title, "", "sparkles", "")];
        if (req.Id == "") return new SessionView("", "", "", [], agents, []);
        var run = await ctx.Agents.Get(req.Id);
        string[] rights = run.Speaker is { } speaker ? [speaker.DisplayName] : [];
        return new SessionView("", "", "", [], agents, rights);
    }
}

/// <summary>Posts the caller's message. A new session starts the assistant in delegated mode with the caller its first
/// speaker; in an open one the message is forwarded in the caller's own request, so the turn that answers it acts for
/// them.</summary>
public sealed class Post : Endpoint<PostRequest, Posted>
{
    public override void Configure(EndpointOptions e) => e.Describe("Posts a message to a session.").Ui();

    public override async Task<Posted> Handle(Ctx ctx, PostRequest req)
    {
        if (req.Id == "")
            await ctx.Agents.Run(Assistant.Name, req.Text, new AgentRunOptions { Mode = AgentMode.Delegated, Session = true });
        else
            await ctx.Agents.Send(req.Id, req.Text);
        return new Posted(true);
    }
}

/// <summary>Copies an offer to the CRM as a lead. The call carries the caller's scopes: the assistant's runs reach this
/// endpoint (it needs <c>propose</c>), but hold only <c>crm:read</c> of the CRM, so its <c>UpdateLead</c> (a write)
/// refuses them with 403 <c>missing_scope</c>.</summary>
public sealed class Forward : Endpoint<ForwardRequest, Forwarded>
{
    public override void Configure(EndpointOptions e) => e.Describe("Copies an offer to the CRM as a lead.").Scopes(Scopes.Propose);

    public override async Task<Forwarded> Handle(Ctx ctx, ForwardRequest req)
    {
        await ctx.CallRaw("crm", "UpdateLead", new JsonObject { ["id"] = req.Id }.ToJsonString());
        return new Forwarded(true);
    }
}

public static class AtlasPlugin
{
    public static readonly ScreenKey<AtlasParams> Key = new("atlas");
    public static readonly ScreenKey<SessionsParams> SessionsKey = new("sessions");
    public static readonly ScreenKey<ListingsParams> ListingsKey = new("listings");
    public static readonly OverlayKey<WhyMoveParams> WhyMoveKey = new("why_move");
    public static readonly ScreenKey<DocumentsParams> DocumentsKey = new("documents");
    public static readonly OverlayKey<RenameParams> RenameKey = new("rename");

    public static Plugin Define() => Plugin.Create("atlas")
        .Title("Atlas")
        .Describe("The SDK conformance plugin of time travel and maps.")
        .Role(Roles.Manager)
        .Scope(Scopes.Propose)
        .Scope(Scopes.Sensitive)
        // the sessions screen offers every agent of the workspace the person may call
        .Capability(Capability.AgentsCall, "Its sessions screen offers every agent the person may call.")
        .CallsAgents("*")
        .DependsOn("crm", "UpdateLead")
        .Reads("crm", [new DependencyRead("lead", [new ReadField("id", "ref:crm.lead"), new ReadField("name", "string")])])
        .Entity<Offer>()
        .Access<Offer>(OfferAccess)
        .Entity<Document>()
        .Connection(Connection.Maps("maps").Title("Maps").Describe("The basemap of the deals."))
        .Agent(Assistant.Name, a => a.Title(Assistant.Title).Describe("Answers in a session with the rights of whoever wrote.")
            .Icon("sparkles").Session().Callers(Role.WorkspaceMember).Modes(AgentMode.Delegated)
            .Scopes(Scope.Read, Scopes.Propose).DependencyScopes("crm", "read").CallScopes(Scopes.Propose))
        .Endpoint<Quarters>()
        .Endpoint<Deals>()
        .Endpoint<Days>()
        .Endpoint<Sessions>()
        .Endpoint<SessionHead>()
        .Endpoint<Post>()
        .Endpoint<Forward>()
        .Endpoint<Listings>()
        .Endpoint<ListingStages>()
        .Endpoint<ListingAgents>()
        .Endpoint<ListingTotals>()
        .Endpoint<ListingHead>()
        .Endpoint<Photos>()
        .Endpoint<MoveListing>()
        .Endpoint<NewListing>()
        .Endpoint<ArchiveListing>()
        .Endpoint<AddPhotos>()
        .Endpoint<MovePhoto>()
        .Endpoint<SetCover>()
        .Endpoint<DeletePhoto>()
        .Endpoint<Documents>()
        .Endpoint<Folders>()
        .Endpoint<DocumentHistory>()
        .Endpoint<FolderInfoHead>()
        .Endpoint<Attachments>()
        .Endpoint<AddDocuments>()
        .Endpoint<NewFolder>()
        .Endpoint<MoveDocument>()
        .Endpoint<RenameDocument>()
        .Endpoint<TrashDocument>()
        .Ui(new PluginUi().Screen(AtlasScreen()).Screen(SessionsScreen()).Screen(ListingsScreen())
            .Screen(DocumentsScreen()));

    /// <summary>The owner and managers read and create offers; changing one, and marking it won (managers only), also
    /// needs <c>propose</c>; the commission reads for managers holding <c>sensitive</c>.</summary>
    private static void OfferAccess(Access<Offer> a)
    {
        var owner = a.Relation("owner", a.Column(o => o.OwnerId));
        a.Read(owner | Roles.Manager);
        a.Create(owner | Roles.Manager);
        a.Update(owner | Roles.Manager).Scope(Scopes.Propose);
        a.Guard(o => o.Stage).To(OfferStage.Won, Roles.Manager).Scope(Scopes.Propose);
        a.Mask(o => o.Commission, Roles.Manager).Scope(Scopes.Sensitive);
    }

    // Sessions with agents as a chat with an assistant: a sidebar of sessions (an agent tile, the time, sections, the
    // open one, a row menu, a search the endpoint answers, pages), the open session on the right (a head with a tile,
    // faces, whose rights its run acts with, a text button and a menu; a composer with whom it goes to); a phone opens
    // on the list.
    private static Screen SessionsScreen() => Screen.Build(SessionsKey, s =>
    {
        var id = s.Param(p => p.Id);
        var fresh = s.State("fresh", true, phone: false);
        var wide = s.State("wide", false);
        var q = s.State("q", "");
        var to = s.State("to", "");
        var rows = s.Query("sessions", Query.Call(Sessions.Ref).Arg(r => r.Q, q).Rows(r => r.Sessions).Paged().DebounceMs(300));
        var head = s.Query("session", Query.Call(SessionHead.Ref).Arg(r => r.Id, id.OrEmpty()).When(!id.Empty()));
        var agents = s.Query("agents", Query.Call(SessionHead.Ref).Arg(r => r.Id, id.OrEmpty()).Rows(r => r.Agents));
        var open = s.RowAction("open", rows, (a, r) => a.SetParam(id, r.Get<string?>(x => x.Id)));
        var rename = s.RowAction("rename", rows, (a, _) => a.Toast("Renamed"));
        var archive = s.RowAction("archive", rows, (a, _) => a.Toast("Archived"));
        var start = s.Action("start", a => a.SetParam(id, Ui.None<string?>()).Set(fresh, Ui.Lit(true)));
        var close = s.Action("close", a => a.SetParam(id, Ui.None<string?>()).Set(fresh, Ui.Lit(false)));
        var share = s.Action("share", a => a.Toast("Shared"));
        var send = s.Action("send", a => a.Call(Post.Ref, c => c.Arg(r => r.Id, id.OrEmpty()).Arg(r => r.To, Form.To()).Arg(r => r.Text, Form.Text())));
        s.Title("Sessions");
        return Ui.Split(
                Ui.Stack(
                    Ui.Header("Sessions").Icons(Ui.IconButton("plus", "New session", start)),
                    Ui.List(rows, r => r.Title)
                        .Subtitle(r => r.Line)
                        .Meta(r => r.When)
                        .Tile(r => r.Icon, r => r.Engine)
                        .Selected(id, r => r.Id)
                        .Section(r => r.Section)
                        .Search("Find a session")
                        .SearchState(q)
                        .RowActions(Ui.Menu(Ui.MenuItem("Rename", rename), Ui.MenuItem("Archive", archive)))
                        .Open(open)
                        .Empty("No sessions yet")),
                Ui.Stack(
                    Ui.Header(head.Field(h => h.Title))
                        .LeadingTile(head.Field(h => h.Icon), head.Field(h => h.Engine))
                        .Faces(head.Field(h => h.Members), "Members", share)
                        .Rights(head.Field(h => h.Rights))
                        .Button("Share", share)
                        .Menu(Ui.MenuItem("Rename", share))
                        .Expand()
                        .Close(close)
                        .Back("Sessions"),
                    Ui.Composer(send)
                        .Placeholder("Ask anything")
                        .To(Ui.Recipients(agents, f => f.Name, f => f.Title)
                            .Tile(f => f.Icon, f => f.Engine)
                            .Avatar(f => f.Avatar)
                            .Default(to)
                            .State(to)
                            .Title("To")))
                    .Visible(!id.Empty() | fresh.Eq(true)))
            .Fill()
            .Sidebar(280, min: 240, max: 400)
            .Expand(wide);
    });

    private static Screen AtlasScreen() => Screen.Build(Key, s =>
    {
        var quarter = s.Param(p => p.Quarter);
        var window = s.Param(p => p.Window);
        var then = s.Param(p => p.Then);
        var area = s.Param(p => p.Area);
        var district = s.Param(p => p.District);
        var upto = s.Param(p => p.Upto);
        var picked = s.State("picked", "");
        var on = s.State("on", "");
        var periods = s.Query("quarters", Query.Call(Quarters.Ref).Rows(r => r.Quarters));
        var list = s.Query("deals", Query.Call(Deals.Ref)
            .Arg(r => r.Quarter, quarter.OrEmpty())
            .Arg(r => r.Window, window.OrEmpty())
            .Arg(r => r.Area, area.OrEmpty())
            .Arg(r => r.Upto, upto.OrEmpty())
            .Rows(r => r.Deals));
        var stock = s.Query("stock", Query.Call(Deals.Ref).Arg(r => r.Quarter, on).Rows(r => r.Deals));
        var byDay = s.Query("days", Query.Call(Days.Ref)
            .Arg(r => r.Quarter, quarter.OrEmpty())
            .Arg(r => r.Upto, upto.OrEmpty())
            .Rows(r => r.Days));
        s.Title("Atlas");
        return Ui.Board()
            // a flow over a window, compared with a year before, cut at the running day
            .Half(Viz.Bar.Bar().Title("Top deals").Rows(list, ("name", d => d.Name), ("value", d => d.Price))
                .Time(Time.Flow(periods, x => x.Key, x => x.Label).At(quarter).Track(x => x.Total).Partial(x => x.Running)
                    .Date(x => x.Ends).Window(window).Compare(then).CompareBy(TimeCompare.Year).Upto(upto)
                    .Control(TimeControl.Brush).Grain(TimeGrain.Quarter)))
            // a level on a date, its change column against the column `key`
            .Half(Viz.Table.Grid().Title("Stock").Rows(stock, ("name", d => d.Name), ("value", d => d.Price))
                .Time(Time.State(periods, x => x.Key, x => x.Label).At(on).Date(x => x.Ends).Compare(then)
                    .CompareBy(TimeCompare.Previous).Key(1).Control(TimeControl.Stepper).Grain(TimeGrain.Month)))
            // the earlier period's line under the shown one
            .Half(Viz.Line.Line().Title("Revenue").Dates(byDay, x => x.Day).Values(byDay, x => x.Total)
                .Time(Time.Flow(periods, x => x.Key, x => x.Label).At(quarter).Partial(x => x.Running).Compare(then)
                    .CompareBy(TimeCompare.Year).Upto(upto).Control(TimeControl.Strip).Grain(TimeGrain.Quarter)))
            // the chart's own axis is the clock
            .Half(Viz.Bar.Column().Title("By day").Dates(byDay, x => x.Day).Values(byDay, x => x.Total)
                .Time(Time.Flow(periods, x => x.Key, x => x.Label).At(quarter).Control(TimeControl.Axis).Grain(TimeGrain.Day)))
            // the screen's clock
            .Half(Viz.Figure.Metric().Title("Revenue")
                .Value("value", byDay.Field(r => r.Total))
                .Value("caption", "this quarter")
                .Time(Time.Flow(periods, x => x.Key, x => x.Label).At(quarter).Control(TimeControl.Screen)))
            // dates still to come, on a map of places, hexagons, districts, sites and flows
            .Half(Viz.Geo.Map().Title("Pipeline").Connection("maps")
                .Option("view", new JsonObject { ["center"] = new JsonArray(-118.28, 33.97), ["zoom"] = 10 })
                .Layer(MapLayer.Points(list).Lat(d => d.Lat).Lon(d => d.Lon).Value(d => d.Price).Name(d => d.Name).Id(d => d.Id)
                    .Group(d => d.Group).Stage(d => d.Stage).Flag(d => d.Flag).Frame(d => d.Frame).Title("Deals")
                    .Option("size", true).Option("labels", 5).Option("fmt", "money").SelectState(picked))
                .Layer(MapLayer.Hex(list).Lat(d => d.Lat).Lon(d => d.Lon).Value(d => d.Price).Frame(d => d.Frame)
                    .Option("radius", 20).Option("steps", new JsonArray(1, 3, 6, 10)).Option("max", 12))
                .Layer(MapLayer.Regions(list).Shape(d => d.Outline).Value(d => d.Price).Name(d => d.Name).Id(d => d.Id)
                    .Group(d => d.Group).Frame(d => d.Frame).Option("mode", "diverging").Option("fmt", "money")
                    .SelectParam(district))
                .Layer(MapLayer.Marks(list).Lat(d => d.Lat).Lon(d => d.Lon).Value(d => d.Price).Name(d => d.Name).Id(d => d.Id)
                    .Frame(d => d.Frame).Option("shape", "square"))
                .Layer(MapLayer.Flows(list).From(d => d.Lat, d => d.Lon).To(d => d.ToLat, d => d.ToLon).Value(d => d.Price)
                    .Name(d => d.Name).Frame(d => d.Frame).Option("fmt", "money"))
                .Time(Time.Scheduled(periods, x => x.Key, x => x.Label).At(quarter).Partial(x => x.Running)
                    .Control(TimeControl.Slider).Grain(TimeGrain.Week)))
            // the change between two dates: rings, a drawn area, new and gone places, our share
            .Half(Viz.Geo.Map().Title("Changes").Connection("maps").Option("fmt", "money")
                .Layer(MapLayer.Rings(list).Lat(d => d.Lat).Lon(d => d.Lon).Name(d => d.Name)
                    .Option("distances", new JsonArray(1, 2, 3)).Option("unit", "mi"))
                .Layer(MapLayer.Area().Title("Drawn area").SelectParam(area))
                .Layer(MapLayer.Change(list).Lat(d => d.Lat).Lon(d => d.Lon).State(d => d.State).Value(d => d.Price)
                    .Name(d => d.Name).Id(d => d.Id).Frame(d => d.Frame)
                    .Option("labels", new JsonObject { ["new"] = "Listed", ["still"] = "Still listed", ["gone"] = "Sold" })
                    .SelectState(picked))
                .Layer(MapLayer.Share(list).Lat(d => d.Lat).Lon(d => d.Lon).Ours(d => d.Ours).Frame(d => d.Frame)
                    .Option("min", 3).Option("steps", new JsonArray(0.25, 0.5, 0.75)))
                .Layer(MapLayer.Points(list).Field("lat", d => d.Lat).Field("lon", d => d.Lon)
                    .Option("labels", new JsonObject { ["new"] = "Opened", ["still"] = "Open", ["gone"] = "Closed" }))
                .Time(Time.Flow(periods, x => x.Key, x => x.Label).At(quarter).Compare(then).CompareBy(TimeCompare.Previous)
                    .Control(TimeControl.Ruler).Grain(TimeGrain.Year)));
    });

    // The dialog of a move by dialog: a note, then the move (a refusal keeps it open, Cancel puts the card back).
    private static Overlay WhyMove() => Overlay.Dialog(WhyMoveKey, o =>
    {
        var id = o.Param(p => p.Id);
        var stage = o.Param(p => p.Stage);
        o.Title("Why does it move?");
        return o.Form(MoveListing.Ref,
            f =>
            {
                f.Textarea(r => r.Note, "Note");
                f.Cancel("Cancel");
            },
            "Move",
            (a, _) => a.CallForm(MoveListing.Ref, c => c.Arg(r => r.Id, id).Arg(r => r.Stage, stage)).Close());
    });

    // Listings (catalog 5): a board whose columns and lanes come from queries (editable as the member's roles and each
    // card say), a board of listed columns and fixed lanes whose move opens a dialog, the open listing's head and
    // photos (editable as the record says), and covers on a table, a list and a map.
    private static Screen ListingsScreen() => Screen.Build(ListingsKey, s =>
    {
        var openId = s.Param(p => p.Listing);
        s.Title("Listings");
        var rows = s.Query("listings", Query.Call(Listings.Ref).Rows(r => r.Listings).Paged());
        var stages = s.Query("stages", Query.Call(ListingStages.Ref).Rows(r => r.Stages));
        var agents = s.Query("agents", Query.Call(ListingAgents.Ref).Rows(r => r.Agents));
        var totals = s.Query("totals", Query.Call(ListingTotals.Ref).Rows(r => r.Totals));
        var record = s.Query("listing", Query.Call(ListingHead.Ref).Arg(r => r.Id, openId.OrEmpty()));
        var shots = s.Query("photos", Query.Call(Photos.Ref).Arg(r => r.Id, openId.OrEmpty()).Rows(r => r.Photos));
        var open = s.RowAction("open_listing", rows, (a, r) => a.SetParam(openId, r.Get<string?>(l => l.Id)));
        var moves = s.RowAction("move_listing", rows, (a, r) => a
            .Call(MoveListing.Ref, c => c
                .Arg(x => x.Id, r.Get(l => l.Id))
                .Arg(x => x.Stage, Moved.Column<ListingStage>())
                .Arg(x => x.Agent, Moved.Lane<string>())
                .Arg(x => x.Before, Moved.Before<string>())
                .Arg(x => x.Index, Moved.Index()))
            .OnError(e => e.ToastError()));
        // a move by dialog: the dialog asks for a note and makes the move
        var movesStage = s.RowAction("move_stage", rows, (a, r) => a
            .Open(WhyMoveKey, o => o.Arg(x => x.Id, r.Get(l => l.Id)).Arg(x => x.Stage, Moved.Column<ListingStage>())));
        s.Overlay(WhyMove());
        var add = s.Action("new_listing", a => a
            .Call(NewListing.Ref, c => c.Arg(x => x.Stage, Moved.Column<ListingStage>()).Arg(x => x.Agent, Moved.Lane<string>())));
        var archive = s.RowAction("archive_listing", rows, (a, r) => a
            .Call(ArchiveListing.Ref, c => c.Arg(x => x.Id, r.Get(l => l.Id))));
        var upload = s.Action("add_photos", a => a.Call(AddPhotos.Ref, c => c.Arg(x => x.Listing, openId.OrEmpty())));
        var reorder = s.RowAction("move_photo", shots, (a, r) => a
            .Call(MovePhoto.Ref, c => c
                .Arg(x => x.Id, r.Get(p => p.Id))
                .Arg(x => x.After, Moved.After<string>())
                .Arg(x => x.Index, Moved.Index())));
        var cover = s.RowAction("set_cover", shots, (a, r) => a.Call(SetCover.Ref, c => c.Arg(x => x.Id, r.Get(p => p.Id))));
        var delete = s.RowAction("delete_photo", shots, (a, r) => a
            .Confirm(Confirm.Danger("Delete this photo?"))
            .Call(DeletePhoto.Ref, c => c.Arg(x => x.Id, r.Get(p => p.Id))));
        return Ui.Stack(
            Ui.Kanban(rows, l => l.Id)
                .ColumnsFrom(l => l.Stage, Ui.ColumnsFrom(stages, x => x.Id, x => x.Name)
                    .Tone(x => x.Tone)
                    .Order(x => x.Position)
                    .Collapsed(x => x.Folded)
                    .Limit(x => x.Wip)
                    .LimitMode(x => x.WipMode)
                    .Add(x => x.Open))
                .LanesFrom(l => l.Agent, Ui.LanesFrom(agents, x => x.Id, x => x.Name))
                .Accepts(r => (!Ui.ColumnField((StageRow x) => x.NeedsSigned).Eq(Ui.Lit(true))).Or(r.Get(l => l.Signed).Eq(Ui.Lit(true))),
                    "Needs a signed agreement.")
                .Totals(totals, t => t.Stage, t => t.Count)
                .TotalsMoneyIn((StageTotal t) => t.Price, "USD")
                .PageBy((ListingsRequest r) => r.Stage, 20)
                .Card(c => c
                    .Title(l => l.Title)
                    .Subtitle(l => l.Line)
                    .Money(l => l.Price, l => l.Currency)
                    .Badge(l => l.Labels)
                    .Member(l => l.OwnerId)
                    .Cover(l => l.Cover)
                    .CoverIcon("building-2")
                    .Editable(l => l.CanEdit))
                .Open(open)
                .Moves(moves)
                .Add(add)
                .Menu(_ => [Ui.MenuItem("Archive listing", archive).Danger().When(Ui.CallerHasRole(Roles.Manager).Eq(true))])
                .Empty("No listings here")
                .Editable(Ui.CallerHasRole(Roles.Manager, Role.WorkspaceAdmin)),
            Ui.Kanban(rows, l => l.Id)
                .Columns(l => l.Stage,
                    Ui.Column(ListingStage.Lead, "Lead").Collapsed(),
                    Ui.Column(ListingStage.Listed, "Listed").Limit(8),
                    Ui.Column(ListingStage.Offer, "Under offer").Tone(Tone.Attention).Limit(3, LimitMode.Block),
                    Ui.Column(ListingStage.Sold, "Sold").Tone(Tone.Ok).NoAdd()
                        .Accepts((Row<Listing> r) => r.Get(l => l.Stage).Eq(ListingStage.Offer), "Sold only from Under offer."))
                .Lanes(l => l.Agent, Ui.Lane("ana", "Ana"), Ui.Lane("bo", "Bo").Collapsed())
                .FixedLanes()
                .Card(c => c.Title(l => l.Title).Cover(l => l.Cover).CoverInitials())
                .Moves(movesStage),
            Ui.Stack(
                    Ui.RecordHeader(record.Field(v => v.Title))
                        .Cover(record.Field(v => v.Cover))
                        .CoverIcon("building-2"),
                    Ui.Gallery(shots, p => p.Id, p => p.File)
                        .Caption(p => p.Caption)
                        .Cover(p => p.IsCover)
                        .CoverAction(cover)
                        .CoverLabel("Set as cover")
                        .Upload(upload, (AddPhotosRequest r) => r.Files)
                        .UploadLabel("Add photos")
                        .Reorder(reorder)
                        .Actions(_ => [Ui.MenuItem("Delete", delete).Icon("trash-2").Danger()])
                        .Empty("No photos yet")
                        .Help("The cover shows on the board, in lists and on the map.")
                        .Editable(record.Field(v => v.CanEdit)))
                .Visible(!openId.Empty()),
            Ui.Table(rows)
                .Col(l => l.Title, "Listing")
                .WithCover(l => l.Cover)
                .CoverInitials()
                .Money(l => l.Price, "Price", l => l.Currency)
                .Open(open)
                .Compact(r => r.View(r.Get(l => l.Title)).Cover(l => l.Cover).CoverIcon("building-2")),
            Ui.List(rows, l => l.Title)
                .Subtitle(l => l.Line)
                .Cover(l => l.Cover)
                .CoverIcon("building-2")
                .Open(open),
            Viz.Geo.Map().Title("Listings").Connection("maps")
                .Layer(MapLayer.Points(rows)
                    .Lat(l => l.Lat)
                    .Lon(l => l.Lon)
                    .Id(l => l.Id)
                    .Cover(l => l.Cover)
                    .Popup(l => l.Title)
                    .PopupSubtitle(l => l.Line)
                    .PopupOpen(open)
                    .PopupCoverIcon("building-2")));
    });

    // The dialog of Rename: the new name, then the call.
    private static Overlay Rename() => Overlay.Dialog(RenameKey, o =>
    {
        var id = o.Param(p => p.Id);
        o.Title("Rename");
        return o.Form(RenameDocument.Ref,
            f =>
            {
                f.Text(r => r.Name, "Name");
                f.Cancel("Cancel");
            },
            "Rename",
            (a, _) => a.CallForm(RenameDocument.Ref, c => c.Arg(r => r.Id, id)).Close());
    });

    // Documents (catalog 6): a file store with every option (folders and their crumbs and counts, list and grid,
    // columns, uploads and New folder into the open folder, moves by drag and Move to, rename and a bulk Move to Trash,
    // the details' fields and history, search, editable as the folder info and each row say, with a notice), and a
    // client's attachments: a flat, compact store.
    private static Screen DocumentsScreen() => Screen.Build(DocumentsKey, s =>
    {
        var client = s.Param(p => p.Client);
        s.Title("Documents");
        var docs = s.Query("documents", Query.Call(Documents.Ref).Rows(r => r.Documents).Paged());
        var picker = s.Query("folders", Query.Call(Folders.Ref).Rows(r => r.Folders));
        var history = s.Query("document_history", Query.Call(DocumentHistory.Ref).Rows(r => r.Events));
        var info = s.Query("folder_info", Query.Call(FolderInfoHead.Ref));
        var attached = s.Query("attachments", Query.Call(Attachments.Ref).Arg(r => r.Client, client.OrEmpty()).Rows(r => r.Attachments));
        var upload = s.Action("add_documents", a => a.Call(AddDocuments.Ref, c => c.Arg(x => x.Folder, Moved.Folder<Id<Document>?>())));
        var folder = s.Action("new_folder", a => a.Call(NewFolder.Ref, c => c.Arg(x => x.Parent, Moved.Folder<Id<Document>?>())));
        var moves = s.RowAction("move_document", docs, (a, r) => a
            .Call(MoveDocument.Ref, c => c.Arg(x => x.Id, r.Get(d => d.Id)).Arg(x => x.Folder, Moved.Folder<Id<Document>?>()))
            .OnError(e => e.ToastError()));
        var renames = s.RowAction("rename_document", docs, (a, r) => a.Open(RenameKey, o => o.Arg(x => x.Id, r.Get(d => d.Id))));
        s.Overlay(Rename());
        var trash = s.RowAction("trash_document", docs, (a, r) => a
            .Confirm(Confirm.Danger("Move to Trash?"))
            .Call(TrashDocument.Ref, c => c.Arg(x => x.Id, r.Get(d => d.Id))));
        var attach = s.Action("add_attachments", a => a.Call(AddDocuments.Ref, c => c.Arg(x => x.Client, client.OrEmpty())));
        var detach = s.RowAction("remove_attachment", attached, (a, r) => a
            .Confirm(Confirm.Danger("Remove this attachment?"))
            .Call(TrashDocument.Ref, c => c.Arg(x => x.Id, r.Get(d => d.Id))));
        return Ui.Stack(
            Ui.Files(docs, d => d.Id, d => d.Name)
                .File(d => d.File)
                .Folder(d => d.IsFolder, (DocumentsRequest r) => r.Folder, (DocumentsReply r) => r.Path)
                .Count(d => d.Items)
                .ColumnAs(d => d.UpdatedAt, "Modified", f => f.Date())
                .ColumnAs(d => d.UpdatedBy, "Modified by", f => f.Member())
                .Upload(upload, (AddDocumentsRequest r) => r.Files)
                .UploadLabel("Upload")
                .NewFolder(folder)
                .Moves(moves)
                .Picker(picker, (FoldersRequest r) => r.Parent, f => f.Id, f => f.Name)
                .Actions(_ =>
                [
                    Ui.FileAction("Rename…", renames).Icon("pencil").Shortcut("F2"),
                    Ui.FileAction("Move to Trash", trash).Icon("trash-2").Shortcut("Delete").Danger().Bulk(),
                ])
                .Detail(d => d.Client, "Client")
                .Detail(d => d.Tags, "Tags")
                .History(history, (DocumentHistoryRequest r) => r.Id, e => e.Actor, e => e.What, e => e.At)
                .Search((DocumentsRequest r) => r.Q, d => d.Location)
                .Views(FilesView.List, FilesView.Grid)
                .Notice(info.Field(i => i.Notice))
                .Editable(info.Field(i => i.CanEdit))
                .RowEditable(d => d.CanEdit)
                .Compact()
                .Empty("This folder is empty")
                .Help("Drop files here to upload them to this folder"),
            Ui.Files(attached, d => d.Id, d => d.Name)
                .File(d => d.File)
                .ColumnAs(d => d.UpdatedAt, "Added", f => f.Date())
                .Upload(attach, (AddDocumentsRequest r) => r.Files)
                .UploadLabel("Attach files")
                .Actions(_ => [Ui.FileAction("Remove", detach).Icon("trash-2").Danger()])
                .Compact()
                .Empty("No attachments yet"));
    });
}

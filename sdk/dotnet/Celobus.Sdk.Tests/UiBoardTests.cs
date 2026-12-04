// The builders of catalog 5 (a board, a gallery, covers): the JSON each one writes (the shape of
// crates/descriptor/src/ui.rs), the parts written only when declared, and the errors of a part declared too early.
using System.Text.Json.Nodes;
using Celobus.Sdk.Ui;
using U = Celobus.Sdk.Ui.Ui;

namespace Celobus.Sdk.Tests;

[Message] public enum DealStage { Lead, Proposal, Won }

[Message]
public sealed record BoardDeal(
    string Id, string Title, string Line, DealStage Stage, string Owner, string OwnerId, decimal Amount, string Currency,
    IReadOnlyList<string> Labels, bool Signed, File? Cover, DateOnly Due, Status State, Status? Hold, string Face,
    double Lat, double Lon);

[Message] public sealed record BoardDealsRequest(DealStage Stage, string PageToken, int PageSize);
[Message] public sealed record BoardDealsResponse(IReadOnlyList<BoardDeal> Deals, string NextPageToken);
[Message] public sealed record BoardStage(DealStage Id, string Name, bool NeedsQuote);
[Message] public sealed record BoardTotal(DealStage Stage, long Count, decimal Amount, string Currency);
[Message] public sealed record BoardMoveRequest(string Id, DealStage Stage, string Owner, string Before, string After, int Index);
[Message] public sealed record BoardPhoto(string Id, File File, string Caption, bool IsCover);
[Message] public sealed record BoardPhotosRequest(IReadOnlyList<File> Files);
[Message] public sealed record BoardRecord(string Title, File? Cover);

[Message] public sealed record BoardWhyParams(string Id, DealStage Stage);

public sealed class BoardMove : Endpoint<BoardMoveRequest, BoardRecord>
{
    public override void Configure(EndpointOptions e) => e.Ui();
    public override Task<BoardRecord> Handle(Ctx ctx, BoardMoveRequest req) => throw new NotSupportedException();
}

public class UiBoardTests
{
    private static readonly Q<BoardDealsResponse, BoardDeal> Deals = new("deals");
    private static readonly Q<BoardDealsResponse, BoardStage> Stages = new("stages");
    private static readonly Q<BoardDealsResponse, BoardTotal> Totals = new("totals");
    private static readonly Q<BoardDealsResponse, BoardPhoto> Photos = new("photos");
    private static readonly Q<BoardRecord, BoardRecord> Record = new("record");
    private static readonly ActionRef Open = new("open");
    private static readonly ActionRef Move = new("move");
    private static readonly ActionRef Add = new("add");
    private static readonly ActionRef Archive = new("archive");

    private static JsonNode J(object x) => UiJson.Of(x, new UiWriter())!;

    private static void Same(string expected, JsonNode? actual) =>
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse(expected), actual), actual?.ToJsonString());

    [Fact]
    public void DropValuesAndTheTargetColumnsField()
    {
        Same("""{"move":"column"}""", J(Moved.Column<DealStage>()));
        Same("""{"move":"lane"}""", J(Moved.Lane<string>()));
        Same("""{"move":"before"}""", J(Moved.Before<string>()));
        Same("""{"move":"after"}""", J(Moved.After<string>()));
        Same("""{"move":"index"}""", J(Moved.Index()));
        Same("""{"column":"needs_quote"}""", J(U.ColumnField((BoardStage s) => s.NeedsQuote)));
        var chain = new Chain().Call(BoardMove.Ref, c => c
            .Arg(r => r.Stage, Moved.Column<DealStage>())
            .Arg(r => r.Owner, Moved.Lane<string>())
            .Arg(r => r.Index, Moved.Index()));
        Same("""
            [{"call":{"endpoint":"BoardMove","args":[{"field":"stage","value":{"move":"column"}},
              {"field":"owner","value":{"move":"lane"}},{"field":"index","value":{"move":"index"}}]}}]
            """, J(chain.ToAction("move"))["steps"]);
    }

    [Fact]
    public void EditableRolesAndAMoveByDialog()
    {
        var manager = new Role("manager");
        var board = U.Kanban(Deals, d => d.Id)
            .Columns(d => d.Stage, U.Column(DealStage.Lead, "Lead"),
                U.Column(DealStage.Won, "Won").Accepts((Row<BoardDeal> _) => U.CallerHasRole(manager).Eq(true), "Managers only."))
            .Card(c => c.Title(d => d.Title).Editable(d => d.Signed))
            .Menu(_ => [U.MenuItem("Archive", Archive).When(U.CallerHasRole(manager, Role.WorkspaceAdmin).Eq(true))])
            .Editable(U.CallerHasRole(Role.WorkspaceAdmin));
        var k = J(board)["kanban"]!;
        Same("\"signed\"", k["card"]!["editable"]);
        Same("""{"role":["workspace.admin"]}""", k["editable"]);
        Same("""{"eq":[{"role":["manager","workspace.admin"]},{"lit":true}]}""", k["menu"]![0]!["visible"]);
        Same("""{"role":["manager"]}""", k["columns"]!["list"]![1]!["accepts"]![0]!["when"]!["eq"]![0]);
        Same("""{"role":["manager"]}""",
            J(U.Gallery(Photos, p => p.Id, p => p.File).Editable(U.CallerHasRole(manager)))["gallery"]!["editable"]);
        Same("""{"data":{"query":"stage","field":"needs_quote"}}""",
            J(U.Kanban(Deals, d => d.Id).Editable(new Q<BoardStage, BoardStage>("stage").Field(s => s.NeedsQuote)))["kanban"]!["editable"]);
        var why = new OverlayKey<BoardWhyParams>("why");
        var chain = new Chain().Open(why, o => o.Arg(p => p.Id, U.RowValue((BoardDeal d) => d.Id))
            .Arg(p => p.Stage, Moved.Column<DealStage>()));
        Same("""
            [{"open":{"overlay":"why","args":[{"field":"id","value":{"row":"id"}},
              {"field":"stage","value":{"move":"column"}}]}}]
            """, J(chain.ToAction("move_why"))["steps"]);
    }

    [Fact]
    public void BoardOfListedColumnsAndLanes()
    {
        var board = U.Kanban(Deals, d => d.Id)
            .Lanes(d => d.Owner, U.Lane("ana", "Ana").Tone(Tone.Neutral), U.Lane("bo", "Bo").Collapsed())
            .FixedLanes()
            .Columns(d => d.Stage,
                U.Column(DealStage.Lead, "Lead").Collapsed(),
                U.Column(DealStage.Proposal, "Proposal").Limit(5),
                U.Column(DealStage.Won, "Won").Tone(Tone.Ok).Limit(2, LimitMode.Block).NoAdd()
                    .Accepts((Row<BoardDeal> r) => r.Get(d => d.Signed).Eq(true), "Needs a signed quote."))
            .Card(c => c.Title(d => d.Title).Cover(d => d.Cover).CoverInitials())
            .Open(Open).Moves(Move);
        Same("""
            {"kanban":{"query":"deals","key":"id",
              "columns":{"by":"stage","list":[
                {"value":"lead","label":"Lead","collapsed":true},
                {"value":"proposal","label":"Proposal","limit":{"max":5}},
                {"value":"won","label":"Won","tone":"ok","limit":{"max":2,"mode":"block"},"add":false,
                 "accepts":[{"when":{"eq":[{"row":"signed"},{"lit":true}]},"reason":"Needs a signed quote."}]}]},
              "lanes":{"by":"owner","fixed":true,"list":[
                {"value":"ana","label":"Ana","tone":"neutral"},{"value":"bo","label":"Bo","collapsed":true}]},
              "card":{"title":"title","cover":"cover","cover_fallback":{"initials":true}},
              "open":"open","move":"move"}}
            """, J(board));
        // lanes declared again keep `fixed`; a bare board has a card with an empty title and nothing else
        var again = U.Kanban(Deals, d => d.Id).Lanes(d => d.Owner, U.Lane("ana", "Ana")).FixedLanes()
            .Lanes(d => d.Owner, U.Lane("bo", "Bo"));
        Same("""{"by":"owner","list":[{"value":"bo","label":"Bo"}],"fixed":true}""", J(again)["kanban"]!["lanes"]);
        Same("""{"kanban":{"query":"deals","key":"id","columns":{"by":""},"card":{"title":""}}}""", J(U.Kanban(Deals, d => d.Id)));
        // fixed lanes before any lanes do nothing
        Assert.Null(J(U.Kanban(Deals, d => d.Id).FixedLanes())["kanban"]!["lanes"]);
    }

    [Fact]
    public void BoardFromQueriesWithEveryPart()
    {
        var board = U.Kanban(Deals, d => d.Id)
            .ColumnsFrom(d => d.Stage, U.ColumnsFrom(Stages, s => s.Id, s => s.Name)
                .Tone(s => s.Name).Order(s => s.Id).Collapsed(s => s.NeedsQuote).Limit(s => s.Id).LimitMode(s => s.Name)
                .Add(s => s.NeedsQuote))
            .LanesFrom(d => d.Owner, U.LanesFrom(Stages, s => s.Name, s => s.Name))
            .Accepts(r => U.Not(U.ColumnField((BoardStage s) => s.NeedsQuote).Eq(true)).Or(r.Get(d => d.Signed).Eq(true)),
                "Needs a signed quote.")
            .Totals(Totals, t => t.Stage, t => t.Count)
            .TotalsMoney((BoardTotal t) => t.Amount, t => t.Currency)
            .PageBy((BoardDealsRequest r) => r.Stage, 20)
            .Card(c => c
                .Title(d => d.Title)
                .Subtitle(d => d.Line)
                .Field(d => d.Owner)
                .FieldAs(d => d.Due, f => f.Date())
                .Money(d => d.Amount, d => d.Currency)
                .MoneyIn(d => d.Amount, "EUR")
                .Status(d => d.State, (Status.Placed, Tone.Ok), (Status.OnHold, Tone.Attention))
                .Status(d => d.Hold)
                .Badge(d => d.Labels)
                .Avatar(d => d.Face)
                .Cover(d => d.Cover)
                .CoverIcon("building-2"))
            .Open(Open).Moves(Move).Add(Add)
            .Menu(_ => [U.MenuItem("Archive", Archive).Danger()])
            .Empty("No deals here");
        Same("""
            {"kanban":{"query":"deals","key":"id",
              "columns":{"by":"stage","from":{"query":"stages","value":"id","label":"name","tone":"name","order":"id",
                "collapsed":"needs_quote","limit":"id","limit_mode":"name","add":"needs_quote"}},
              "lanes":{"by":"owner","from":{"query":"stages","value":"name","label":"name"}},
              "accepts":[{"when":{"or":[{"not":{"eq":[{"column":"needs_quote"},{"lit":true}]}},{"eq":[{"row":"signed"},{"lit":true}]}]},
                "reason":"Needs a signed quote."}],
              "totals":{"query":"totals","value":"stage","count":"count","sum":"amount","format":{"money":{"currency":"currency"}}},
              "page":{"arg":"stage","size":20},
              "card":{"title":"title","subtitle":"line",
                "fields":[{"field":"owner"},{"field":"due","format":{"date":{}}},
                  {"field":"amount","format":{"money":{"currency":"currency"}}},{"field":"amount","format":{"money":{"code":"EUR"}}}],
                "badges":[{"field":"state","tones":{"placed":"ok","on_hold":"attention"}},{"field":"hold"},{"field":"labels"}],
                "avatar":"face","cover":"cover","cover_fallback":{"icon":"building-2"}},
              "open":"open","move":"move","add":"add",
              "menu":[{"label":"Archive","action":"archive","danger":true}],
              "empty":"No deals here"}}
            """, J(board));
    }

    [Fact]
    public void TotalsSumsAndTheirOrder()
    {
        var sum = U.Kanban(Deals, d => d.Id).Totals(Totals, t => t.Stage, t => t.Count)
            .TotalsMoneyIn((BoardTotal t) => t.Amount, "USD").TotalsSum((BoardTotal t) => t.Count);
        // a plain sum takes an earlier format away
        Same("""{"query":"totals","value":"stage","count":"count","sum":"count"}""", J(sum)["kanban"]!["totals"]);
        var early = Assert.Throws<InvalidOperationException>(() => U.Kanban(Deals, d => d.Id).TotalsSum((BoardTotal t) => t.Amount));
        Assert.Contains(".Totals(q, value, count)", early.Message);
    }

    [Fact]
    public void CatalogTextsOfABoardJoinTheCatalog()
    {
        var board = U.Kanban(Deals, d => d.Id)
            .Columns(d => d.Stage,
                U.Column(DealStage.Lead, U.Text("deals.lead", "Lead"))
                    .Accepts((Row<BoardDeal> r) => r.Get(d => d.Signed).Eq(true), U.Text("deals.signed", "Needs a signed quote.")))
            .Empty(U.Text("deals.empty", "No deals here"));
        var w = new UiWriter();
        var json = UiJson.Of(board, w)!;
        Same("""{"key":"deals.lead"}""", json["kanban"]!["columns"]!["list"]![0]!["label"]);
        Assert.Equal("Lead", w.Texts["deals.lead"]);
        Assert.Equal("Needs a signed quote.", w.Texts["deals.signed"]);
        Assert.Equal("No deals here", w.Texts["deals.empty"]);
    }

    [Fact]
    public void GalleryWithEverySlot()
    {
        var gallery = U.Gallery(Photos, p => p.Id, p => p.File)
            .Caption(p => p.Caption)
            .Cover(p => p.IsCover)
            .CoverAction(new ActionRef("set_cover"))
            .CoverLabel("Set as cover")
            .Upload(new ActionRef("add_photos"), (BoardPhotosRequest r) => r.Files)
            .UploadLabel("Add photos")
            .Reorder(new ActionRef("move_photo"))
            .Actions(_ => [U.MenuItem("Delete", new ActionRef("delete")).Icon("trash-2").Danger()])
            .Empty("No photos yet")
            .Help("The cover shows on the board.");
        Same("""
            {"gallery":{"query":"photos","key":"id","file":"file","caption":"caption",
              "cover":{"field":"is_cover","action":"set_cover","label":"Set as cover"},
              "upload":{"action":"add_photos","files":"files","label":"Add photos"},
              "reorder":"move_photo",
              "actions":[{"label":"Delete","action":"delete","danger":true,"icon":"trash-2"}],
              "empty":"No photos yet","help":"The cover shows on the board."}}
            """, J(gallery));
        // the bare gallery; an upload label before the upload is dropped
        Same("""{"gallery":{"query":"photos","key":"id","file":"file"}}""",
            J(U.Gallery(Photos, p => p.Id, p => p.File).UploadLabel("Add photos")));
        Assert.Throws<InvalidOperationException>(() => U.Gallery(Photos, p => p.Id, p => p.File).CoverAction(Open));
        Assert.Throws<InvalidOperationException>(() => U.Gallery(Photos, p => p.Id, p => p.File).CoverLabel("Set"));
    }

    [Fact]
    public void CoversOnTablesListsHeadersAndMaps()
    {
        var table = U.Table(Deals)
            .Col(d => d.Title, "Deal")
            .WithCover(d => d.Cover)
            .Col(d => d.Owner, "Owner")
            .CoverIcon("building-2")
            .Compact(r => r.View(r.Get(d => d.Title)).Cover(d => d.Cover).CoverInitials());
        Same("""
            {"table":{"query":"deals","columns":[
              {"field":"title","title":"Deal","cover":"cover","cover_fallback":{"icon":"building-2"}},
              {"field":"owner","title":"Owner"}],
              "compact":{"title":{"row":"title"},"cover":"cover","cover_fallback":{"initials":true}}}}
            """, J(table));
        // a fallback without a cover column goes nowhere
        Same("""{"table":{"query":"deals","columns":[{"field":"title","title":"Deal"}]}}""",
            J(U.Table(Deals).Col(d => d.Title, "Deal").CoverInitials()));
        Same("""{"list":{"query":"deals","title":"title","cover":"cover","cover_fallback":{"initials":true}}}""",
            J(U.List(Deals, d => d.Title).Cover(d => d.Cover).CoverInitials()));
        Same("""{"title":{"row":"title"},"cover":"cover","cover_fallback":{"icon":"home"}}""",
            J(U.RowView<BoardDeal>(U.RowValue((BoardDeal d) => d.Title)).Cover(d => d.Cover).CoverIcon("home")));
        Same("""
            {"record_header":{"title":{"data":{"query":"record","field":"title"}},
              "cover":{"data":{"query":"record","field":"cover"}},"cover_fallback":{"initials":true}}}
            """, J(U.RecordHeader(Record.Field(r => r.Title)).Cover(Record.Field(r => r.Cover)).CoverInitials()));

        var map = Viz.Geo.Map().Layer(MapLayer.Points(Deals).Lat(d => d.Lat).Lon(d => d.Lon).Cover(d => d.Cover)
            .Popup(d => d.Title).PopupSubtitle(d => d.Line).PopupOpen(Open).PopupCoverInitials());
        Same("""
            [{"type":"points","query":"deals","fields":{"lat":"lat","lon":"lon","cover":"cover"},
              "popup":{"title":"title","subtitle":"line","open":"open","cover_fallback":{"initials":true}}}]
            """, J(map)["viz"]!["layers"]);
        var early = Assert.Throws<InvalidOperationException>(() => MapLayer.Points(Deals).PopupSubtitle(d => d.Line));
        Assert.Contains(".Popup(title)", early.Message);
    }
}

// Catalog revision 5: the board (`Ui.Kanban`), the gallery
// (`Ui.Gallery`), the drop values of `Moved` and `Ui.ColumnField`, and covers on the places a record is drawn
// (`.Cover(..)` on a list, a row view, a record header, a card; `.WithCover(..)` on a table's first column; a map
// layer's `.Cover(..)` with its popup).
//
//   var moveDeal = s.RowAction("move_deal", deals, (a, r) => a
//       .Call(MoveDeal.Ref, c => c.Arg(x => x.Id, r.Get(d => d.Id))
//           .Arg(x => x.Stage, Moved.Column<Stage>())
//           .Arg(x => x.Before, Moved.Before<string>()))
//       .OnError(e => e.ToastError()));
//   Ui.Kanban(deals, d => d.Id)
//       .Columns(d => d.Stage,
//           Ui.Column(Stage.Lead, "Lead").Collapsed(),
//           Ui.Column(Stage.Proposal, "Proposal").Limit(5),
//           Ui.Column(Stage.Won, "Won").Tone(Tone.Ok).NoAdd()
//               .Accepts((Row<Deal> r) => r.Get(d => d.Signed).Eq(true), "Needs a signed quote."))
//       .Card(c => c.Title(d => d.Title).Money(d => d.Amount, d => d.Currency).Cover(d => d.Cover))
//       .Open(openDeal).Moves(moveDeal);
using System.Linq.Expressions;
using System.Text.Json.Nodes;

namespace Celobus.Sdk.Ui;

// ---------------------------------------------------------------------------------------------- drop values

/// <summary>
/// Where a card, an image or a file was dropped: values a board's <c>.Moves(..)</c> action reads (the first five), its
/// <c>.Add(..)</c> action and its rules (<c>Column</c>, <c>Lane</c>), a gallery's <c>.Reorder(..)</c> action
/// (<c>Before</c>, <c>After</c>, <c>Index</c>) and a file store's move, upload and New folder actions (<c>Folder</c>).
/// The type argument is the type of the field the value goes into.
/// </summary>
public static class Moved
{
    /// <summary>The target column's value: a value of the board's column field (<c>Moved.Column&lt;Stage&gt;()</c>).</summary>
    public static Val<T> Column<T>() => new("move", "column");

    /// <summary>The target lane's value: a value of the board's lane field.</summary>
    public static Val<T> Lane<T>() => new("move", "lane");

    /// <summary>The key of the card (or image) it now sits after; empty at the start.</summary>
    public static Val<T> Before<T>() => new("move", "before");

    /// <summary>The key of the card (or image) it now sits before; empty at the end.</summary>
    public static Val<T> After<T>() => new("move", "after");

    /// <summary>Its 0-based place among the loaded cards (or images) where it landed.</summary>
    public static Val<int> Index() => new("move", "index");

    /// <summary>
    /// The folder a file store's items go to (catalog 6): the target folder row's or crumb's key in its <c>.Moves(..)</c>
    /// action (empty for the root), the open folder (or the folder the files were dropped on) in its upload and New
    /// folder actions. <typeparamref name="T"/> is the type of the store's key.
    /// </summary>
    public static Val<T> Folder<T>() => new("move", "folder");
}

// ---------------------------------------------------------------------------------------------- covers

internal static class CoverFallback
{
    public static UiObj Icon(string icon) => new() { ["icon"] = icon };

    public static UiObj Initials() => new() { ["initials"] = true };
}

public sealed partial class TableNode<TRow>
{
    /// <summary>
    /// The row's image before the value of the column just added, which must be the first: a single <c>File</c> row
    /// field (catalog 5).
    /// </summary>
    public TableNode<TRow> WithCover(Expression<Func<TRow, Celobus.Sdk.File?>> field) => LastColumn("cover", FieldPath.Of(field));

    private TableNode<TRow> SetCoverFallback(UiObj fallback)
    {
        if (_columns.Cast<UiObj>().FirstOrDefault(c => c["cover"] is not null) is { } column) column["cover_fallback"] = fallback;
        return this;
    }

    /// <summary>Where the cover has no image: this icon of the kit (when not set: <c>image</c>).</summary>
    public TableNode<TRow> CoverIcon(string icon) => SetCoverFallback(CoverFallback.Icon(icon));

    /// <summary>Where the cover has no image: the initials of the row's title.</summary>
    public TableNode<TRow> CoverInitials() => SetCoverFallback(CoverFallback.Initials());
}

public sealed partial class ListNode<TRow>
{
    /// <summary>The row's image: a single <c>File</c> row field (catalog 5).</summary>
    public ListNode<TRow> Cover(Expression<Func<TRow, Celobus.Sdk.File?>> field)
    {
        Body["cover"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>Where the cover has no image: this icon of the kit (when not set: <c>image</c>).</summary>
    public ListNode<TRow> CoverIcon(string icon)
    {
        Body["cover_fallback"] = CoverFallback.Icon(icon);
        return this;
    }

    /// <summary>Where the cover has no image: the initials of the row's title.</summary>
    public ListNode<TRow> CoverInitials()
    {
        Body["cover_fallback"] = CoverFallback.Initials();
        return this;
    }
}

public sealed partial class RowView<TRow>
{
    /// <summary>The row's image: a single <c>File</c> row field (catalog 5).</summary>
    public RowView<TRow> Cover(Expression<Func<TRow, Celobus.Sdk.File?>> field)
    {
        _o["cover"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>Where the cover has no image: this icon of the kit (when not set: <c>image</c>).</summary>
    public RowView<TRow> CoverIcon(string icon)
    {
        _o["cover_fallback"] = CoverFallback.Icon(icon);
        return this;
    }

    /// <summary>Where the cover has no image: the initials of the title.</summary>
    public RowView<TRow> CoverInitials()
    {
        _o["cover_fallback"] = CoverFallback.Initials();
        return this;
    }
}

public sealed partial class RecordHeaderNode
{
    /// <summary>The record's image: a value holding a single <c>File</c> (<c>q.Field(p =&gt; p.Cover)</c>; catalog 5).</summary>
    public RecordHeaderNode Cover(Val<Celobus.Sdk.File?> value)
    {
        Body["cover"] = Val<Celobus.Sdk.File?>.Json(value);
        return this;
    }

    /// <summary>Where the cover has no image: this icon of the kit (when not set: <c>image</c>).</summary>
    public RecordHeaderNode CoverIcon(string icon)
    {
        Body["cover_fallback"] = CoverFallback.Icon(icon);
        return this;
    }

    /// <summary>Where the cover has no image: the initials of the title.</summary>
    public RecordHeaderNode CoverInitials()
    {
        Body["cover_fallback"] = CoverFallback.Initials();
        return this;
    }
}

public sealed partial class MapLayerSpec<TRow>
{
    private UiObj? _popup;

    /// <summary>A single <c>File</c> field: the place's image in its popup (a <c>points</c> layer; catalog 5).</summary>
    public MapLayerSpec<TRow> Cover(Expression<Func<TRow, Celobus.Sdk.File?>> field) => Field("cover", field);

    /// <summary>
    /// A popup over a picked place (a <c>points</c> layer; catalog 5): its cover (<c>.Cover(..)</c>), this title, a
    /// subtitle (<c>.PopupSubtitle(..)</c>) and an Open button (<c>.PopupOpen(..)</c>).
    /// </summary>
    public MapLayerSpec<TRow> Popup<T>(Expression<Func<TRow, T>> title)
    {
        _popup = new UiObj { ["title"] = FieldPath.Of(title) };
        return this;
    }

    private MapLayerSpec<TRow> SetPopup(string key, object value)
    {
        if (_popup is null) throw new InvalidOperationException("declare the popup first: .Popup(title)");
        _popup[key] = value;
        return this;
    }

    /// <summary>The popup's line under its title.</summary>
    public MapLayerSpec<TRow> PopupSubtitle<T>(Expression<Func<TRow, T>> field) => SetPopup("subtitle", FieldPath.Of(field));

    /// <summary>The popup's Open button runs this action with the place's row.</summary>
    public MapLayerSpec<TRow> PopupOpen(ActionRef action) => SetPopup("open", action.Name);

    /// <summary>Where the popup's cover has no image: this icon of the kit (when not set: <c>image</c>).</summary>
    public MapLayerSpec<TRow> PopupCoverIcon(string icon) => SetPopup("cover_fallback", CoverFallback.Icon(icon));

    /// <summary>Where the popup's cover has no image: the initials of its title.</summary>
    public MapLayerSpec<TRow> PopupCoverInitials() => SetPopup("cover_fallback", CoverFallback.Initials());
}

// ---------------------------------------------------------------------------------------------- kanban

/// <summary>How a board's column treats its limit (<see cref="KanbanGroup.Limit"/>).</summary>
public enum LimitMode
{
    /// <summary>Past the limit the column's head shows the excess (<c>6 / 5</c>); drops are still taken (the default).</summary>
    Warn,
    /// <summary>Once full the column refuses drops and its <c>+</c>.</summary>
    Block,
}

/// <summary>A listed column (or lane) of a board: <see cref="Ui.Column{T}"/>, <see cref="Ui.Lane{T}"/>.</summary>
public sealed class KanbanGroup : IUiJson
{
    private readonly UiObj _o = new();
    private readonly List<object> _accepts;

    internal KanbanGroup(JsonNode? value, Txt label)
    {
        _o["value"] = value;
        _o["label"] = label;
        _accepts = _o.List("accepts", true);
    }

    /// <summary>The head's mark.</summary>
    public KanbanGroup Tone(Tone tone)
    {
        _o["tone"] = UiJson.Name(tone);
        return this;
    }

    /// <summary>Drawn folded (a narrow rail with its name and count) until the viewer opens it.</summary>
    public KanbanGroup Collapsed()
    {
        _o["collapsed"] = true;
        return this;
    }

    /// <summary>
    /// A column meant to hold at most <paramref name="max"/> cards: past it the head shows the excess (<c>6 / 5</c>);
    /// with <see cref="LimitMode.Block"/>, once full it refuses drops and its <c>+</c>. Columns only.
    /// </summary>
    public KanbanGroup Limit(int max, LimitMode mode = LimitMode.Warn)
    {
        var limit = new UiObj { ["max"] = max };
        if (mode == LimitMode.Block) limit["mode"] = "block";
        _o["limit"] = limit;
        return this;
    }

    /// <summary>No <c>+</c> in this column, though the board has <c>.Add(..)</c>. Columns only.</summary>
    public KanbanGroup NoAdd()
    {
        _o["add"] = false;
        return this;
    }

    /// <summary>
    /// A rule a drop into this column must pass: <paramref name="when"/> reads the card as it is now
    /// (<c>(Row&lt;Deal&gt; r) =&gt; r.Get(d =&gt; d.Signed).Eq(true)</c>) and <c>Moved.Lane&lt;T&gt;()</c>;
    /// <paramref name="reason"/> is shown on the column when it fails. Columns only.
    /// </summary>
    public KanbanGroup Accepts<TRow>(Func<Row<TRow>, Cond> when, Txt reason)
    {
        _accepts.Add(new UiObj { ["when"] = when(new Row<TRow>()), ["reason"] = reason });
        return this;
    }

    JsonNode IUiJson.ToJson(UiWriter w) => _o.ToJson(w);
}

/// <summary>
/// Columns (or lanes) read from a query's rows (<see cref="Ui.ColumnsFrom"/>, <see cref="Ui.LanesFrom"/>):
/// fields of <typeparamref name="TS"/>, the query's row.
/// </summary>
public sealed class KanbanGroupsFrom<TS> : IUiJson
{
    private readonly UiObj _o = new();

    internal KanbanGroupsFrom(string query, string value, string label)
    {
        _o["query"] = query;
        _o["value"] = value;
        _o["label"] = label;
    }

    private KanbanGroupsFrom<TS> Set(string key, LambdaExpression field)
    {
        _o[key] = FieldPath.Of(field);
        return this;
    }

    /// <summary>A string field holding a tone's name (<c>ok</c>, <c>attention</c>, <c>danger</c>, <c>neutral</c>).</summary>
    public KanbanGroupsFrom<TS> Tone(Expression<Func<TS, string>> field) => Set("tone", field);

    /// <summary>An int field the columns are sorted by (else the rows' order).</summary>
    public KanbanGroupsFrom<TS> Order<T>(Expression<Func<TS, T>> field) => Set("order", field);

    /// <summary>A bool field: drawn folded.</summary>
    public KanbanGroupsFrom<TS> Collapsed(Expression<Func<TS, bool>> field) => Set("collapsed", field);

    /// <summary>Columns only: an int field, the most cards the column is meant to hold (0: no limit).</summary>
    public KanbanGroupsFrom<TS> Limit<T>(Expression<Func<TS, T>> field) => Set("limit", field);

    /// <summary>Columns only: a string field, <c>warn</c> (the default) or <c>block</c>.</summary>
    public KanbanGroupsFrom<TS> LimitMode(Expression<Func<TS, string>> field) => Set("limit_mode", field);

    /// <summary>Columns only: a bool field; the column offers <c>+</c> only when it is true.</summary>
    public KanbanGroupsFrom<TS> Add(Expression<Func<TS, bool>> field) => Set("add", field);

    JsonNode IUiJson.ToJson(UiWriter w) => _o.ToJson(w);
}

/// <summary>A field shown on a board's card; it takes a format (<c>f =&gt; f.Date()</c>, <see cref="Formats"/>).</summary>
public sealed class KanbanCardField : IFormatted, IUiJson
{
    internal UiObj Obj { get; } = new();

    internal KanbanCardField(string field) { Obj["field"] = field; }

    JsonNode IUiJson.ToJson(UiWriter w) => Obj.ToJson(w);
}

/// <summary>A board's card (<see cref="KanbanNode{TRow}.Card"/>): fields of the row; the client lays it out.</summary>
public sealed class KanbanCard<TRow> : IUiJson
{
    private readonly UiObj _o = new();
    private readonly List<object> _fields;
    private readonly List<object> _badges;

    internal KanbanCard()
    {
        _o["title"] = "";
        _fields = _o.List("fields", true);
        _badges = _o.List("badges", true);
    }

    /// <summary>The card's title.</summary>
    public KanbanCard<TRow> Title<T>(Expression<Func<TRow, T>> field)
    {
        _o["title"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>The line under the title.</summary>
    public KanbanCard<TRow> Subtitle<T>(Expression<Func<TRow, T>> field)
    {
        _o["subtitle"] = FieldPath.Of(field);
        return this;
    }

    private KanbanCard<TRow> Push(KanbanCardField field)
    {
        _fields.Add(field);
        return this;
    }

    /// <summary>A field as text (at most 4 fields).</summary>
    public KanbanCard<TRow> Field<T>(Expression<Func<TRow, T>> field) => Push(new KanbanCardField(FieldPath.Of(field)));

    /// <summary>A field in a format of the kit: <c>.FieldAs(d =&gt; d.Due, f =&gt; f.Date())</c>.</summary>
    public KanbanCard<TRow> FieldAs<T>(Expression<Func<TRow, T>> field, Func<KanbanCardField, KanbanCardField> format) =>
        Push(format(new KanbanCardField(FieldPath.Of(field))));

    /// <summary>A decimal amount in the currency of another field of the row.</summary>
    public KanbanCard<TRow> Money<T>(Expression<Func<TRow, T>> field, Expression<Func<TRow, string>> currency)
    {
        var f = new KanbanCardField(FieldPath.Of(field));
        f.Obj["format"] = Formats.Money(FieldPath.Of(currency), null);
        return Push(f);
    }

    /// <summary>A decimal amount in this ISO 4217 currency.</summary>
    public KanbanCard<TRow> MoneyIn<T>(Expression<Func<TRow, T>> field, string code)
    {
        var f = new KanbanCardField(FieldPath.Of(field));
        f.Obj["format"] = Formats.Money(null, code);
        return Push(f);
    }

    private KanbanCard<TRow> Badge(string field, UiObj? tones)
    {
        var o = new UiObj { ["field"] = field };
        if (tones is not null) o["tones"] = tones;
        _badges.Add(o);
        return this;
    }

    /// <summary>An enum field as a status chip with a tone per value (at most 3 badges).</summary>
    public KanbanCard<TRow> Status<TEnum>(Expression<Func<TRow, TEnum>> field, params (TEnum Value, Tone Tone)[] tones)
        where TEnum : struct, Enum => Badge(FieldPath.Of(field), tones.Length > 0 ? UiJson.Tones(tones) : null);

    /// <summary>The same over an optional enum field.</summary>
    public KanbanCard<TRow> Status<TEnum>(Expression<Func<TRow, TEnum?>> field, params (TEnum Value, Tone Tone)[] tones)
        where TEnum : struct, Enum => Badge(FieldPath.Of(field), tones.Length > 0 ? UiJson.Tones(tones) : null);

    /// <summary>A field as a chip (a list of strings as tags; at most 3 badges).</summary>
    public KanbanCard<TRow> Badge<T>(Expression<Func<TRow, T>> field) => Badge(FieldPath.Of(field), null);

    /// <summary>A member id, drawn as their avatar.</summary>
    public KanbanCard<TRow> Member<T>(Expression<Func<TRow, T>> field)
    {
        _o["member"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>A picture URL or initials, drawn as an avatar.</summary>
    public KanbanCard<TRow> Avatar<T>(Expression<Func<TRow, T>> field)
    {
        _o["avatar"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>The card's image: a single <c>File</c> field.</summary>
    public KanbanCard<TRow> Cover(Expression<Func<TRow, Celobus.Sdk.File?>> field)
    {
        _o["cover"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>Where the cover has no image: this icon of the kit (when not set: <c>image</c>).</summary>
    public KanbanCard<TRow> CoverIcon(string icon)
    {
        _o["cover_fallback"] = CoverFallback.Icon(icon);
        return this;
    }

    /// <summary>Where the cover has no image: the initials of the card's title.</summary>
    public KanbanCard<TRow> CoverInitials()
    {
        _o["cover_fallback"] = CoverFallback.Initials();
        return this;
    }

    /// <summary>
    /// A bool field of the card: whether the member may change it (the plugin answers it per row, e.g. the deal's
    /// owner or a manager). Unless it is true, the card does not move (no drag, Move to) and its menu keeps only the
    /// items whose action calls and opens nothing.
    /// </summary>
    public KanbanCard<TRow> Editable(Expression<Func<TRow, bool>> field)
    {
        _o["editable"] = FieldPath.Of(field);
        return this;
    }

    JsonNode IUiJson.ToJson(UiWriter w) => _o.ToJson(w);
}

/// <summary>
/// A board (catalog 5, <see cref="Ui.Kanban"/>): the rows of a query as cards in columns. Give it its columns
/// (<c>.Columns(..)</c> or <c>.ColumnsFrom(..)</c>) and its card (<c>.Card(..)</c>); <c>.Moves(..)</c> makes it a board
/// cards are moved on.
/// </summary>
public sealed class KanbanNode<TRow> : Node
{
    private readonly List<object> _accepts;
    private UiObj? _lanes;
    private UiObj? _totals;

    internal KanbanNode(string query, string key) : base("kanban")
    {
        Body["query"] = query;
        Body["key"] = key;
        Body["columns"] = new UiObj { ["by"] = "" };
        _accepts = Body.List("accepts", true);
        Body["card"] = new KanbanCard<TRow>();
    }

    private static UiObj Groups(string by, IEnumerable<KanbanGroup>? list, IUiJson? from)
    {
        var o = new UiObj { ["by"] = by };
        if (list is not null) o.List("list", true).AddRange(list);
        if (from is not null) o["from"] = from;
        return o;
    }

    /// <summary>The columns, listed in order: <paramref name="by"/> is the card's field whose value puts it in a column.</summary>
    public KanbanNode<TRow> Columns<T>(Expression<Func<TRow, T>> by, params KanbanGroup[] columns)
    {
        Body["columns"] = Groups(FieldPath.Of(by), columns, null);
        return this;
    }

    /// <summary>The columns from a query's rows (<c>Ui.ColumnsFrom(..)</c>): <paramref name="by"/> is the card's field whose value puts it in a column.</summary>
    public KanbanNode<TRow> ColumnsFrom<T, TS>(Expression<Func<TRow, T>> by, KanbanGroupsFrom<TS> from)
    {
        Body["columns"] = Groups(FieldPath.Of(by), null, from);
        return this;
    }

    private KanbanNode<TRow> SetLanes(UiObj lanes)
    {
        if (_lanes?["fixed"] is true) lanes["fixed"] = true;
        _lanes = lanes;
        Body["lanes"] = lanes;
        return this;
    }

    /// <summary>Swimlanes, listed in order: <paramref name="by"/> is the card's second field, each value a band across the columns.</summary>
    public KanbanNode<TRow> Lanes<T>(Expression<Func<TRow, T>> by, params KanbanGroup[] lanes) =>
        SetLanes(Groups(FieldPath.Of(by), lanes, null));

    /// <summary>Swimlanes from a query's rows (<c>Ui.LanesFrom(..)</c>).</summary>
    public KanbanNode<TRow> LanesFrom<T, TS>(Expression<Func<TRow, T>> by, KanbanGroupsFrom<TS> from) =>
        SetLanes(Groups(FieldPath.Of(by), null, from));

    /// <summary>Cards never change lane: a drop moves them between the columns of their own lane (declare the lanes first).</summary>
    public KanbanNode<TRow> FixedLanes()
    {
        if (_lanes is not null) _lanes["fixed"] = true;
        return this;
    }

    /// <summary>
    /// A rule every target column applies to a drop: <paramref name="when"/> reads the card (<c>r.Get(..)</c>),
    /// <c>Moved.Column&lt;T&gt;()</c>, <c>Moved.Lane&lt;T&gt;()</c> and, with columns from a query,
    /// <c>Ui.ColumnField(..)</c>; <paramref name="reason"/> is shown where it fails.
    /// </summary>
    public KanbanNode<TRow> Accepts(Func<Row<TRow>, Cond> when, Txt reason)
    {
        _accepts.Add(new UiObj { ["when"] = when(new Row<TRow>()), ["reason"] = reason });
        return this;
    }

    /// <summary>
    /// The column heads' numbers from a query with one row per column: its <paramref name="value"/> (the column's) and
    /// <paramref name="count"/>; a sum with <c>.TotalsSum(..)</c>, <c>.TotalsMoneyIn(..)</c> or <c>.TotalsMoney(..)</c>.
    /// </summary>
    public KanbanNode<TRow> Totals<TRes, TT, TV, TC>(Q<TRes, TT> query, Expression<Func<TT, TV>> value, Expression<Func<TT, TC>> count)
    {
        _totals = new UiObj { ["query"] = query.Name, ["value"] = FieldPath.Of(value), ["count"] = FieldPath.Of(count) };
        Body["totals"] = _totals;
        return this;
    }

    private KanbanNode<TRow> TotalsWith(string sum, UiObj? format)
    {
        if (_totals is null) throw new InvalidOperationException("declare the totals first: .Totals(q, value, count)");
        _totals["sum"] = sum;
        _totals["format"] = format;
        return this;
    }

    /// <summary>A sum per column in the totals' rows, as a number (<c>.TotalsSum((StageTotal t) =&gt; t.Amount)</c>).</summary>
    public KanbanNode<TRow> TotalsSum<TT, TS>(Expression<Func<TT, TS>> sum) => TotalsWith(FieldPath.Of(sum), null);

    /// <summary>A sum per column in the totals' rows, an amount in this ISO 4217 currency.</summary>
    public KanbanNode<TRow> TotalsMoneyIn<TT, TS>(Expression<Func<TT, TS>> sum, string code) =>
        TotalsWith(FieldPath.Of(sum), Formats.Money(null, code));

    /// <summary>A sum per column in the totals' rows, an amount in the currency of another field of those rows.</summary>
    public KanbanNode<TRow> TotalsMoney<TT, TS>(Expression<Func<TT, TS>> sum, Expression<Func<TT, string>> currency) =>
        TotalsWith(FieldPath.Of(sum), Formats.Money(FieldPath.Of(currency), null));

    /// <summary>
    /// Per-column reads of the <c>Paged()</c> query: <paramref name="arg"/>, a field of its request, gets the column's
    /// value (<c>.PageBy((ListDealsRequest r) =&gt; r.Stage, 20)</c>); <paramref name="size"/> cards a page (1 to 100).
    /// </summary>
    public KanbanNode<TRow> PageBy<TReq, T>(Expression<Func<TReq, T>> arg, int size)
    {
        Body["page"] = new UiObj { ["arg"] = FieldPath.Of(arg), ["size"] = size };
        return this;
    }

    /// <summary>The card: <c>c =&gt; c.Title(d =&gt; d.Title).Subtitle(..).Money(..).Cover(..)</c>.</summary>
    public KanbanNode<TRow> Card(Func<KanbanCard<TRow>, KanbanCard<TRow>> card)
    {
        Body["card"] = card(new KanbanCard<TRow>());
        return this;
    }

    /// <summary>What a click or Enter on a card runs, with the card's row.</summary>
    public KanbanNode<TRow> Open(ActionRef action)
    {
        Body["open"] = action.Name;
        return this;
    }

    /// <summary>
    /// What a drop runs, with the card's row and <see cref="Moved"/>'s values; without it the board is read-only. A move
    /// that needs input (a reason, an assignee) is a move by dialog: an action that calls nothing and ends by opening an
    /// overlay with the move values as its params (<c>a.Open(MoveLead, o =&gt; o.Arg(p =&gt; p.Stage,
    /// Moved.Column&lt;Stage&gt;()))</c>). The card stays where it was dropped while the overlay is open; a call of the
    /// overlay's action that succeeds before it closes makes the move, and anything else (Cancel, Esc, a refusal) puts
    /// the card back.
    /// </summary>
    public KanbanNode<TRow> Moves(ActionRef action)
    {
        Body["move"] = action.Name;
        return this;
    }

    /// <summary>A <c>+</c> in each column (and lane) runs this; <c>Moved.Column&lt;T&gt;()</c> and <c>Moved.Lane&lt;T&gt;()</c> say where.</summary>
    public KanbanNode<TRow> Add(ActionRef action)
    {
        Body["add"] = action.Name;
        return this;
    }

    /// <summary>The card's <c>…</c> menu (<c>r =&gt; new[] { Ui.MenuItem(..) }</c>; Move to is the client's own).</summary>
    public KanbanNode<TRow> Menu(Func<Row<TRow>, IEnumerable<MenuItem>> items)
    {
        Body.List("menu", true).AddRange(items(new Row<TRow>()));
        return this;
    }

    /// <summary>What an empty column says.</summary>
    public KanbanNode<TRow> Empty(Txt text)
    {
        Body["empty"] = text;
        return this;
    }

    /// <summary>
    /// Whether the member may change the board: a bool value (a field of an answer, <c>q.Field(d =&gt; d.CanEdit)</c>;
    /// a param; <c>Ui.CallerHasRole(..)</c>). Unless it is true, the board is read-only: no drag, Move to or <c>+</c>,
    /// and the card's menu keeps only the items whose action calls and opens nothing. The endpoints still decide; this
    /// spares a member controls they may not use. Per card: <c>.Card(c =&gt; c.Editable(..))</c>.
    /// </summary>
    public KanbanNode<TRow> Editable(Val<bool> editable)
    {
        Body["editable"] = editable;
        return this;
    }
}

// ---------------------------------------------------------------------------------------------- gallery

/// <summary>
/// A record's images (catalog 5, <see cref="Ui.Gallery"/>): the client shows them and its viewer; every write is one of
/// the plugin's actions.
/// </summary>
public sealed class GalleryNode<TRow> : Node
{
    private UiObj? _cover;
    private UiObj? _upload;

    internal GalleryNode(string query, string key, string file) : base("gallery")
    {
        Body["query"] = query;
        Body["key"] = key;
        Body["file"] = file;
    }

    /// <summary>A string field: the image's caption.</summary>
    public GalleryNode<TRow> Caption(Expression<Func<TRow, string>> field)
    {
        Body["caption"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>A bool field marking the cover, drawn first as a large tile.</summary>
    public GalleryNode<TRow> Cover(Expression<Func<TRow, bool>> field)
    {
        _cover = new UiObj { ["field"] = FieldPath.Of(field) };
        Body["cover"] = _cover;
        return this;
    }

    private GalleryNode<TRow> SetCover(string key, object value)
    {
        if (_cover is null) throw new InvalidOperationException("declare the cover field first: .Cover(field)");
        _cover[key] = value;
        return this;
    }

    /// <summary>The action the client's Set as cover control runs, with the image's row.</summary>
    public GalleryNode<TRow> CoverAction(ActionRef action) => SetCover("action", action.Name);

    /// <summary>The Set as cover control's label.</summary>
    public GalleryNode<TRow> CoverLabel(Txt label) => SetCover("label", label);

    /// <summary>
    /// Uploads: each file goes up as it is picked, then <paramref name="action"/> runs once with their ids in
    /// <paramref name="files"/>, a <c>File</c> or <c>List&lt;File&gt;</c> field of the request of its first call
    /// (<c>.Upload(addPhotos, (AddPhotosRequest r) =&gt; r.Files)</c>).
    /// </summary>
    public GalleryNode<TRow> Upload<TReq, T>(ActionRef action, Expression<Func<TReq, T>> files)
    {
        _upload = new UiObj { ["action"] = action.Name, ["files"] = FieldPath.Of(files) };
        Body["upload"] = _upload;
        return this;
    }

    /// <summary>The upload button's label (declare the upload first).</summary>
    public GalleryNode<TRow> UploadLabel(Txt label)
    {
        if (_upload is not null) _upload["label"] = label;
        return this;
    }

    /// <summary>What a drop in a new place runs, with the image's row and <c>Moved.Before&lt;T&gt;()</c>, <c>After&lt;T&gt;()</c>, <c>Index()</c>.</summary>
    public GalleryNode<TRow> Reorder(ActionRef action)
    {
        Body["reorder"] = action.Name;
        return this;
    }

    /// <summary>The plugin's actions on an image (<c>r =&gt; new[] { Ui.MenuItem(..) }</c>, at most 8): the tile's menu and the viewer's bar.</summary>
    public GalleryNode<TRow> Actions(Func<Row<TRow>, IEnumerable<MenuItem>> items)
    {
        Body.List("actions", true).AddRange(items(new Row<TRow>()));
        return this;
    }

    /// <summary>What an empty gallery says.</summary>
    public GalleryNode<TRow> Empty(Txt text)
    {
        Body["empty"] = text;
        return this;
    }

    /// <summary>A line under the grid.</summary>
    public GalleryNode<TRow> Help(Txt text)
    {
        Body["help"] = text;
        return this;
    }

    /// <summary>
    /// Whether the member may change the images: a bool value (a field of an answer, a param,
    /// <c>Ui.CallerHasRole(..)</c>). Unless it is true, the gallery is read-only: no upload, reorder or Set as cover,
    /// and only the actions that call and open nothing; the viewer and Download stay.
    /// </summary>
    public GalleryNode<TRow> Editable(Val<bool> editable)
    {
        Body["editable"] = editable;
        return this;
    }
}

public static partial class Ui
{
    /// <summary>
    /// A board (catalog 5): the rows of a read-only query as cards, <paramref name="key"/> the field that names a card.
    /// Give it its columns (<c>.Columns(..)</c> or <c>.ColumnsFrom(..)</c>) and its card (<c>.Card(..)</c>);
    /// <c>.Moves(..)</c> makes it a board cards are moved on.
    /// </summary>
    public static KanbanNode<TRow> Kanban<TRes, TRow, TK>(Q<TRes, TRow> rows, Expression<Func<TRow, TK>> key) =>
        new(rows.Name, FieldPath.Of(key));

    /// <summary>A column of a board: a value of its column field (an enum's value, a string, a bool, a number) and the column's name.</summary>
    public static KanbanGroup Column<T>(T value, Txt label) => new(UiJson.Literal(value), label);

    /// <summary>A lane of a board: a value of its lane field and the lane's name (a lane takes <c>.Tone(..)</c> and <c>.Collapsed()</c>).</summary>
    public static KanbanGroup Lane<T>(T value, Txt label) => Column(value, label);

    /// <summary>
    /// The columns as the rows of a query (stages the plugin's members define): each row's <paramref name="value"/>
    /// (of the board's column field) and <paramref name="label"/>.
    /// </summary>
    public static KanbanGroupsFrom<TS> ColumnsFrom<TRes, TS, TV, TL>(Q<TRes, TS> rows, Expression<Func<TS, TV>> value,
        Expression<Func<TS, TL>> label) => new(rows.Name, FieldPath.Of(value), FieldPath.Of(label));

    /// <summary>The lanes as the rows of a query: each row's <paramref name="value"/> (of the board's lane field) and <paramref name="label"/>.</summary>
    public static KanbanGroupsFrom<TS> LanesFrom<TRes, TS, TV, TL>(Q<TRes, TS> rows, Expression<Func<TS, TV>> value,
        Expression<Func<TS, TL>> label) => ColumnsFrom(rows, value, label);

    /// <summary>
    /// A field of the target column's row, in a board's rules when its columns come from a query
    /// (<c>Ui.ColumnField((StageRow s) =&gt; s.NeedsQuote)</c>).
    /// </summary>
    public static Val<T> ColumnField<TRow, T>(Expression<Func<TRow, T>> field) => new("column", FieldPath.Of(field));

    /// <summary>
    /// A record's images (catalog 5): the rows of a read-only query, <paramref name="key"/> the field naming an image,
    /// <paramref name="file"/> its single <c>File</c>. The client shows them and its viewer; every write is one of the
    /// plugin's actions.
    /// </summary>
    public static GalleryNode<TRow> Gallery<TRes, TRow, TK>(Q<TRes, TRow> rows, Expression<Func<TRow, TK>> key,
        Expression<Func<TRow, Celobus.Sdk.File?>> file) => new(rows.Name, FieldPath.Of(key), FieldPath.Of(file));
}

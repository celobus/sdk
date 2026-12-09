// Catalog revision 6: the file store (`Ui.Files`), its actions (`Ui.FileAction`)
// and the drop value `Moved.Folder<T>()`. Folders are the plugin's rows; every write is one of its actions.
//
//   var moveDoc = s.RowAction("move_document", docs, (a, r) => a
//       .Call(MoveDocument.Ref, c => c.Arg(x => x.Id, r.Get(d => d.Id)).Arg(x => x.Folder, Moved.Folder<Guid>()))
//       .OnError(e => e.ToastError()));
//   Ui.Files(docs, d => d.Id, d => d.Name)
//       .File(d => d.File)
//       .Folder(d => d.IsFolder, (DocumentsRequest r) => r.Folder, (DocumentsReply r) => r.Path).Count(d => d.Items)
//       .ColumnAs(d => d.UpdatedAt, "Modified", f => f.Date())
//       .Upload(addDocs, (AddDocumentsRequest r) => r.Files).NewFolder(newFolder).Moves(moveDoc)
//       .Picker(folders, (FoldersRequest r) => r.Parent, f => f.Id, f => f.Name)
//       .Actions(r => new[] { Ui.FileAction("Rename…", rename).Icon("pencil").Shortcut("F2") });
using System.Linq.Expressions;
using System.Text.Json.Nodes;

namespace Celobus.Sdk.Ui;

/// <summary>The views of a file store (<see cref="FilesNode{TRow}.Views"/>).</summary>
public enum FilesView
{
    /// <summary>Rows with the extra columns.</summary>
    List,
    /// <summary>Tiles; images drawn by their 320 px preview.</summary>
    Grid,
}

/// <summary>A column of a file store's list or a field of its details panel; it takes a format (<c>f =&gt; f.Date()</c>, <see cref="Formats"/>).</summary>
public sealed class FilesField : IFormatted, IUiJson
{
    internal UiObj Obj { get; } = new();

    internal FilesField(string field, Txt label)
    {
        Obj["field"] = field;
        Obj["label"] = label;
    }

    JsonNode IUiJson.ToJson(UiWriter w) => Obj.ToJson(w);
}

/// <summary>
/// An action on a file store's item (<see cref="Ui.FileAction"/>), run with its row: the row menu and the details'
/// <c>…</c>; with <see cref="Bulk"/> also the selection bar.
/// </summary>
public sealed class FileAction : IUiJson
{
    private readonly UiObj _o = new();

    internal FileAction(Txt label, ActionRef action)
    {
        _o["label"] = label;
        _o["action"] = action.Name;
    }

    /// <summary>An icon before the label, by its name.</summary>
    public FileAction Icon(string icon)
    {
        _o["icon"] = icon;
        return this;
    }

    /// <summary>
    /// The key that runs it on the focused item: <c>F2</c>, <c>Delete</c>, <c>Enter</c> or a capital letter, each once in
    /// a store (<c>M</c> is Move to's when the store has <c>.Moves(..)</c>).
    /// </summary>
    public FileAction Shortcut(string key)
    {
        _o["shortcut"] = key;
        return this;
    }

    /// <summary>A destructive action (move to Trash, delete).</summary>
    public FileAction Danger()
    {
        _o["danger"] = true;
        return this;
    }

    /// <summary>Also on the selection bar: run once per selected item.</summary>
    public FileAction Bulk()
    {
        _o["bulk"] = true;
        return this;
    }

    /// <summary>Shown only when the condition holds (it may read the item's row).</summary>
    public FileAction When(Cond when)
    {
        _o["visible"] = when;
        return this;
    }

    /// <summary>Shown greyed out unless the condition holds.</summary>
    public FileAction Enabled(Cond when)
    {
        _o["enabled"] = when;
        return this;
    }

    JsonNode IUiJson.ToJson(UiWriter w) => _o.ToJson(w);
}

/// <summary>
/// A file store (catalog 6, <see cref="Ui.Files"/>): the rows of a query as files and, with <c>.Folder(..)</c>, folders,
/// in a list or a grid. The client draws the details panel (not in a compact store), the viewer, Download and Copy link and runs the gestures
/// (selection, drag, keyboard, Move to); every write is one of the plugin's actions, drawn only when it may run.
/// </summary>
public sealed class FilesNode<TRow> : Node
{
    private readonly List<object> _columns;
    private readonly List<object> _details;
    private UiObj? _folder;
    private UiObj? _upload;

    internal FilesNode(string query, string key, string name) : base("files")
    {
        Body["query"] = query;
        Body["key"] = key;
        Body["name"] = name;
        _columns = Body.List("columns", true);
        _details = Body.List("details", true);
    }

    /// <summary>The item's file: a single <c>File</c> field, empty on folder rows.</summary>
    public FilesNode<TRow> File(Expression<Func<TRow, Celobus.Sdk.File?>> field)
    {
        Body["file"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>
    /// Folders: <paramref name="field"/>, a bool row field marking folder rows; <paramref name="arg"/>, the field of the
    /// query's request (of the key's type) that gets the open folder (absent: the root,
    /// <c>(DocumentsRequest r) =&gt; r.Folder</c>); <paramref name="path"/>, a field of the query's answer listing the
    /// folders below the root down to the open one as <c>{id, name}</c> (<c>(DocumentsReply r) =&gt; r.Path</c>; the
    /// client draws the root's crumb, "All files", before them). Without it the store is flat.
    /// </summary>
    public FilesNode<TRow> Folder<TReq, TA, TRes, TP>(Expression<Func<TRow, bool>> field, Expression<Func<TReq, TA>> arg,
        Expression<Func<TRes, TP>> path)
    {
        _folder = new UiObj { ["field"] = FieldPath.Of(field), ["arg"] = FieldPath.Of(arg), ["path"] = FieldPath.Of(path) };
        Body["folder"] = _folder;
        return this;
    }

    /// <summary>An int field of folder rows: the number of items, shown as "N files" (declare the folders first).</summary>
    public FilesNode<TRow> Count<T>(Expression<Func<TRow, T>> field)
    {
        if (_folder is null) throw new InvalidOperationException("declare the folders first: .Folder(field, arg, path)");
        _folder["count"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>An extra column of the list (and the grid tile's meta line), as text; at most 4.</summary>
    public FilesNode<TRow> Column<T>(Expression<Func<TRow, T>> field, Txt label)
    {
        _columns.Add(new FilesField(FieldPath.Of(field), label));
        return this;
    }

    /// <summary>An extra column in a format of the kit: <c>.ColumnAs(d =&gt; d.UpdatedAt, "Modified", f =&gt; f.Date())</c>.</summary>
    public FilesNode<TRow> ColumnAs<T>(Expression<Func<TRow, T>> field, Txt label, Func<FilesField, FilesField> format)
    {
        _columns.Add(format(new FilesField(FieldPath.Of(field), label)));
        return this;
    }

    /// <summary>A field of the details panel, under the preview or file card, as text; at most 8. A compact store has no details panel.</summary>
    public FilesNode<TRow> Detail<T>(Expression<Func<TRow, T>> field, Txt label)
    {
        _details.Add(new FilesField(FieldPath.Of(field), label));
        return this;
    }

    /// <summary>A field of the details panel in a format of the kit (<c>f =&gt; f.Member()</c>).</summary>
    public FilesNode<TRow> DetailAs<T>(Expression<Func<TRow, T>> field, Txt label, Func<FilesField, FilesField> format)
    {
        _details.Add(format(new FilesField(FieldPath.Of(field), label)));
        return this;
    }

    /// <summary>
    /// Uploads: each file goes up as it is picked or dropped, then <paramref name="action"/> runs once per batch with
    /// their ids in <paramref name="files"/>, a <c>File</c> or <c>List&lt;File&gt;</c> field of the request of its first
    /// call (<c>.Upload(addDocs, (AddDocumentsRequest r) =&gt; r.Files)</c>). With folders it may read
    /// <c>Moved.Folder&lt;T&gt;()</c>: the open folder, or the folder the files were dropped on.
    /// </summary>
    public FilesNode<TRow> Upload<TReq, T>(ActionRef action, Expression<Func<TReq, T>> files)
    {
        _upload = new UiObj { ["action"] = action.Name, ["files"] = FieldPath.Of(files) };
        Body["upload"] = _upload;
        return this;
    }

    /// <summary>The upload button's label (declare the upload first).</summary>
    public FilesNode<TRow> UploadLabel(Txt label)
    {
        if (_upload is not null) _upload["label"] = label;
        return this;
    }

    /// <summary>
    /// The New folder button runs this (usually opening the plugin's own dialog); it may read
    /// <c>Moved.Folder&lt;T&gt;()</c>, the open folder (empty at the root). Needs folders.
    /// </summary>
    public FilesNode<TRow> NewFolder(ActionRef action)
    {
        Body["new_folder"] = action.Name;
        return this;
    }

    /// <summary>
    /// What a drop of items on a folder row or a crumb, or the client's Move to, runs: once per moved item, with its row
    /// and <c>Moved.Folder&lt;T&gt;()</c> (the target's key; empty for the root), which it must pass to its call. The
    /// move is optimistic: an error puts the items back with its message in a toast. Needs folders.
    /// </summary>
    public FilesNode<TRow> Moves(ActionRef action)
    {
        Body["move"] = action.Name;
        return this;
    }

    /// <summary>
    /// Move to's folders: a read-only query of folders by parent, <paramref name="arg"/> the field of its request getting
    /// the parent's key (absent: the root), its rows' <paramref name="key"/> and <paramref name="name"/>. Without it
    /// Move to is not offered (drag still works); it needs <c>.Moves(..)</c>.
    /// </summary>
    public FilesNode<TRow> Picker<TRes, TF, TReq, TA, TK>(Q<TRes, TF> folders, Expression<Func<TReq, TA>> arg,
        Expression<Func<TF, TK>> key, Expression<Func<TF, string>> name)
    {
        Body["picker"] = new UiObj
        {
            ["query"] = folders.Name, ["arg"] = FieldPath.Of(arg), ["key"] = FieldPath.Of(key), ["name"] = FieldPath.Of(name),
        };
        return this;
    }

    /// <summary>
    /// The plugin's actions on an item, at most 8 (<c>r =&gt; new[] { Ui.FileAction("Rename…", rename).Shortcut("F2") }</c>):
    /// the row menu and the details' <c>…</c>. The client adds Open (the details; in a compact store the viewer), Download, Copy link and Move to.
    /// </summary>
    public FilesNode<TRow> Actions(Func<Row<TRow>, IEnumerable<FileAction>> items)
    {
        Body.List("actions", true).AddRange(items(new Row<TRow>()));
        return this;
    }

    /// <summary>
    /// The details panel's history of an item: a read-only query of events whose request field <paramref name="arg"/>
    /// gets the item's key; each row's <paramref name="member"/> (a member id), <paramref name="text"/> (a string) and
    /// <paramref name="at"/> (when). Not shown by a compact store.
    /// </summary>
    public FilesNode<TRow> History<TRes, TE, TReq, TA, TM, TAt>(Q<TRes, TE> events, Expression<Func<TReq, TA>> arg,
        Expression<Func<TE, TM>> member, Expression<Func<TE, string>> text, Expression<Func<TE, TAt>> at)
    {
        Body["history"] = new UiObj
        {
            ["query"] = events.Name, ["arg"] = FieldPath.Of(arg), ["member"] = FieldPath.Of(member),
            ["text"] = FieldPath.Of(text), ["at"] = FieldPath.Of(at),
        };
        return this;
    }

    /// <summary>
    /// Search: <paramref name="arg"/>, a string field of the store query's request, gets the text 250 ms after typing
    /// stops; <paramref name="location"/>, a string row field, is the Location column while a search is shown.
    /// </summary>
    public FilesNode<TRow> Search<TReq>(Expression<Func<TReq, string>> arg, Expression<Func<TRow, string>> location)
    {
        Body["search"] = new UiObj { ["arg"] = FieldPath.Of(arg), ["location"] = FieldPath.Of(location) };
        return this;
    }

    /// <summary>The views offered, the first the default (when not set: the list).</summary>
    public FilesNode<TRow> Views(params FilesView[] views)
    {
        Body.List("views").AddRange(views.Select(v => (object)UiJson.Name(v)));
        return this;
    }

    /// <summary>A text shown under the title with a lock while the store is not editable (a text or a value).</summary>
    public FilesNode<TRow> Notice(Txt notice)
    {
        Body["notice"] = notice;
        return this;
    }

    /// <summary>
    /// Whether the member may change the store: a bool value (a field of an answer, a param,
    /// <c>Ui.CallerHasRole(..)</c>). Unless it is true: no upload, New folder, drag or Move to, and only the actions
    /// that call and open nothing; viewing and Download stay.
    /// </summary>
    public FilesNode<TRow> Editable(Val<bool> editable)
    {
        Body["editable"] = editable;
        return this;
    }

    /// <summary>A bool row field: whether the member may change this item (as a board card's <c>.Editable(..)</c>).</summary>
    public FilesNode<TRow> RowEditable(Expression<Func<TRow, bool>> field)
    {
        Body["row_editable"] = FieldPath.Of(field);
        return this;
    }

    /// <summary>
    /// Single-line 44 px rows, for a section of a record (the default is 52 px rows with the type line). A compact store
    /// has no details panel: a click opens a file in the client's viewer when a browser can show it and downloads it
    /// otherwise; in a narrow side panel each row shows the name over its size and the columns.
    /// </summary>
    public FilesNode<TRow> Compact()
    {
        Body["density"] = "compact";
        return this;
    }

    /// <summary>What an empty folder says.</summary>
    public FilesNode<TRow> Empty(Txt text)
    {
        Body["empty"] = text;
        return this;
    }

    /// <summary>The foot hint.</summary>
    public FilesNode<TRow> Help(Txt text)
    {
        Body["help"] = text;
        return this;
    }
}

public static partial class Ui
{
    /// <summary>
    /// A file store (catalog 6): the rows of a read-only query (the open folder's items, folders first),
    /// <paramref name="key"/> the field naming an item and <paramref name="name"/> its display name. Give it
    /// <c>.File(..)</c>, and <c>.Folder(..)</c> for folders; every write is one of the plugin's actions.
    /// </summary>
    public static FilesNode<TRow> Files<TRes, TRow, TK>(Q<TRes, TRow> rows, Expression<Func<TRow, TK>> key,
        Expression<Func<TRow, string>> name) => new(rows.Name, FieldPath.Of(key), FieldPath.Of(name));

    /// <summary>An action on a file store's item, run with its row (<c>.Icon(..)</c>, <c>.Shortcut(..)</c>, <c>.Danger()</c>, <c>.Bulk()</c>).</summary>
    public static FileAction FileAction(Txt label, ActionRef action) => new(label, action);
}

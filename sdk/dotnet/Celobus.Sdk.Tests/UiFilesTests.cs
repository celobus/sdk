// The builders of catalog 6 (a file store): the JSON each one writes (the shape of crates/descriptor/src/ui.rs), the
// docs' example equal to the descriptor's fixture (crates/descriptor/src/ui_files_tests.rs, `store()`), the parts
// written only when declared, and the error of a part declared too early.
using System.Text.Json.Nodes;
using Celobus.Sdk.Ui;
using U = Celobus.Sdk.Ui.Ui;

namespace Celobus.Sdk.Tests;

[Message]
public sealed record FilesDocument(
    Guid Id, string Name, File? File, bool IsFolder, int Items, long UpdatedAt, string UpdatedBy, string Client,
    IReadOnlyList<string> Tags, string Location, bool CanEdit);

[Message] public sealed record FilesCrumb(Guid Id, string Name);
[Message] public sealed record FilesDocumentsRequest(Guid Folder, string Q, string PageToken, int PageSize);
[Message] public sealed record FilesDocumentsReply(IReadOnlyList<FilesDocument> Documents, IReadOnlyList<FilesCrumb> Path, string NextPageToken);
[Message] public sealed record FilesFolder(Guid Id, string Name);
[Message] public sealed record FilesFoldersRequest(Guid Parent);
[Message] public sealed record FilesFoldersReply(IReadOnlyList<FilesFolder> Folders);
[Message] public sealed record FilesEvent(string Actor, string What, long At);
[Message] public sealed record FilesHistoryRequest(Guid Id);
[Message] public sealed record FilesHistoryReply(IReadOnlyList<FilesEvent> Events);
[Message] public sealed record FilesFolderInfo(string Notice, bool CanEdit);
[Message] public sealed record FilesAddRequest(IReadOnlyList<File> Files, Guid Folder);
[Message] public sealed record FilesMoveRequest(Guid Id, Guid Folder);

public sealed class FilesMove : Endpoint<FilesMoveRequest, FilesFolderInfo>
{
    public override void Configure(EndpointOptions e) => e.Ui();
    public override Task<FilesFolderInfo> Handle(Ctx ctx, FilesMoveRequest req) => throw new NotSupportedException();
}

public class UiFilesTests
{
    private static readonly Q<FilesDocumentsReply, FilesDocument> Documents = new("documents");
    private static readonly Q<FilesFoldersReply, FilesFolder> Folders = new("folders");
    private static readonly Q<FilesHistoryReply, FilesEvent> History = new("document_history");
    private static readonly Q<FilesFolderInfo, FilesFolderInfo> Info = new("folder_info");

    private static JsonNode J(object x) => UiJson.Of(x, new UiWriter())!;

    private static void Same(string expected, JsonNode? actual) =>
        Assert.True(JsonNode.DeepEquals(JsonNode.Parse(expected), actual), actual?.ToJsonString());

    /// <summary>The descriptor's fixture `store()`: the contract's example.</summary>
    private const string Fixture = """
        { "files": {
          "query": "documents", "key": "id", "name": "name", "file": "file",
          "folder": { "field": "is_folder", "arg": "folder", "path": "path", "count": "items" },
          "columns": [{ "field": "updated_at", "label": "Modified", "format": { "date": {} } },
                      { "field": "updated_by", "label": "Modified by", "format": { "member": {} } }],
          "upload": { "action": "add_documents", "files": "files", "label": "Upload" },
          "new_folder": "new_folder",
          "move": "move_document",
          "picker": { "query": "folders", "arg": "parent", "key": "id", "name": "name" },
          "actions": [{ "label": "Rename…", "action": "rename_document", "icon": "pencil", "shortcut": "F2" },
                      { "label": "Move to Trash", "action": "trash_document", "icon": "trash-2", "shortcut": "Delete",
                        "danger": true, "bulk": true }],
          "details": [{ "field": "client", "label": "Client" }, { "field": "tags", "label": "Tags" }],
          "history": { "query": "document_history", "arg": "id", "member": "actor", "text": "what", "at": "at" },
          "search": { "arg": "q", "location": "location" },
          "views": ["list", "grid"],
          "notice": { "data": { "query": "folder_info", "field": "notice" } },
          "editable": { "data": { "query": "folder_info", "field": "can_edit" } },
          "row_editable": "can_edit",
          "density": "compact",
          "empty": "This folder is empty",
          "help": "Drop files here to upload them to this folder"
        } }
        """;

    [Fact]
    public void TheDocsExampleIsTheDescriptorsFixture()
    {
        var rename = new ActionRef("rename_document");
        var trash = new ActionRef("trash_document");
        var store = U.Files(Documents, d => d.Id, d => d.Name)
            .File(d => d.File)
            .Folder(d => d.IsFolder, (FilesDocumentsRequest r) => r.Folder, (FilesDocumentsReply r) => r.Path)
            .Count(d => d.Items)
            .ColumnAs(d => d.UpdatedAt, "Modified", f => f.Date())
            .ColumnAs(d => d.UpdatedBy, "Modified by", f => f.Member())
            .Upload(new ActionRef("add_documents"), (FilesAddRequest r) => r.Files)
            .UploadLabel("Upload")
            .NewFolder(new ActionRef("new_folder"))
            .Moves(new ActionRef("move_document"))
            .Picker(Folders, (FilesFoldersRequest r) => r.Parent, f => f.Id, f => f.Name)
            .Actions(_ => [
                U.FileAction("Rename…", rename).Icon("pencil").Shortcut("F2"),
                U.FileAction("Move to Trash", trash).Icon("trash-2").Shortcut("Delete").Danger().Bulk(),
            ])
            .Detail(d => d.Client, "Client")
            .Detail(d => d.Tags, "Tags")
            .History(History, (FilesHistoryRequest r) => r.Id, e => e.Actor, e => e.What, e => e.At)
            .Search((FilesDocumentsRequest r) => r.Q, d => d.Location)
            .Views(FilesView.List, FilesView.Grid)
            .Notice(Info.Field(i => i.Notice))
            .Editable(Info.Field(i => i.CanEdit))
            .RowEditable(d => d.CanEdit)
            .Compact()
            .Empty("This folder is empty")
            .Help("Drop files here to upload them to this folder");
        Same(Fixture, J(store));
    }

    [Fact]
    public void AFlatStoreWritesOnlyWhatIsDeclared()
    {
        // a record's attachments: no folders, no density, no lists
        Same("""{"files":{"query":"documents","key":"id","name":"name","file":"file","upload":{"action":"add","files":"files"}}}""",
            J(U.Files(Documents, d => d.Id, d => d.Name).File(d => d.File)
                .Upload(new ActionRef("add"), (FilesAddRequest r) => r.Files)));
        // an upload label before the upload is dropped; folders without a count
        Same("""{"files":{"query":"documents","key":"id","name":"name","folder":{"field":"is_folder","arg":"folder","path":"path"}}}""",
            J(U.Files(Documents, d => d.Id, d => d.Name).UploadLabel("Upload")
                .Folder(d => d.IsFolder, (FilesDocumentsRequest r) => r.Folder, (FilesDocumentsReply r) => r.Path)));
        Assert.Throws<InvalidOperationException>(() => U.Files(Documents, d => d.Id, d => d.Name).Count(d => d.Items));
    }

    [Fact]
    public void ActionsColumnsAndTheFolderDropValue()
    {
        var hidden = U.FileAction("Share", new ActionRef("share"))
            .When(U.RowValue((FilesDocument d) => d.IsFolder).Eq(false))
            .Enabled(U.RowValue((FilesDocument d) => d.CanEdit).Eq(true));
        Same("""
            {"label":"Share","action":"share","visible":{"eq":[{"row":"is_folder"},{"lit":false}]},
             "enabled":{"eq":[{"row":"can_edit"},{"lit":true}]}}
            """, J(hidden));
        var store = U.Files(Documents, d => d.Id, d => d.Name).Column(d => d.Client, "Client")
            .DetailAs(d => d.UpdatedAt, "Modified", f => f.Relative()).Views(FilesView.Grid);
        Same("""
            {"files":{"query":"documents","key":"id","name":"name","columns":[{"field":"client","label":"Client"}],
              "details":[{"field":"updated_at","label":"Modified","format":{"relative":{}}}],"views":["grid"]}}
            """, J(store));

        Same("""{"move":"folder"}""", J(Moved.Folder<Guid>()));
        var chain = new Chain().Call(FilesMove.Ref, c => c
            .Arg(r => r.Id, U.RowValue((FilesDocument d) => d.Id))
            .Arg(r => r.Folder, Moved.Folder<Guid>()));
        Same("""
            [{"call":{"endpoint":"FilesMove","args":[{"field":"id","value":{"row":"id"}},
              {"field":"folder","value":{"move":"folder"}}]}}]
            """, J(chain.ToAction("move_document"))["steps"]);
    }
}

//! Catalog 6 described by the Rust SDK (a file store with folders and a flat one) validates with the platform's own
//! validator and writes the contract's example. What the builder refuses by type is in `src/ui/files.rs`.

use celobus_sdk::prelude::*;
use celobus_sdk::ui::*;
use serde_json::json;

#[derive(Message, Clone, Debug, Default)]
pub struct Document {
    pub id: Uuid,
    pub name: String,
    pub file: Option<File>,
    pub is_folder: bool,
    pub items: i32,
    pub updated_at: i64,
    pub updated_by: String,
    pub client: String,
    pub tags: Vec<String>,
    pub location: String,
    pub can_edit: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Crumb {
    pub id: Uuid,
    pub name: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentsRequest {
    pub folder: Uuid,
    pub q: String,
    pub page_token: String,
    pub page_size: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentsReply {
    pub documents: Vec<Document>,
    pub path: Vec<Crumb>,
    pub next_page_token: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Folder {
    pub id: Uuid,
    pub name: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct FoldersRequest {
    pub parent: Uuid,
}

#[derive(Message, Clone, Debug, Default)]
pub struct FoldersReply {
    pub folders: Vec<Folder>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Event {
    pub actor: String,
    pub what: String,
    pub at: i64,
}

#[derive(Message, Clone, Debug, Default)]
pub struct HistoryRequest {
    pub id: Uuid,
}

#[derive(Message, Clone, Debug, Default)]
pub struct HistoryReply {
    pub events: Vec<Event>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct InfoRequest {}

#[derive(Message, Clone, Debug, Default)]
pub struct FolderInfo {
    pub notice: String,
    pub can_edit: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AddDocumentsRequest {
    pub files: Vec<File>,
    pub folder: Uuid,
}

#[derive(Message, Clone, Debug, Default)]
pub struct MoveDocumentRequest {
    pub id: Uuid,
    pub folder: Uuid,
}

#[derive(Message, Clone, Debug, Default)]
pub struct RenameRequest {
    pub id: Uuid,
}

#[derive(Message, Clone, Debug, Default)]
pub struct TrashRequest {
    pub id: Uuid,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Done {
    pub ok: bool,
}

async fn documents(_: Ctx, _: DocumentsRequest) -> Result<DocumentsReply> {
    Ok(DocumentsReply::default())
}

async fn folders(_: Ctx, _: FoldersRequest) -> Result<FoldersReply> {
    Ok(FoldersReply::default())
}

async fn history(_: Ctx, _: HistoryRequest) -> Result<HistoryReply> {
    Ok(HistoryReply::default())
}

async fn info(_: Ctx, _: InfoRequest) -> Result<FolderInfo> {
    Ok(FolderInfo::default())
}

async fn add_documents(_: Ctx, _: AddDocumentsRequest) -> Result<Done> {
    Ok(Done::default())
}

async fn move_document(_: Ctx, _: MoveDocumentRequest) -> Result<Done> {
    Ok(Done::default())
}

async fn rename(_: Ctx, _: RenameRequest) -> Result<Done> {
    Ok(Done::default())
}

async fn trash(_: Ctx, _: TrashRequest) -> Result<Done> {
    Ok(Done::default())
}

#[derive(Message, Clone, Debug, Default)]
pub struct Params {}

const DOCUMENTS: ScreenKey<Params> = ScreenKey::new("documents");

/// The contract's example (the descriptor's fixture `store()` in
/// crates/descriptor/src/ui_files_tests.rs).
fn contract_example() -> serde_json::Value {
    json!({ "files": {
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
    } })
}

fn plugin() -> Plugin {
    let screen = Screen::build(DOCUMENTS, |s| {
        let docs = s.query(
            "documents",
            Query::call(documents)
                .rows(DocumentsReply::documents)
                .paged(),
        );
        let tree = s.query("folders", Query::call(folders).rows(FoldersReply::folders));
        let events = s.query(
            "document_history",
            Query::call(history).rows(HistoryReply::events),
        );
        let folder_info = s.query("folder_info", Query::call(info));
        let add = s.action("add_documents", |a| {
            a.call(add_documents, |c| {
                c.arg(AddDocumentsRequest::folder, moved::folder(Document::id))
            })
        });
        let flat_add = s.action("add_flat", |a| a.call(add_documents, |c| c));
        let new_folder = s.action("new_folder", |a| a.toast("New folder"));
        let mv = s.row_action("move_document", &docs, |a, r| {
            a.call(move_document, |c| {
                c.arg(MoveDocumentRequest::id, r.get(Document::id))
                    .arg(MoveDocumentRequest::folder, moved::folder(Document::id))
            })
            .on_error(|e| e.toast_error())
        });
        let ren = s.row_action("rename_document", &docs, |a, r| {
            a.call(rename, |c| c.arg(RenameRequest::id, r.get(Document::id)))
        });
        let tr = s.row_action("trash_document", &docs, |a, r| {
            a.call(trash, |c| c.arg(TrashRequest::id, r.get(Document::id)))
        });
        stack([
            files(&docs, Document::id, Document::name)
                .file(Document::file)
                .folder(
                    Document::is_folder,
                    DocumentsRequest::folder,
                    DocumentsReply::path,
                )
                .count(Document::items)
                .column_as(Document::updated_at, "Modified", Format::Date {})
                .column_as(Document::updated_by, "Modified by", Format::Member {})
                .upload(&add, AddDocumentsRequest::files)
                .upload_label("Upload")
                .new_folder(&new_folder)
                .moves(&mv)
                .picker(&tree, FoldersRequest::parent, Folder::id, Folder::name)
                .actions(|_| {
                    [
                        file_action("Rename…", &ren).icon("pencil").shortcut("F2"),
                        file_action("Move to Trash", &tr)
                            .icon("trash-2")
                            .shortcut("Delete")
                            .danger()
                            .bulk(),
                    ]
                })
                .detail(Document::client, "Client")
                .detail(Document::tags, "Tags")
                .history(
                    &events,
                    HistoryRequest::id,
                    Event::actor,
                    Event::what,
                    Event::at,
                )
                .search(DocumentsRequest::q, Document::location)
                .views([FilesView::List, FilesView::Grid])
                .notice(folder_info.field(FolderInfo::notice))
                .editable(folder_info.field(FolderInfo::can_edit))
                .row_editable(Document::can_edit)
                .compact()
                .empty("This folder is empty")
                .help("Drop files here to upload them to this folder")
                .into(),
            files(&docs, Document::id, Document::name)
                .file(Document::file)
                .upload(&flat_add, AddDocumentsRequest::files)
                .into(),
        ])
    });
    let ui_ep = |e: Endpoint| e.ui().idempotency(Idempotency::Optional);
    Plugin::new("docs", "1.0.0")
        .endpoint(Endpoint::new(documents).ui().read_only())
        .endpoint(Endpoint::new(folders).ui().read_only())
        .endpoint(Endpoint::new(history).ui().read_only())
        .endpoint(Endpoint::new(info).ui().read_only())
        .endpoint(ui_ep(Endpoint::new(add_documents)))
        .endpoint(ui_ep(Endpoint::new(move_document)))
        .endpoint(ui_ep(Endpoint::new(rename)))
        .endpoint(ui_ep(Endpoint::new(trash)))
        .ui(Ui::new().screen(screen))
}

#[test]
fn a_file_store_writes_the_contracts_example_and_validates() {
    let json = plugin().describe_json().expect("describes");
    let d = celobus_descriptor::parse(json.as_bytes()).expect("parses");
    let errors = celobus_descriptor::validate(&d);
    assert!(errors.is_empty(), "{errors:#?}\n{json}");
    let ui = d.ui.as_ref().unwrap();
    assert_eq!(ui.catalog, 6);
    let r = celobus_descriptor::ui_check::requirements(ui);
    assert_eq!(r["documents"].compat(5), "unsupported");
    assert_eq!(r["documents"].compat(6), "full");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let screen = &v["ui"]["screens"][0];
    let children = &screen["layout"]["stack"]["children"];
    assert_eq!(children[0], contract_example());
    assert_eq!(
        children[1],
        json!({ "files": { "query": "documents", "key": "id", "name": "name", "file": "file",
                           "upload": { "action": "add_flat", "files": "files" } } })
    );
    let action = |name: &str| {
        screen["actions"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["name"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(
        action("move_document")["steps"][0]["call"]["args"],
        json!([{ "field": "id", "value": { "row": "id" } },
               { "field": "folder", "value": { "move": "folder" } }])
    );
    assert_eq!(
        action("add_documents")["steps"][0]["call"]["args"],
        json!([{ "field": "folder", "value": { "move": "folder" } }])
    );
}

#[test]
fn a_page_store_writes_no_density_and_conditions_on_actions() {
    let screen = Screen::build(DOCUMENTS, |s| {
        let docs = s.query(
            "documents",
            Query::call(documents).rows(DocumentsReply::documents),
        );
        let ren = s.row_action("rename_document", &docs, |a, r| {
            a.call(rename, |c| c.arg(RenameRequest::id, r.get(Document::id)))
        });
        files(&docs, Document::id, Document::name)
            .actions(|r| {
                [file_action("Rename…", &ren)
                    .shortcut("R")
                    .when(r.get(Document::is_folder).eq(false))
                    .enabled(r.get(Document::can_edit).eq(true))]
            })
            .views([FilesView::Grid])
            .editable(caller_has_role([Role::WORKSPACE_ADMIN]))
            .into()
    });
    let json = Plugin::new("docs", "1.0.0")
        .endpoint(Endpoint::new(documents).ui().read_only())
        .endpoint(
            Endpoint::new(rename)
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .ui(Ui::new().screen(screen))
        .describe_json()
        .expect("describes");
    let d = celobus_descriptor::parse(json.as_bytes()).expect("parses");
    let errors = celobus_descriptor::validate(&d);
    assert!(errors.is_empty(), "{errors:#?}\n{json}");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let f = &v["ui"]["screens"][0]["layout"]["files"];
    assert!(f.get("density").is_none());
    assert_eq!(f["views"], json!(["grid"]));
    assert_eq!(f["editable"], json!({ "role": ["workspace.admin"] }));
    assert_eq!(
        f["actions"][0],
        json!({ "label": "Rename…", "action": "rename_document", "shortcut": "R",
                "visible": { "eq": [{ "row": "is_folder" }, { "lit": false }] },
                "enabled": { "eq": [{ "row": "can_edit" }, { "lit": true }] } })
    );
}

#[test]
#[should_panic(expected = "declare the folders first")]
fn a_count_needs_its_folders() {
    let _ = Screen::build(DOCUMENTS, |s| {
        let docs = s.query(
            "documents",
            Query::call(documents).rows(DocumentsReply::documents),
        );
        files(&docs, Document::id, Document::name)
            .count(Document::items)
            .into()
    });
}

#[test]
#[should_panic(expected = "declare the upload first")]
fn an_upload_label_needs_its_upload() {
    let _ = Screen::build(DOCUMENTS, |s| {
        let docs = s.query(
            "documents",
            Query::call(documents).rows(DocumentsReply::documents),
        );
        files(&docs, Document::id, Document::name)
            .upload_label("Upload")
            .into()
    });
}

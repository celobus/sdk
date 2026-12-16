//! Catalog revision 6: the file store (`files`) and the value `{move: folder}`.

use serde_json::{Value, json};

use crate::ui_check::requirements;
use crate::*;

fn f(name: &str, n: u32, ty: &str) -> Value {
    json!({ "name": name, "number": n, "type": ty })
}

fn rep(name: &str, n: u32, ty: &str) -> Value {
    json!({ "name": name, "number": n, "type": ty, "repeated": true })
}

/// A firm's documents in folders, the folders of Move to, an item's history and the open folder's info.
fn docs(ui: Value) -> Value {
    json!({
      "schema": 1, "id": "docs", "version": "1.0.0",
      "messages": [
        { "name": "Empty" },
        { "name": "Document", "fields": [f("id", 1, "uuid"), f("name", 2, "string"), f("file", 3, "file"),
                                          f("is_folder", 4, "bool"), f("items", 5, "int32"),
                                          f("updated_at", 6, "int64"), f("updated_by", 7, "string"),
                                          f("client", 8, "string"), rep("tags", 9, "string"),
                                          f("location", 10, "string"), f("can_edit", 11, "bool"),
                                          rep("files", 12, "file"), f("amount", 13, "decimal"),
                                          f("currency", 14, "string")] },
        { "name": "Crumb", "fields": [f("id", 1, "uuid"), f("name", 2, "string")] },
        { "name": "DocumentsRequest", "fields": [f("folder", 1, "uuid"), f("q", 2, "string"),
                                                  f("page_token", 3, "string"), f("page_size", 4, "int32"),
                                                  f("limit", 5, "int32")] },
        { "name": "DocumentsReply", "fields": [rep("documents", 1, "message:Document"), rep("path", 2, "message:Crumb"),
                                                f("next_page_token", 3, "string"), f("title", 4, "string")] },
        { "name": "Folder", "fields": [f("id", 1, "uuid"), f("name", 2, "string"), f("size", 3, "int32")] },
        { "name": "FoldersRequest", "fields": [f("parent", 1, "uuid")] },
        { "name": "FoldersReply", "fields": [rep("folders", 1, "message:Folder")] },
        { "name": "Event", "fields": [f("actor", 1, "string"), f("what", 2, "string"), f("at", 3, "int64"),
                                       f("n", 4, "int32")] },
        { "name": "HistoryRequest", "fields": [f("id", 1, "uuid"), f("count", 2, "int32")] },
        { "name": "HistoryReply", "fields": [rep("events", 1, "message:Event")] },
        { "name": "FolderInfo", "fields": [f("notice", 1, "string"), f("can_edit", 2, "bool")] },
        { "name": "AddDocumentsRequest", "fields": [rep("files", 1, "file"), f("folder", 2, "uuid"), f("note", 3, "string")] },
        { "name": "MoveDocumentRequest", "fields": [f("id", 1, "uuid"), f("folder", 2, "uuid"), f("index", 3, "int32")] },
        { "name": "DocumentKey", "fields": [f("id", 1, "uuid")] }
      ],
      "endpoints": [
        { "name": "Documents", "input": "DocumentsRequest", "output": "DocumentsReply", "read_only": true, "ui": true },
        { "name": "Folders", "input": "FoldersRequest", "output": "FoldersReply", "read_only": true, "ui": true },
        { "name": "History", "input": "HistoryRequest", "output": "HistoryReply", "read_only": true, "ui": true },
        { "name": "Info", "input": "Empty", "output": "FolderInfo", "read_only": true, "ui": true },
        { "name": "AddDocuments", "input": "AddDocumentsRequest", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "MoveDocument", "input": "MoveDocumentRequest", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "Rename", "input": "DocumentKey", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "Trash", "input": "DocumentKey", "output": "Empty", "ui": true, "idempotency": "optional" }
      ],
      "ui": ui
    })
}

/// A store over every option: the contract's example.
fn store() -> Value {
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

/// A record's attachments: a flat store.
fn flat() -> Value {
    json!({ "files": { "query": "documents", "key": "id", "name": "name", "file": "file",
                       "upload": { "action": "add_flat", "files": "files" } } })
}

/// The screen with `layout`, keeping the actions the layout names.
fn screen(layout: Value) -> Value {
    let mut ui = all_actions(layout);
    let text = ui["screens"][0]["layout"].to_string();
    ui["screens"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .retain(|a| text.contains(&format!("\"{}\"", a["name"].as_str().unwrap())));
    ui
}

fn all_actions(layout: Value) -> Value {
    json!({
      "catalog": 6,
      "screens": [{
        "id": "documents", "title": "Documents",
        "queries": [
          { "name": "documents", "endpoint": "Documents", "rows": "documents", "paged": true },
          { "name": "folders", "endpoint": "Folders", "rows": "folders" },
          { "name": "document_history", "endpoint": "History", "rows": "events" },
          { "name": "folder_info", "endpoint": "Info" }
        ],
        "actions": [
          { "name": "add_documents", "steps": [{ "call": { "endpoint": "AddDocuments", "args": [
              { "field": "folder", "value": { "move": "folder" } }] } }] },
          { "name": "add_flat", "steps": [{ "call": { "endpoint": "AddDocuments" } }] },
          { "name": "new_folder", "steps": [{ "toast": { "text": "New folder" } }] },
          { "name": "move_document", "steps": [{ "call": { "endpoint": "MoveDocument", "args": [
              { "field": "id", "value": { "row": "id" } }, { "field": "folder", "value": { "move": "folder" } }] } }],
            "on_error": [{ "toast": { "error": true } }] },
          { "name": "rename_document", "steps": [{ "call": { "endpoint": "Rename", "args": [
              { "field": "id", "value": { "row": "id" } }] } }] },
          { "name": "trash_document", "steps": [{ "confirm": { "title": "Move to Trash?", "danger": true } },
              { "call": { "endpoint": "Trash", "args": [{ "field": "id", "value": { "row": "id" } }] } }] },
          { "name": "move_index", "steps": [{ "call": { "endpoint": "MoveDocument", "args": [
              { "field": "id", "value": { "row": "id" } }, { "field": "index", "value": { "move": "index" } }] } }] }
        ],
        "layout": layout
      }]
    })
}

fn errors_of(ui: Value) -> Vec<(String, String)> {
    let d: Descriptor = serde_json::from_value(docs(ui)).expect("parses");
    validate(&d)
        .into_iter()
        .map(|e| (e.code.to_string(), e.path))
        .collect()
}

fn errors(layout: Value) -> Vec<(String, String)> {
    errors_of(screen(layout))
}

/// Whether `errs` has `code` at a path ending with `path`.
fn has(errs: &[(String, String)], code: &str, path: &str) -> bool {
    errs.iter().any(|(c, p)| c == code && p.ends_with(path))
}

fn changed(base: Value, change: impl FnOnce(&mut Value)) -> Vec<(String, String)> {
    let mut n = base;
    change(&mut n);
    errors(n)
}

#[test]
fn a_file_store_validates_round_trips_and_needs_catalog_6() {
    let layout = json!({ "stack": { "children": [store(), flat()] } });
    assert_eq!(errors(layout.clone()), vec![]);
    let d: Descriptor = serde_json::from_value(docs(screen(layout.clone()))).unwrap();
    let v = serde_json::to_value(&d).unwrap();
    assert_eq!(
        v["ui"]["screens"][0]["layout"]["stack"]["children"],
        layout["stack"]["children"]
    );
    let r = requirements(d.ui.as_ref().unwrap());
    // interactive: an older client cannot show the screen
    assert_eq!(r["documents"].compat(5), "unsupported");
    assert_eq!(r["documents"].compat(6), "full");
    // the page density is the default, never written
    let mut page = store();
    page["files"]["density"] = json!("page");
    let d: Descriptor = serde_json::from_value(docs(screen(page))).unwrap();
    let v = serde_json::to_value(&d).unwrap();
    assert!(
        v["ui"]["screens"][0]["layout"]["files"]
            .get("density")
            .is_none()
    );
    // a store has no fallback
    let mut fb = store();
    fb["fallback"] = json!({ "text": { "text": "Files" } });
    assert!(has(&errors(fb), "E_UI_FALLBACK", ".fallback"));
    // unknown options do not parse
    let mut bad = store();
    bad["files"]["zip"] = json!(true);
    assert!(serde_json::from_value::<Descriptor>(docs(screen(bad))).is_err());
    // as for a board, the declared revision is not compared with the nodes': `requirements` says what a client needs
    let mut ui = screen(flat());
    ui["catalog"] = json!(5);
    assert_eq!(errors_of(ui), vec![]);
    // a revision the platform does not know
    let mut ui = screen(flat());
    ui["catalog"] = json!(crate::ui::CATALOG + 1);
    assert!(has(&errors_of(ui), "E_UI_CATALOG", "ui.catalog"));
}

#[test]
fn a_documents_older_than_6_need_what_they_did() {
    // a document without a file store still needs catalog 5 for a gallery
    let ui = json!({ "catalog": 5, "screens": [{ "id": "s", "title": "S",
        "queries": [{ "name": "documents", "endpoint": "Documents", "rows": "documents" }],
        "layout": { "gallery": { "query": "documents", "key": "id", "file": "file" } } }] });
    assert_eq!(errors_of(ui.clone()), vec![]);
    let d: Descriptor = serde_json::from_value(docs(ui)).unwrap();
    let r = requirements(d.ui.as_ref().unwrap());
    assert_eq!(r["s"].compat(5), "full");
}

#[test]
fn an_item_holds_one_file_and_its_parts_are_typed() {
    let e = changed(store(), |n| {
        n["files"]["file"] = json!("files");
        n["files"]["name"] = json!("items");
        n["files"]["row_editable"] = json!("name");
        n["files"]["folder"]["field"] = json!("name");
        n["files"]["folder"]["count"] = json!("client");
    });
    assert!(has(&e, "E_UI_FILES_FILE", ".files.file"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".files.name"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".files.row_editable"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".folder.field"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".folder.count"), "{e:?}");
    let e = changed(store(), |n| n["files"]["file"] = json!("name"));
    assert!(has(&e, "E_UI_FILES_FILE", ".files.file"), "{e:?}");
    let e = changed(store(), |n| n["files"]["key"] = json!("nope"));
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".files.key"), "{e:?}");
}

#[test]
fn folders_take_the_open_folder_and_answer_the_crumbs() {
    // the open folder goes in a request field of the key's type
    let e = changed(store(), |n| n["files"]["folder"]["arg"] = json!("nope"));
    assert!(has(&e, "E_UI_SHAPE", ".folder.arg"), "{e:?}");
    let e = changed(store(), |n| n["files"]["folder"]["arg"] = json!("limit"));
    assert!(has(&e, "E_UI_ARG_TYPE", ".folder.arg"), "{e:?}");
    // the path is a list of {id, name} in the answer, not a row field
    let e = changed(store(), |n| n["files"]["folder"]["path"] = json!("title"));
    assert!(has(&e, "E_UI_ARG_TYPE", ".folder.path"), "{e:?}");
    let e = changed(store(), |n| n["files"]["folder"]["path"] = json!("name"));
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".folder.path"), "{e:?}");
    // a flat store has no folders to make or move into
    let e = changed(store(), |n| n["files"]["folder"] = Value::Null);
    assert!(has(&e, "E_UI_SHAPE", ".files.new_folder"), "{e:?}");
    assert!(has(&e, "E_UI_SHAPE", ".files.move"), "{e:?}");
    // ... and no target folder for its uploads
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[add_documents].steps[0].args[folder]"
        ),
        "{e:?}"
    );
}

#[test]
fn the_folder_value_is_read_where_items_go() {
    // the move passes no target folder
    let e = changed(store(), |n| n["files"]["move"] = json!("rename_document"));
    assert!(has(&e, "E_UI_MOVE_CONTEXT", ".files.move"), "{e:?}");
    // a store's move gives no index
    let e = changed(store(), |n| n["files"]["move"] = json!("move_index"));
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[move_index].steps[0].args[index]"
        ),
        "{e:?}"
    );
    // the folder is not given to the store's actions, a board or a gallery
    let e = changed(store(), |n| {
        n["files"]["actions"][0]["action"] = json!("move_document")
    });
    assert!(
        has(&e, "E_UI_MOVE_CONTEXT", "actions[move_document]"),
        "{e:?}"
    );
    // a new folder reads the open folder (here the upload's action, run from both)
    let ok = changed(store(), |n| {
        n["files"]["new_folder"] = json!("add_documents")
    });
    assert_eq!(ok, vec![]);
    let e = errors(
        json!({ "gallery": { "query": "documents", "key": "id", "file": "file",
                                        "reorder": "move_document" } }),
    );
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[move_document].steps[0].args[folder]"
        ),
        "{e:?}"
    );
    let e = errors(json!({ "kanban": { "query": "documents", "key": "id",
        "columns": { "by": "client", "list": [{ "value": "a", "label": "A" }] },
        "card": { "title": "name" }, "move": "move_document" } }));
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[move_document].steps[0].args[folder]"
        ),
        "{e:?}"
    );
    // a folder value of the wrong type for its argument
    let mut ui = screen(store());
    let args = &mut ui["screens"][0]["actions"][0]["steps"][0]["call"]["args"];
    args[0] = json!({ "field": "note", "value": { "move": "folder" } });
    args.as_array_mut()
        .unwrap()
        .push(json!({ "field": "folder", "value": { "move": "folder" } }));
    assert_eq!(errors_of(ui.clone()), vec![], "a uuid fills a string");
    ui["screens"][0]["actions"][0]["steps"][0]["call"]["args"][0] =
        json!({ "field": "files", "value": { "move": "folder" } });
    let e = errors_of(ui);
    assert!(
        has(
            &e,
            "E_UI_ARG_TYPE",
            "actions[add_documents].steps[0].args[files]"
        ),
        "{e:?}"
    );
}

#[test]
fn move_to_picks_a_folder_of_the_key_type() {
    let e = changed(store(), |n| n["files"]["move"] = Value::Null);
    assert!(has(&e, "E_UI_SHAPE", ".files.picker"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["picker"]["arg"] = json!("nope");
        n["files"]["picker"]["key"] = json!("size");
        n["files"]["picker"]["name"] = json!("size");
    });
    assert!(has(&e, "E_UI_SHAPE", ".picker.arg"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".picker.key"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".picker.name"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["picker"]["query"] = json!("folder_info")
    });
    assert!(has(&e, "E_UI_ROWS", ".picker.query"), "{e:?}");
}

#[test]
fn actions_columns_and_details_are_limited_and_shortcuts_are_keys() {
    let e = changed(store(), |n| {
        n["files"]["columns"] = json!(
            (0..5)
                .map(|_| json!({ "field": "client", "label": "C" }))
                .collect::<Vec<_>>()
        );
        n["files"]["details"] = json!(
            (0..9)
                .map(|_| json!({ "field": "client", "label": "C" }))
                .collect::<Vec<_>>()
        );
        n["files"]["actions"] = json!(
            (0..9)
                .map(|_| json!({ "label": "Rename", "action": "rename_document" }))
                .collect::<Vec<_>>()
        );
    });
    assert!(has(&e, "E_UI_LIMIT", ".files.columns"), "{e:?}");
    assert!(has(&e, "E_UI_LIMIT", ".files.details"), "{e:?}");
    assert!(has(&e, "E_UI_LIMIT", ".files.actions"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["columns"][0]["field"] = json!("nope");
        n["files"]["details"][0] = json!({ "field": "amount", "label": "Amount",
                                           "format": { "money": { "currency": "nope" } } });
    });
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".columns[0]"), "{e:?}");
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".details[0].format"), "{e:?}");
    // a shortcut is F2, Delete, Enter or a capital letter, once; M is Move to's
    let e = changed(store(), |n| {
        n["files"]["actions"][0]["shortcut"] = json!("ctrl+r")
    });
    assert!(has(&e, "E_UI_SHAPE", ".actions[0].shortcut"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["actions"][1]["shortcut"] = json!("F2")
    });
    assert!(has(&e, "E_UI_SHAPE", ".actions[1].shortcut"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["actions"][0]["shortcut"] = json!("M")
    });
    assert!(has(&e, "E_UI_SHAPE", ".actions[0].shortcut"), "{e:?}");
    let ok = changed(store(), |n| {
        n["files"]["actions"][0]["shortcut"] = json!("R")
    });
    assert_eq!(ok, vec![]);
    let e = changed(store(), |n| {
        n["files"]["actions"][0]["action"] = json!("nope")
    });
    assert!(
        has(&e, "E_UI_ACTION_UNKNOWN", ".actions[0].action"),
        "{e:?}"
    );
}

#[test]
fn history_search_views_and_editable_are_checked() {
    // the history reads one item's events by its key
    let e = changed(store(), |n| n["files"]["history"]["arg"] = Value::Null);
    assert!(has(&e, "E_UI_SHAPE", ".files.history"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["history"]["arg"] = json!("count");
        n["files"]["history"]["text"] = json!("n");
        n["files"]["history"]["member"] = json!("nope");
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".history.arg"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".history.text"), "{e:?}");
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".history.member"), "{e:?}");
    let e = changed(store(), |n| n["files"]["history"]["arg"] = json!("nope"));
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".history.arg"), "{e:?}");
    // search: a string request field, a string location
    let e = changed(store(), |n| {
        n["files"]["search"] = json!({ "arg": "limit", "location": "items" })
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".search.arg"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".search.location"), "{e:?}");
    let e = changed(store(), |n| n["files"]["search"]["arg"] = json!("nope"));
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".search.arg"), "{e:?}");
    // views: list, grid or both, each once
    for v in [json!([]), json!(["grid", "grid"])] {
        let e = changed(store(), |n| n["files"]["views"] = v);
        assert!(has(&e, "E_UI_SHAPE", ".files.views"), "{e:?}");
    }
    assert!(
        serde_json::from_value::<Descriptor>(docs(screen(json!({ "files": {
        "query": "documents", "key": "id", "name": "name", "views": ["table"] } }))))
        .is_err()
    );
    // editable is a bool value of the store, not a row
    let e = changed(store(), |n| {
        n["files"]["editable"] = json!({ "data": { "query": "folder_info", "field": "notice" } })
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".files.editable"), "{e:?}");
    let e = changed(store(), |n| {
        n["files"]["editable"] = json!({ "row": "can_edit" })
    });
    assert!(
        e.iter().any(|(_, p)| p.ends_with(".files.editable")),
        "{e:?}"
    );
    let ok = changed(store(), |n| {
        n["files"]["editable"] = json!({ "role": ["workspace.admin"] })
    });
    assert_eq!(ok, vec![]);
}

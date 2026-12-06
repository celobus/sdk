// UI catalog 6: the file store (`ui.files`), its actions (`ui.fileAction`) and the drop value `ui.moved.folder()`.
import assert from "node:assert/strict";
import { test } from "node:test";
import { endpoint, plugin, t, ui } from "../dist/index.js";

// The messages of the descriptor's fixture (crates/descriptor/src/ui_files_tests.rs): a firm's documents in folders.
const document = t.message("Document", {
  id: t.uuid(),
  name: t.text(),
  file: t.file().optional(),
  isFolder: t.bool(),
  items: t.int(),
  updatedAt: t.bigint(),
  updatedBy: t.text(),
  client: t.text(),
  tags: t.array(t.text()),
  location: t.text(),
  canEdit: t.bool(),
});
const crumb = t.message("Crumb", { id: t.uuid(), name: t.text() });
const documentsRequest = t.message("DocumentsRequest", { folder: t.uuid(), q: t.text(), pageToken: t.text(), pageSize: t.int() });
const documentsReply = t.message("DocumentsReply", { documents: t.array(document), path: t.array(crumb), nextPageToken: t.text() });
const folder = t.message("Folder", { id: t.uuid(), name: t.text() });
const foldersRequest = t.message("FoldersRequest", { parent: t.uuid() });
const foldersReply = t.message("FoldersReply", { folders: t.array(folder) });
const event = t.message("Event", { actor: t.text(), what: t.text(), at: t.bigint() });
const historyRequest = t.message("HistoryRequest", { id: t.uuid() });
const historyReply = t.message("HistoryReply", { events: t.array(event) });
const folderInfo = t.message("FolderInfo", { notice: t.text(), canEdit: t.bool() });
const addDocumentsRequest = t.message("AddDocumentsRequest", { files: t.array(t.file()), folder: t.uuid() });
const moveDocumentRequest = t.message("MoveDocumentRequest", { id: t.uuid(), folder: t.uuid() });
const documentKey = t.message("DocumentKey", { id: t.uuid() });
const empty = t.message("Empty", {});

const documents = endpoint({ input: documentsRequest, output: documentsReply, readOnly: true, handler: async () => ({}) });
const folders = endpoint({ input: foldersRequest, output: foldersReply, readOnly: true, handler: async () => ({}) });
const history = endpoint({ input: historyRequest, output: historyReply, readOnly: true, handler: async () => ({}) });
const info = endpoint({ input: empty, output: folderInfo, readOnly: true, handler: async () => ({}) });
const addDocuments = endpoint({ input: addDocumentsRequest, output: empty, idempotency: "optional", handler: async () => ({}) });
const moveDocument = endpoint({ input: moveDocumentRequest, output: empty, idempotency: "optional", handler: async () => ({}) });
const rename = endpoint({ input: documentKey, output: empty, idempotency: "optional", handler: async () => ({}) });
const trash = endpoint({ input: documentKey, output: empty, idempotency: "optional", handler: async () => ({}) });

const doc = document.f;

const docs = plugin({
  id: "docs",
  version: "1.0.0",
  endpoints: {
    documents: documents.ui(),
    folders: folders.ui(),
    history: history.ui(),
    info: info.ui(),
    addDocuments: addDocuments.ui(),
    moveDocument: moveDocument.ui(),
    rename: rename.ui(),
    trash: trash.ui(),
  },
  ui: ui.define({
    screens: [
      ui.screen("documents", (s) => {
        const q = s.query("documents", ui.call(documents, {}).rows(documentsReply.f.documents).paged());
        const picked = s.query("folders", ui.call(folders, {}).rows(foldersReply.f.folders));
        const events = s.query("document_history", ui.call(history, {}).rows(historyReply.f.events));
        const here = s.query("folder_info", ui.call(info, {}));
        const add = s.action("add_documents", (a) => a.call(addDocuments, { folder: ui.moved.folder() }));
        const newFolder = s.action("new_folder", (a) => a.toast("New folder"));
        const move = s.rowAction("move_document", q, (a, r) =>
          a.call(moveDocument, { id: r.get(doc.id), folder: ui.moved.folder(doc.id) }).onError((e) => e.toastError()),
        );
        const renameIt = s.rowAction("rename_document", q, (a, r) => a.call(rename, { id: r.get(doc.id) }));
        const trashIt = s.rowAction("trash_document", q, (a, r) =>
          a.confirm(ui.confirm.danger("Move to Trash?")).call(trash, { id: r.get(doc.id) }),
        );
        // the docs' example, every option
        return ui
          .files(q, doc.id, doc.name)
          .file(doc.file)
          .folder(doc.isFolder, documentsRequest.f.folder, documentsReply.f.path)
          .count(doc.items)
          .columnAs(doc.updatedAt, "Modified", "date")
          .columnAs(doc.updatedBy, "Modified by", "member")
          .upload(add, addDocumentsRequest.f.files)
          .uploadLabel("Upload")
          .newFolder(newFolder)
          .moves(move)
          .picker(picked, foldersRequest.f.parent, folder.f.id, folder.f.name)
          .actions(() => [
            ui.fileAction("Rename…", renameIt).icon("pencil").shortcut("F2"),
            ui.fileAction("Move to Trash", trashIt).icon("trash-2").shortcut("Delete").danger().bulk(),
          ])
          .detail(doc.client, "Client")
          .detail(doc.tags, "Tags")
          .history(events, historyRequest.f.id, event.f.actor, event.f.what, event.f.at)
          .search(documentsRequest.f.q, doc.location)
          .views(["list", "grid"])
          .notice(here.field(folderInfo.f.notice))
          .editable(here.field(folderInfo.f.canEdit))
          .rowEditable(doc.canEdit)
          .compact()
          .empty("This folder is empty")
          .help("Drop files here to upload them to this folder");
      }),
      ui.screen("attachments", (s) => {
        const q = s.query("documents", ui.call(documents, {}).rows(documentsReply.f.documents));
        const add = s.action("add_flat", (a) => a.call(addDocuments, {}));
        return ui.files(q, doc.id, doc.name).file(doc.file).upload(add, addDocumentsRequest.f.files);
      }),
    ],
  }),
});

// The store of the descriptor's fixture (`store()` in crates/descriptor/src/ui_files_tests.rs).
const STORE = {
  files: {
    query: "documents", key: "id", name: "name", file: "file",
    folder: { field: "is_folder", arg: "folder", path: "path", count: "items" },
    columns: [{ field: "updated_at", label: "Modified", format: { date: {} } },
              { field: "updated_by", label: "Modified by", format: { member: {} } }],
    upload: { action: "add_documents", files: "files", label: "Upload" },
    new_folder: "new_folder",
    move: "move_document",
    picker: { query: "folders", arg: "parent", key: "id", name: "name" },
    actions: [{ label: "Rename…", action: "rename_document", icon: "pencil", shortcut: "F2" },
              { label: "Move to Trash", action: "trash_document", icon: "trash-2", shortcut: "Delete",
                danger: true, bulk: true }],
    details: [{ field: "client", label: "Client" }, { field: "tags", label: "Tags" }],
    history: { query: "document_history", arg: "id", member: "actor", text: "what", at: "at" },
    search: { arg: "q", location: "location" },
    views: ["list", "grid"],
    notice: { data: { query: "folder_info", field: "notice" } },
    editable: { data: { query: "folder_info", field: "can_edit" } },
    row_editable: "can_edit",
    density: "compact",
    empty: "This folder is empty",
    help: "Drop files here to upload them to this folder",
  },
};

test("a file store describes as the contract's fixture writes it", () => {
  assert.deepEqual(docs.check(), []);
  const d = docs.describe();
  assert.equal(d.ui.catalog, 6);
  assert.deepEqual(d.ui.screens[0].layout, STORE);
});

test("a flat store leaves the defaults out", () => {
  const layout = docs.describe().ui.screens[1].layout;
  assert.deepEqual(layout, { files: { query: "documents", key: "id", name: "name", file: "file", upload: { action: "add_flat", files: "files" } } });
});

test("the target folder is read by the move and upload actions", () => {
  const actions = docs.describe().ui.screens[0].actions;
  const steps = (name) => actions.find((a) => a.name === name).steps;
  assert.deepEqual(steps("add_documents"), [{ call: { endpoint: "AddDocuments", args: [{ field: "folder", value: { move: "folder" } }] } }]);
  assert.deepEqual(steps("move_document"), [
    { call: { endpoint: "MoveDocument", args: [{ field: "id", value: { row: "id" } }, { field: "folder", value: { move: "folder" } }] } },
  ]);
  assert.equal(actions.find((a) => a.name === "move_document").on_error[0].toast.error, true);
});

test("a count needs the folders first; folders declared again keep the count", () => {
  const q = { name: "documents" };
  assert.throws(() => ui.files(q, doc.id, doc.name).count(doc.items), /declare the folders first/);
  const store = ui.files(q, doc.id, doc.name).folder(doc.isFolder, documentsRequest.f.folder, documentsReply.f.path).count(doc.items);
  store.folder(doc.isFolder, documentsRequest.f.folder, documentsReply.f.path);
  assert.equal(store.json().files.folder.count, "items");
});

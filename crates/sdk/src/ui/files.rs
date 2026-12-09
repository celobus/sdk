//! Catalog revision 6: the file store [`files`], its actions [`file_action`],
//! its views [`FilesView`] and the drop value [`moved::folder`].
//!
//! ```ignore
//! let docs = s.query("documents", Query::call(documents).rows(DocsReply::documents).paged());
//! let move_doc = s.row_action("move_document", &docs, |a, r| a
//!     .call(move_document, |c| c.arg(MoveRequest::id, r.get(Doc::id))
//!         .arg(MoveRequest::folder, moved::folder(Doc::id)))
//!     .on_error(|e| e.toast_error()));
//! files(&docs, Doc::id, Doc::name)
//!     .file(Doc::file)
//!     .folder(Doc::is_folder, DocsRequest::folder, DocsReply::path).count(Doc::items)
//!     .upload(&add, AddDocsRequest::files).new_folder(&new_folder).moves(&move_doc)
//!     .actions(|_| [file_action("Rename…", &rename).icon("pencil").shortcut("F2")])
//! ```
//!
//! What the builder refuses by type, each next to the same line that compiles. The item's name is a string:
//!
//! ```
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>) -> N {
//! files(q, Doc::id, Doc::name).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>) -> N {
//! files(q, Doc::id, Doc::items).into()
//! # }
//! # fn main() {}
//! ```
//!
//! The item's file is a single `File`:
//!
//! ```
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>) -> N {
//! files(q, Doc::id, Doc::name).file(Doc::file).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>) -> N {
//! files(q, Doc::id, Doc::name).file(Doc::files).into()
//! # }
//! # fn main() {}
//! ```
//!
//! A folder row is marked by a bool, and its count is an int:
//!
//! ```
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Crumb { pub id: Uuid, pub name: String }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Reply { pub documents: Vec<Doc>, pub path: Vec<Crumb> }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Request { pub folder: Uuid }
//! # fn store(q: &Q<Reply, Doc>) -> N {
//! files(q, Doc::id, Doc::name).folder(Doc::is_folder, Request::folder, Reply::path).count(Doc::items).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Crumb { pub id: Uuid, pub name: String }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Reply { pub documents: Vec<Doc>, pub path: Vec<Crumb> }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Request { pub folder: Uuid }
//! # fn store(q: &Q<Reply, Doc>) -> N {
//! files(q, Doc::id, Doc::name).folder(Doc::name, Request::folder, Reply::path).count(Doc::items).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Crumb { pub id: Uuid, pub name: String }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Reply { pub documents: Vec<Doc>, pub path: Vec<Crumb> }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Request { pub folder: Uuid }
//! # fn store(q: &Q<Reply, Doc>) -> N {
//! files(q, Doc::id, Doc::name).folder(Doc::is_folder, Request::folder, Reply::path).count(Doc::name).into()
//! # }
//! # fn main() {}
//! ```
//!
//! The crumbs are a list in the store query's answer, not a row field:
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Crumb { pub id: Uuid, pub name: String }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Reply { pub documents: Vec<Doc>, pub path: Vec<Crumb> }
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Request { pub folder: Uuid }
//! # fn store(q: &Q<Reply, Doc>) -> N {
//! files(q, Doc::id, Doc::name).folder(Doc::is_folder, Request::folder, Doc::files).into()
//! # }
//! # fn main() {}
//! ```
//!
//! An upload takes `File` or `Vec<File>`:
//!
//! ```
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>, a: &ActionRef) -> N {
//! files(q, Doc::id, Doc::name).upload(a, Doc::files).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>, a: &ActionRef) -> N {
//! files(q, Doc::id, Doc::name).upload(a, Doc::name).into()
//! # }
//! # fn main() {}
//! ```
//!
//! An item's actions are [`file_action`]s, not menu items:
//!
//! ```
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>, a: &ActionRef) -> N {
//! files(q, Doc::id, Doc::name).actions(|_| [file_action("Rename…", a)]).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>, a: &ActionRef) -> N {
//! files(q, Doc::id, Doc::name).actions(|_| [menu_item("Rename…", a)]).into()
//! # }
//! # fn main() {}
//! ```
//!
//! Whether a row may be changed is a bool row field:
//!
//! ```
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>) -> N {
//! files(q, Doc::id, Doc::name).row_editable(Doc::is_folder).into()
//! # }
//! # fn main() {}
//! ```
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::ui::*;
//! # #[derive(Message, Clone, Debug, Default)]
//! # pub struct Doc { pub id: Uuid, pub name: String, pub items: i32, pub file: Option<File>, pub files: Vec<File>, pub is_folder: bool }
//! # fn store<Resp>(q: &Q<Resp, Doc>) -> N {
//! files(q, Doc::id, Doc::name).row_editable(Doc::name).into()
//! # }
//! # fn main() {}
//! ```

use std::marker::PhantomData;

use super::*;
use celobus_descriptor::ui as d;

/// A file store's views: the list, the grid of thumbnails.
pub use celobus_descriptor::ui::FilesView;

/// The field types an upload takes the files in: one `File` or a list of them.
pub trait UploadFiles {}
impl UploadFiles for crate::File {}
impl UploadFiles for Option<crate::File> {}
impl UploadFiles for Vec<crate::File> {}

/// The int field types: a folder's count of items.
pub trait IntField {}
impl IntField for i32 {}
impl IntField for i64 {}
impl IntField for Option<i32> {}
impl IntField for Option<i64> {}

// ---------------------------------------------------------------------------------------------- actions

/// An action of a file store on an item: [`file_action`].
pub struct FileActionB(d::FilesAction);

/// An action on an item, with the item's row (`{row}`): the row menu and the details' `…`.
pub fn file_action(label: impl Into<Txt>, action: &ActionRef) -> FileActionB {
    FileActionB(d::FilesAction {
        label: txt(label),
        action: action.0.clone(),
        icon: None,
        shortcut: None,
        danger: false,
        bulk: false,
        visible: None,
        enabled: None,
    })
}

impl FileActionB {
    /// An icon before the label, by its name in the kit.
    pub fn icon(mut self, icon: &str) -> Self {
        self.0.icon = Some(icon.into());
        self
    }

    /// The key that runs it on the focused item: `F2`, `Delete` (with its own confirm step), `Enter` or a capital
    /// letter; each once in a store, and `M` is Move to's.
    pub fn shortcut(mut self, key: &str) -> Self {
        self.0.shortcut = Some(key.into());
        self
    }

    /// A destructive action (Move to Trash, delete).
    pub fn danger(mut self) -> Self {
        self.0.danger = true;
        self
    }

    /// Also on the selection bar: run once per selected item.
    pub fn bulk(mut self) -> Self {
        self.0.bulk = true;
        self
    }

    /// Shown only when the condition holds (it reads the item: `r.get(..)`).
    pub fn when(mut self, c: Cond) -> Self {
        self.0.visible = Some(c.0);
        self
    }

    /// Enabled only when the condition holds.
    pub fn enabled(mut self, c: Cond) -> Self {
        self.0.enabled = Some(c.0);
        self
    }
}

// ---------------------------------------------------------------------------------------------- the store

/// A file store being built over the answers `Resp` of its query and rows of type `R`: [`files`].
pub struct FilesB<Resp, R> {
    f: d::Files,
    _r: PhantomData<fn() -> (Resp, R)>,
}

/// A file store (catalog 6): the rows of a `read_only` query as files and folders, `key` the field naming an item,
/// `name` its display name. The client draws the list or the grid, the details panel (not in a compact store), the
/// viewer, Download and Copy link, and its gestures (selection, drag, keyboard, Move to); every write is one of the plugin's actions, and
/// who sees a file is who may read the row that holds it. Without `.folder(..)` the store is flat (a record's
/// attachments).
pub fn files<Resp, R, K>(
    q: &Q<Resp, R>,
    key: Field<R, K>,
    name: Field<R, String>,
) -> FilesB<Resp, R> {
    FilesB {
        f: d::Files {
            query: q.name.clone(),
            key: key.name.into(),
            name: name.name.into(),
            file: None,
            folder: None,
            columns: vec![],
            upload: None,
            new_folder: None,
            r#move: None,
            picker: None,
            actions: vec![],
            details: vec![],
            history: None,
            search: None,
            views: None,
            notice: None,
            editable: None,
            row_editable: None,
            density: d::FilesDensity::Page,
            empty: None,
            help: None,
        },
        _r: PhantomData,
    }
}

fn files_field<R, T>(
    f: Field<R, T>,
    label: impl Into<Txt>,
    format: Option<Format>,
) -> d::FilesField {
    d::FilesField {
        field: f.name.into(),
        label: txt(label),
        format,
    }
}

impl<Resp, R> FilesB<Resp, R> {
    /// The item's file: a single `File` row field, empty on folder rows. Images get their preview as the thumbnail,
    /// other files their type's glyph.
    pub fn file<T: OneFile>(mut self, f: Field<R, T>) -> Self {
        self.f.file = Some(f.name.into());
        self
    }

    /// Folders: `field` marks folder rows; `arg`, a request field of the store's query of the key's type, gets the
    /// opened folder's key (absent: the root); `path`, a field of the query's answer, lists the folders below the
    /// root down to the open one as `{id, name}` rows (the client draws the root's crumb, "All files", before them).
    pub fn folder<Req, A, C>(
        mut self,
        field: Field<R, bool>,
        arg: Field<Req, A>,
        path: Field<Resp, Vec<C>>,
    ) -> Self {
        self.f.folder = Some(d::FilesFolder {
            field: field.name.into(),
            arg: arg.name.into(),
            path: path.name.into(),
            count: None,
        });
        self
    }

    /// An int field of folder rows: how many items the folder holds ("12 files"; declare the folders first).
    pub fn count<T: IntField>(mut self, f: Field<R, T>) -> Self {
        self.f
            .folder
            .as_mut()
            .expect("declare the folders first: .folder(field, arg, path)")
            .count = Some(f.name.into());
        self
    }

    /// An extra column of the list (and the grid tile's meta line), as text; at most 4 columns.
    pub fn column<T>(mut self, f: Field<R, T>, label: impl Into<Txt>) -> Self {
        self.f.columns.push(files_field(f, label, None));
        self
    }

    /// An extra column in a format of the kit (`Format::Date {}`, `Format::Member {}`: an avatar and a name).
    pub fn column_as<T>(mut self, f: Field<R, T>, label: impl Into<Txt>, format: Format) -> Self {
        self.f.columns.push(files_field(f, label, Some(format)));
        self
    }

    /// A field of the details panel, under the client's preview or file card; at most 8. A compact store has no
    /// details panel: its fields go into columns.
    pub fn detail<T>(mut self, f: Field<R, T>, label: impl Into<Txt>) -> Self {
        self.f.details.push(files_field(f, label, None));
        self
    }

    /// A field of the details panel in a format of the kit.
    pub fn detail_as<T>(mut self, f: Field<R, T>, label: impl Into<Txt>, format: Format) -> Self {
        self.f.details.push(files_field(f, label, Some(format)));
        self
    }

    /// Uploads: each file goes up as it is picked or dropped (the field's `accept` and `max_size` checked first),
    /// then `a` runs once per batch with their ids in `files`, a `File` or `Vec<File>` field of the request of its
    /// first call. With folders it may read `moved::folder(..)`: the open folder, or the folder the files were
    /// dropped on.
    pub fn upload<Req, T: UploadFiles>(mut self, a: &ActionRef, files: Field<Req, T>) -> Self {
        self.f.upload = Some(d::GalleryUpload {
            action: a.0.clone(),
            files: files.name.into(),
            label: None,
        });
        self
    }

    /// The upload button's label (declare the upload first).
    pub fn upload_label(mut self, t: impl Into<Txt>) -> Self {
        self.f
            .upload
            .as_mut()
            .expect("declare the upload first: .upload(action, files)")
            .label = Some(txt(t));
        self
    }

    /// The New folder button runs this action (usually opening the plugin's own dialog); it may read
    /// `moved::folder(..)`, the open folder (empty at the root). Needs folders.
    pub fn new_folder(mut self, a: &ActionRef) -> Self {
        self.f.new_folder = Some(a.0.clone());
        self
    }

    /// What a drop of items on a folder row or a crumb, or the client's Move to, runs: once per moved item, with
    /// its row and `moved::folder(..)` (the target's key; empty for the root), which its call must pass. The items
    /// leave the list at once and come back with the error's message in a toast. Needs folders.
    pub fn moves(mut self, a: &ActionRef) -> Self {
        self.f.r#move = Some(a.0.clone());
        self
    }

    /// Move to's folders: a `read_only` query of folders by parent; `arg`, a field of its request, gets the
    /// parent's key (absent: the root); `key` and `name` are its rows' fields. Without it Move to is not offered
    /// (drag still works); it needs `.moves(..)`.
    pub fn picker<PResp, P, Req, A, PK>(
        mut self,
        q: &Q<PResp, P>,
        arg: Field<Req, A>,
        key: Field<P, PK>,
        name: Field<P, String>,
    ) -> Self {
        self.f.picker = Some(d::FilesPicker {
            query: q.name.clone(),
            arg: arg.name.into(),
            key: key.name.into(),
            name: name.name.into(),
        });
        self
    }

    /// The plugin's actions on an item ([`file_action`], at most 8): the row menu and the details' `…`; `bulk` ones
    /// also on the selection bar. The client adds Open (the details; in a compact store the viewer), Download, Copy
    /// link and Move to.
    pub fn actions<I: IntoIterator<Item = FileActionB>>(
        mut self,
        f: impl FnOnce(Row<R>) -> I,
    ) -> Self {
        self.f.actions = f(Row::new()).into_iter().map(|a| a.0).collect();
        self
    }

    /// The details panel's history of an item: a `read_only` query of events whose request field `arg` gets the
    /// item's key; each row's `member` (a member id), `text` and `at`. Not shown by a compact store.
    pub fn history<HResp, E, Req, A, M, T>(
        mut self,
        q: &Q<HResp, E>,
        arg: Field<Req, A>,
        member: Field<E, M>,
        text: Field<E, String>,
        at: Field<E, T>,
    ) -> Self {
        self.f.history = Some(d::FilesHistory {
            query: q.name.clone(),
            arg: Some(arg.name.into()),
            member: member.name.into(),
            text: text.name.into(),
            at: at.name.into(),
        });
        self
    }

    /// Search: `arg`, a string request field of the store's query, gets the text once typing stops; `location`, a
    /// string row field, is the Location column while a search is shown. Its scope is the plugin's.
    pub fn search<Req>(mut self, arg: Field<Req, String>, location: Field<R, String>) -> Self {
        self.f.search = Some(d::FilesSearch {
            arg: arg.name.into(),
            location: location.name.into(),
        });
        self
    }

    /// The views offered, the first the default (absent: the list).
    pub fn views(mut self, views: impl IntoIterator<Item = FilesView>) -> Self {
        self.f.views = Some(views.into_iter().collect());
        self
    }

    /// A line under the title, with a lock, while the store is not editable ("View only · Amanda King manages this
    /// folder.").
    pub fn notice(mut self, t: impl Into<Txt>) -> Self {
        self.f.notice = Some(txt(t));
        self
    }

    /// Whether the member may change the store: a bool value (a field of an answer, a param,
    /// [`caller_has_role`]). Unless it is true, no upload, New folder, drag or Move to, and only the actions that
    /// call and open nothing; viewing and Download stay. The endpoints still decide.
    pub fn editable(mut self, v: impl IntoVal<bool>) -> Self {
        self.f.editable = Some(v.into_value());
        self
    }

    /// A bool row field: whether the member may change this item (as a card's `editable`).
    pub fn row_editable(mut self, f: Field<R, bool>) -> Self {
        self.f.row_editable = Some(f.name.into());
        self
    }

    /// Single-line rows, for a store that is a section of a record (the default: page rows with the type line). A
    /// compact store has no details panel: a click opens a file in the client's viewer when a browser can show it
    /// and downloads it otherwise; in a narrow side panel each row shows the name over its size and the columns.
    pub fn compact(mut self) -> Self {
        self.f.density = d::FilesDensity::Compact;
        self
    }

    /// What an empty folder says.
    pub fn empty(mut self, t: impl Into<Txt>) -> Self {
        self.f.empty = Some(txt(t));
        self
    }

    /// The foot hint.
    pub fn help(mut self, t: impl Into<Txt>) -> Self {
        self.f.help = Some(txt(t));
        self
    }
}

impl<Resp, R> From<FilesB<Resp, R>> for N {
    fn from(f: FilesB<Resp, R>) -> N {
        N::of(Kind::Files(f.f))
    }
}

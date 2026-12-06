//! A screen's and a dialog's param, and a state, that hold an entity id (`Id<Document>`) are written as
//! `ref:<plugin>.<entity>`, the plugin named as in a message's field, and validate.

use celobus_sdk::prelude::*;
use celobus_sdk::ui::*;

#[derive(Entity, Clone, Debug)]
pub struct Document {
    pub id: Id<Document>,
    pub name: String,
}

#[derive(Message, Clone, Debug)]
pub struct GetDocumentRequest {
    pub id: Id<Document>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentReply {
    pub name: String,
}

#[derive(Message, Clone, Debug)]
pub struct DocumentParams {
    pub id: Id<Document>,
}

#[derive(Message, Clone, Debug)]
pub struct RenameParams {
    pub id: Id<Document>,
    pub owner: Option<Id<platform::User>>,
}

pub const DOCUMENT: ScreenKey<DocumentParams> = ScreenKey::new("document");
pub const RENAME: OverlayKey<RenameParams> = OverlayKey::new("rename");

async fn get_document(_: Ctx, _: GetDocumentRequest) -> Result<DocumentReply> {
    Ok(DocumentReply::default())
}

fn plugin() -> Plugin {
    Plugin::new("atlas", "1.0.0")
        .entity::<Document>()
        .endpoint(Endpoint::new(get_document).ui().read_only())
        .ui(Ui::new().screen(Screen::build(DOCUMENT, |s| {
            let id = s.param(DocumentParams::id);
            s.state("picked", Id::<Document>::none());
            let doc = s.query(
                "doc",
                Query::call(get_document).arg(GetDocumentRequest::id, id),
            );
            s.overlay(Overlay::dialog(RENAME, |o| {
                let oid = o.param(RenameParams::id);
                o.title("Rename");
                o.state("target", Id::<Document>::none());
                let q = o.query(
                    "doc",
                    Query::call(get_document).arg(GetDocumentRequest::id, oid),
                );
                fields([item("Name", q.field(DocumentReply::name))])
            }));
            fields([item("Name", doc.field(DocumentReply::name))])
        })))
}

#[test]
fn an_entity_id_param_names_its_plugin() {
    let json = plugin().describe_json().expect("describes");
    let d = celobus_descriptor::parse(json.as_bytes()).expect("parses");
    let errors = celobus_descriptor::validate(&d);
    assert!(errors.is_empty(), "{errors:#?}\n{json}");
    let ui = d.ui.as_ref().unwrap();
    let screen = &ui.screens[0];
    assert_eq!(screen.params[0].ty, "ref:atlas.document");
    assert_eq!(screen.state[0].ty, "ref:atlas.document");
    let dialog = &screen.overlays[0];
    assert_eq!(dialog.params[0].ty, "ref:atlas.document");
    assert_eq!(dialog.params[1].ty, "ref:platform.user");
    assert_eq!(dialog.state[0].ty, "ref:atlas.document");
}

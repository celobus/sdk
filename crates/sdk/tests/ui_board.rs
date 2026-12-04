//! Catalog 5 described by the Rust SDK (a board, a gallery, covers and a map's popup) validates with the platform's
//! own validator and writes the shape of the contract.

use celobus_sdk::prelude::*;
use celobus_sdk::ui::Row;
use celobus_sdk::ui::*;

#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stage {
    #[default]
    Lead,
    Won,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Deal {
    pub id: String,
    pub title: String,
    pub stage: Stage,
    pub owner: String,
    pub amount: Decimal,
    pub signed: bool,
    pub cover: Option<File>,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListDealsRequest {
    pub stage: Stage,
    pub page_token: String,
    pub page_size: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListDealsResponse {
    pub deals: Vec<Deal>,
    pub next_page_token: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct MoveDealRequest {
    pub id: String,
    pub stage: Stage,
    pub owner: String,
    pub before: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Photo {
    pub id: String,
    pub file: File,
    pub is_cover: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct PhotosRequest {}

#[derive(Message, Clone, Debug, Default)]
pub struct PhotosResponse {
    pub photos: Vec<Photo>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AddPhotosRequest {
    pub files: Vec<File>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Done {
    pub ok: bool,
}

async fn list_deals(_: Ctx, _: ListDealsRequest) -> Result<ListDealsResponse> {
    Ok(ListDealsResponse::default())
}

async fn move_deal(_: Ctx, _: MoveDealRequest) -> Result<Done> {
    Ok(Done::default())
}

async fn photos(_: Ctx, _: PhotosRequest) -> Result<PhotosResponse> {
    Ok(PhotosResponse::default())
}

async fn add_photos(_: Ctx, _: AddPhotosRequest) -> Result<Done> {
    Ok(Done::default())
}

#[derive(Message, Clone, Debug, Default)]
pub struct Params {}

const DEALS: ScreenKey<Params> = ScreenKey::new("deals");

fn plugin() -> Plugin {
    let screen = Screen::build(DEALS, |s| {
        let deals = s.query(
            "deals",
            Query::call(list_deals)
                .rows(ListDealsResponse::deals)
                .paged(),
        );
        let pics = s.query("photos", Query::call(photos).rows(PhotosResponse::photos));
        let mv = s.row_action("move_deal", &deals, |a, r| {
            a.call(move_deal, |c| {
                c.arg(MoveDealRequest::id, r.get(Deal::id))
                    .arg(MoveDealRequest::stage, moved::column(Deal::stage))
                    .arg(MoveDealRequest::owner, moved::lane(Deal::owner))
                    .arg(MoveDealRequest::before, moved::before(Deal::id))
            })
        });
        let open = s.row_action("open", &deals, |a, r| a.toast(r.get(Deal::title)));
        let up = s.action("add_photos", |a| a.call(add_photos, |c| c));
        stack([
            kanban(&deals, Deal::id)
                .columns(
                    Deal::stage,
                    [
                        column(Stage::Lead, "Lead").collapsed().limit(5),
                        column(Stage::Won, "Won")
                            .tone(Tone::Ok)
                            .limit_block(3)
                            .no_add()
                            .accepts(
                                |r: Row<Deal>| r.get(Deal::signed).eq(lit(true)),
                                "Needs a signed quote.",
                            ),
                    ],
                )
                .lanes(Deal::owner, [lane("ana", "Ana"), lane("bo", "Bo")])
                .page_by(ListDealsRequest::stage, 20)
                .card(|c| {
                    c.title(Deal::title)
                        .money_in(Deal::amount, "USD")
                        .cover(Deal::cover)
                        .cover_icon("building-2")
                })
                .open(&open)
                .moves(&mv)
                .into(),
            gallery(&pics, Photo::id, Photo::file)
                .cover(Photo::is_cover)
                .upload(&up, AddPhotosRequest::files)
                .upload_label("Add photos")
                .into(),
            list(&deals, Deal::title)
                .cover(Deal::cover)
                .cover_initials()
                .into(),
        ])
    });
    Plugin::new("boards", "1.0.0")
        .endpoint(Endpoint::new(list_deals).ui().read_only())
        .endpoint(Endpoint::new(photos).ui().read_only())
        .endpoint(
            Endpoint::new(move_deal)
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(add_photos)
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .ui(Ui::new().screen(screen))
}

#[test]
fn a_board_a_gallery_and_covers_describe_and_validate() {
    let json = plugin().describe_json().expect("describes");
    let d = celobus_descriptor::parse(json.as_bytes()).expect("parses");
    let errors = celobus_descriptor::validate(&d);
    assert!(errors.is_empty(), "{errors:#?}\n{json}");
    let ui = d.ui.as_ref().unwrap();
    assert_eq!(ui.catalog, 5);
    let r = celobus_descriptor::ui_check::requirements(ui);
    assert_eq!(r["deals"].compat(4), "unsupported");
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let screen = &v["ui"]["screens"][0];
    let args = &screen["actions"][0]["steps"][0]["call"]["args"];
    assert_eq!(args[1]["value"], serde_json::json!({ "move": "column" }));
    assert_eq!(args[2]["value"], serde_json::json!({ "move": "lane" }));
    assert_eq!(args[3]["value"], serde_json::json!({ "move": "before" }));
    let k = &screen["layout"]["stack"]["children"][0]["kanban"];
    assert_eq!(k["columns"]["by"], "stage");
    assert_eq!(k["columns"]["list"][0]["value"], "lead");
    assert_eq!(
        k["columns"]["list"][0]["limit"],
        serde_json::json!({ "max": 5 })
    );
    assert_eq!(
        k["columns"]["list"][1]["limit"],
        serde_json::json!({ "max": 3, "mode": "block" })
    );
    assert_eq!(k["columns"]["list"][1]["add"], false);
    assert_eq!(k["lanes"]["list"][1]["value"], "bo");
    assert_eq!(k["card"]["cover_fallback"]["icon"], "building-2");
    assert_eq!(k["page"], serde_json::json!({ "arg": "stage", "size": 20 }));
    let g = &screen["layout"]["stack"]["children"][1]["gallery"];
    assert_eq!(g["upload"]["files"], "files");
    assert_eq!(g["cover"]["field"], "is_cover");
    let l = &screen["layout"]["stack"]["children"][2]["list"];
    assert_eq!(l["cover_fallback"]["initials"], true);
}

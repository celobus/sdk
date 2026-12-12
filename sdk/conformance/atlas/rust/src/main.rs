//! The SDK conformance plugin `atlas`: time travel and maps (catalog revision 4) as one small plugin, the same in
//! Rust, TypeScript and C#. A board of cards over a quarters clock: every read (flow, state, scheduled), every control,
//! every grain, a window, a second pin with what Compare offers first, the cut of a running period, a state's date and
//! a grid's compared column; two maps over the plugin's `maps` connection with every layer type, their roles,
//! options and selections, one of them comparing two dates. A sessions screen with an assistant in delegated mode,
//! narrowed by its scopes (the plugin's `read` and `propose`, the dependency's `crm:read`) and taking calls only with
//! `propose`: a new session starts it for the person who writes, a message to an open one is forwarded in its
//! writer's request, and the head shows whose rights the run acts with (the speaker's). Offers whose update and win
//! need `propose` and whose commission reads only with `sensitive`, which the assistant does not hold; an endpoint
//! that writes to the dependency `crm`, which refuses the assistant's runs (`crm:write` is not among its scopes). A
//! listings screen of catalog revision 5: a board with columns and lanes from queries (every column part, a rule
//! reading the target column, totals, per-column pages, a card with a cover, open, move, add and a menu; editable
//! for the members holding `manager` or `workspace.admin`, each card as its row says, its menu item for managers), a
//! board with listed columns and fixed lanes (a tone, a collapsed column, a warning and a blocking limit, a column
//! without add and with its own rule) whose move opens a dialog, a record header with a cover, a gallery with every
//! slot, editable as the record says, and covers on a table, its compact row, a list and a map's popup. A documents
//! screen of catalog revision 6: a file store with every option (folders, crumbs and counts, list and grid, columns,
//! upload and New folder into the open folder, moves by drag and Move to, rename by dialog and a bulk Move to Trash,
//! details and history, search, a notice, editable as a query and each row say) over an entity of documents, and a
//! client's attachments as a flat, compact store. Its `--describe` must equal `../descriptor.json`, as the
//! TypeScript and C# versions' must (`scripts/sdk-conformance.sh`).

use celobus_sdk::access::{Access, Rel};
use celobus_sdk::prelude::*;
use celobus_sdk::ui::Row;
use celobus_sdk::ui::*;

pub const MANAGER: Role = Role::new("manager").title("Deal manager");
pub const PROPOSE: Scope = Scope::new("propose").title("Propose and change offers");
pub const SENSITIVE: Scope = Scope::new("sensitive").title("See commissions").sensitive();

// Where an offer is.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OfferStage {
    #[default]
    Open,
    Won,
    Lost,
}

// A lead of the dependency `crm`, which the plugin reads (as `celobus plugin add crm --reads lead` generates it).
#[derive(Entity, Clone, Debug)]
#[entity(plugin = "crm", key = uuid)]
pub struct Lead {
    pub id: Id<Lead>,
    pub name: String,
}
impl Exported for Lead {}

// An offer on a deal: its owner, its stage and the commission only managers holding `sensitive` read; the CRM's lead
// it is made to, which takes its offers when it is deleted for good, and the lead that referred it, cleared then.
#[derive(Entity, Clone, Debug)]
pub struct Offer {
    pub id: Id<Offer>,
    pub owner_id: Id<platform::User>,
    pub name: String,
    pub stage: OfferStage,
    pub commission: Option<Decimal>,
    #[col(on_delete = cascade)]
    pub lead_id: Id<Lead>,
    #[col(on_delete = set_null)]
    pub referrer_id: Option<Id<Lead>>,
}

/// The owner and managers read and create offers; changing one, and marking it won (managers only), also needs
/// `propose`; the commission reads for managers holding `sensitive`.
fn offer_access() -> Access<Offer> {
    Access::build(|a| {
        let owner = a.relation("owner", Rel::column(Offer::owner_id));
        a.read(owner.clone() | MANAGER);
        a.create(owner.clone() | MANAGER);
        a.update(owner | MANAGER).scope(PROPOSE);
        a.guard(Offer::stage)
            .to(OfferStage::Won, MANAGER)
            .scope(PROPOSE);
        a.mask(Offer::commission, [MANAGER]).scope(SENSITIVE);
    })
}

#[derive(Message, Clone, Debug, Default)]
pub struct ForwardRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Forwarded {
    pub ok: bool,
}

// A period of the clock: a quarter, its total, whether it still runs.
#[derive(Message, Clone, Debug, Default)]
pub struct Quarter {
    pub key: String,
    pub label: String,
    pub ends: String,
    pub total: Decimal,
    pub running: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct QuartersRequest {}

#[derive(Message, Clone, Debug, Default)]
pub struct QuartersResponse {
    pub quarters: Vec<Quarter>,
}

// A deal at a place: where it is and where it goes, its price, its district's outline (GeoJSON text) and how the
// map colours it.
#[derive(Message, Clone, Debug, Default)]
pub struct Deal {
    pub id: String,
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub to_lat: f64,
    pub to_lon: f64,
    pub price: Decimal,
    pub outline: String,
    pub ours: bool,
    pub group: String,
    pub stage: String,
    pub flag: bool,
    pub frame: String,
    // new, still or gone
    pub state: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DealsRequest {
    pub quarter: String,
    pub window: i32,
    pub area: String,
    pub upto: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DealsResponse {
    pub deals: Vec<Deal>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DaySales {
    pub day: Date,
    pub total: Decimal,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DaysRequest {
    pub quarter: String,
    pub upto: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DaysResponse {
    pub days: Vec<DaySales>,
    pub total: Decimal,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AtlasParams {
    pub quarter: Option<String>,
    pub window: Option<i32>,
    pub then: Option<String>,
    pub area: Option<String>,
    pub district: Option<String>,
    pub upto: Option<i32>,
}

pub const ATLAS: ScreenKey<AtlasParams> = ScreenKey::new("atlas");

// A session with an agent in a sidebar (catalog 4): its title, line, time, agent tile and section.
#[derive(Message, Clone, Debug, Default)]
pub struct Session {
    pub id: String,
    pub title: String,
    pub line: String,
    pub when: String,
    pub icon: String,
    pub engine: String,
    pub section: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct SessionsRequest {
    pub q: String,
    pub page_token: String,
    pub page_size: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct SessionsResponse {
    pub sessions: Vec<Session>,
    pub next_page_token: String,
}

// Someone in a session: a person (avatar) or an agent (icon, engine).
#[derive(Message, Clone, Debug, Default)]
pub struct Member {
    pub name: String,
    pub title: String,
    pub avatar: String,
    pub icon: String,
    pub engine: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct SessionRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct SessionView {
    pub title: String,
    pub icon: String,
    pub engine: String,
    pub members: Vec<Member>,
    pub agents: Vec<Member>,
    pub rights: Vec<String>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct PostRequest {
    pub id: String,
    pub to: String,
    pub text: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Posted {
    pub ok: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct SessionsParams {
    pub id: Option<String>,
}

pub const SESSIONS: ScreenKey<SessionsParams> = ScreenKey::new("sessions");

// Where a listing is (catalog 5): the columns of the listings board.
#[derive(Message, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListingStage {
    #[default]
    Lead,
    Listed,
    Offer,
    Sold,
}

// A listing on the board: its stage and agent (the board's columns and lanes), a price, labels, a cover.
#[derive(Message, Clone, Debug, Default)]
pub struct Listing {
    pub id: String,
    pub title: String,
    pub line: String,
    pub stage: ListingStage,
    pub agent: String,
    pub owner_id: String,
    pub price: Decimal,
    pub currency: String,
    pub labels: Vec<String>,
    pub signed: bool,
    pub cover: Option<File>,
    pub lat: f64,
    pub lon: f64,
    pub can_edit: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingsRequest {
    pub stage: ListingStage,
    pub page_token: String,
    pub page_size: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingsResponse {
    pub listings: Vec<Listing>,
    pub next_page_token: String,
}

// A stage as the plugin's members define it: the board's columns from a query.
#[derive(Message, Clone, Debug, Default)]
pub struct StageRow {
    pub id: ListingStage,
    pub name: String,
    pub tone: String,
    pub position: i32,
    pub folded: bool,
    pub wip: i32,
    pub wip_mode: String,
    pub open: bool,
    pub needs_signed: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct StagesResponse {
    pub stages: Vec<StageRow>,
}

// An agent of the office: the board's lanes from a query.
#[derive(Message, Clone, Debug, Default)]
pub struct AgentRow {
    pub id: String,
    pub name: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AgentsResponse {
    pub agents: Vec<AgentRow>,
}

// A column's numbers: how many listings and their sum.
#[derive(Message, Clone, Debug, Default)]
pub struct StageTotal {
    pub stage: ListingStage,
    pub count: i64,
    pub price: Decimal,
}

#[derive(Message, Clone, Debug, Default)]
pub struct TotalsResponse {
    pub totals: Vec<StageTotal>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct MoveListingRequest {
    pub id: String,
    pub stage: ListingStage,
    pub agent: String,
    pub before: String,
    pub index: i32,
    pub note: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct NewListingRequest {
    pub stage: ListingStage,
    pub agent: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingStagesRequest {}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingAgentsRequest {}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingTotalsRequest {}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct PhotosRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ArchiveListingRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct SetCoverRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DeletePhotoRequest {
    pub id: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingView {
    pub title: String,
    pub cover: Option<File>,
    pub can_edit: bool,
}

// A listing's photo: its file, caption and whether it is the cover.
#[derive(Message, Clone, Debug, Default)]
pub struct Photo {
    pub id: String,
    pub file: File,
    pub caption: String,
    pub is_cover: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct PhotosResponse {
    pub photos: Vec<Photo>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AddPhotosRequest {
    pub listing: String,
    pub files: Vec<File>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct MovePhotoRequest {
    pub id: String,
    pub after: String,
    pub index: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct Done {
    pub ok: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct ListingsParams {
    pub listing: Option<String>,
}

pub const LISTINGS: ScreenKey<ListingsParams> = ScreenKey::new("listings");

// What a move by dialog passes to its dialog: the card and the column it was dropped in.
#[derive(Message, Clone, Debug, Default)]
pub struct WhyMoveParams {
    pub id: String,
    pub stage: ListingStage,
}

pub const WHY_MOVE: OverlayKey<WhyMoveParams> = OverlayKey::new("why_move");

// A document of the firm (catalog 6): folders and files in one entity, a folder a row with `is_folder` set, each in
// its parent folder (none: the root).
#[derive(Entity, Clone, Debug)]
pub struct Document {
    pub id: Id<Document>,
    pub name: String,
    pub is_folder: bool,
    pub parent: Option<Id<Document>>,
    pub file: Option<File>,
    pub updated_by: Id<platform::User>,
    pub client: String,
    pub tags: Vec<String>,
}

// An item of the file store as the documents query answers it: the stored document with what the store also shows
// (a folder's count, when and by whom it changed, where a search found it, whether the caller may change it).
#[derive(Message, Clone, Debug)]
pub struct DocumentRow {
    pub id: Id<Document>,
    pub name: String,
    pub is_folder: bool,
    pub file: Option<File>,
    pub items: i32,
    pub updated_at: Timestamp,
    pub updated_by: Id<platform::User>,
    pub client: String,
    pub tags: Vec<String>,
    pub location: String,
    pub can_edit: bool,
}

// A folder by its key and name: a crumb of the path and a folder of Move to.
#[derive(Message, Clone, Debug)]
pub struct Crumb {
    pub id: Id<Document>,
    pub name: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentsRequest {
    pub folder: Option<Id<Document>>,
    pub q: String,
    pub page_token: String,
    pub page_size: i32,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentsReply {
    pub documents: Vec<DocumentRow>,
    pub path: Vec<Crumb>,
    pub next_page_token: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct FoldersRequest {
    pub parent: Option<Id<Document>>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct FoldersReply {
    pub folders: Vec<Crumb>,
}

// What happened to a document: who, what and when.
#[derive(Message, Clone, Debug)]
pub struct DocumentEvent {
    pub actor: Id<platform::User>,
    pub what: String,
    pub at: Timestamp,
}

#[derive(Message, Clone, Debug)]
pub struct DocumentHistoryRequest {
    pub id: Id<Document>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentHistoryReply {
    pub events: Vec<DocumentEvent>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct FolderInfoRequest {}

// Whether the caller may change the documents, and the line saying why not.
#[derive(Message, Clone, Debug, Default)]
pub struct FolderInfo {
    pub notice: String,
    pub can_edit: bool,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AttachmentsRequest {
    pub client: String,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AttachmentsReply {
    pub attachments: Vec<DocumentRow>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct AddDocumentsRequest {
    pub folder: Option<Id<Document>>,
    pub client: String,
    pub files: Vec<File>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct NewFolderRequest {
    pub parent: Option<Id<Document>>,
}

#[derive(Message, Clone, Debug)]
pub struct MoveDocumentRequest {
    pub id: Id<Document>,
    pub folder: Option<Id<Document>>,
}

#[derive(Message, Clone, Debug)]
pub struct RenameDocumentRequest {
    pub id: Id<Document>,
    pub name: String,
}

#[derive(Message, Clone, Debug)]
pub struct TrashDocumentRequest {
    pub id: Id<Document>,
}

#[derive(Message, Clone, Debug, Default)]
pub struct DocumentsParams {
    pub client: Option<String>,
}

pub const DOCUMENTS: ScreenKey<DocumentsParams> = ScreenKey::new("documents");

// What the rename dialog gets: the item.
#[derive(Message, Clone, Debug)]
pub struct RenameParams {
    pub id: Id<Document>,
}

pub const RENAME: OverlayKey<RenameParams> = OverlayKey::new("rename");

async fn quarters(_: Ctx, _: QuartersRequest) -> Result<QuartersResponse> {
    Ok(QuartersResponse::default())
}

async fn deals(_: Ctx, _: DealsRequest) -> Result<DealsResponse> {
    Ok(DealsResponse::default())
}

async fn days(_: Ctx, _: DaysRequest) -> Result<DaysResponse> {
    Ok(DaysResponse::default())
}

async fn listings(_: Ctx, _: ListingsRequest) -> Result<ListingsResponse> {
    Ok(ListingsResponse::default())
}

async fn listing_stages(_: Ctx, _: ListingStagesRequest) -> Result<StagesResponse> {
    Ok(StagesResponse::default())
}

async fn listing_agents(_: Ctx, _: ListingAgentsRequest) -> Result<AgentsResponse> {
    Ok(AgentsResponse::default())
}

async fn listing_totals(_: Ctx, _: ListingTotalsRequest) -> Result<TotalsResponse> {
    Ok(TotalsResponse::default())
}

async fn listing(_: Ctx, _: ListingRequest) -> Result<ListingView> {
    Ok(ListingView::default())
}

async fn photos(_: Ctx, _: PhotosRequest) -> Result<PhotosResponse> {
    Ok(PhotosResponse::default())
}

async fn move_listing(_: Ctx, _: MoveListingRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn new_listing(_: Ctx, _: NewListingRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn archive_listing(_: Ctx, _: ArchiveListingRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn add_photos(_: Ctx, _: AddPhotosRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn move_photo(_: Ctx, _: MovePhotoRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn set_cover(_: Ctx, _: SetCoverRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn delete_photo(_: Ctx, _: DeletePhotoRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn documents(_: Ctx, _: DocumentsRequest) -> Result<DocumentsReply> {
    Ok(DocumentsReply::default())
}

async fn folders(_: Ctx, _: FoldersRequest) -> Result<FoldersReply> {
    Ok(FoldersReply::default())
}

async fn document_history(_: Ctx, _: DocumentHistoryRequest) -> Result<DocumentHistoryReply> {
    Ok(DocumentHistoryReply::default())
}

async fn folder_info(_: Ctx, _: FolderInfoRequest) -> Result<FolderInfo> {
    Ok(FolderInfo::default())
}

async fn attachments(_: Ctx, _: AttachmentsRequest) -> Result<AttachmentsReply> {
    Ok(AttachmentsReply::default())
}

async fn add_documents(_: Ctx, _: AddDocumentsRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn new_folder(_: Ctx, _: NewFolderRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn move_document(_: Ctx, _: MoveDocumentRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn rename_document(_: Ctx, _: RenameDocumentRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn trash_document(_: Ctx, _: TrashDocumentRequest) -> Result<Done> {
    Ok(Done { ok: true })
}

async fn sessions(_: Ctx, _: SessionsRequest) -> Result<SessionsResponse> {
    Ok(SessionsResponse::default())
}

// The assistant of the sessions: it acts in delegated mode, for the person who wrote the turn it answers.
const ASSISTANT: &str = "assistant";
const ASSISTANT_TITLE: &str = "Assistant";

/// A session (its id is its run's) and whom a message goes to; whose rights its run acts with: the speaker of the
/// turn ("Laura"), none while no one has written.
async fn session(ctx: Ctx, req: SessionRequest) -> Result<SessionView> {
    let assistant = Member {
        name: ASSISTANT.into(),
        title: ASSISTANT_TITLE.into(),
        icon: "sparkles".into(),
        ..Default::default()
    };
    let mut view = SessionView {
        agents: vec![assistant],
        ..Default::default()
    };
    if req.id.is_empty() {
        return Ok(view);
    }
    let run = ctx.agents().get(&req.id).await?;
    if let Some(speaker) = run.speaker {
        view.rights = vec![speaker.display_name];
    }
    Ok(view)
}

/// Posts the caller's message. A new session starts the assistant in delegated mode with the caller its first speaker;
/// in an open one the message is forwarded in the caller's own request, so the turn that answers it acts for them.
async fn post(ctx: Ctx, req: PostRequest) -> Result<Posted> {
    if req.id.is_empty() {
        let options = RunOptions::default()
            .mode(AgentMode::Delegated)
            .session(true);
        ctx.agents().run_with(ASSISTANT, req.text, options).await?;
    } else {
        ctx.agents().send(&req.id, req.text).await?;
    }
    Ok(Posted { ok: true })
}

/// Copies an offer to the CRM as a lead. The call carries the caller's scopes: the assistant's runs reach this
/// endpoint (it needs `propose`), but hold only `crm:read` of the CRM, so its `UpdateLead` (a write) refuses them with
/// 403 `missing_scope`.
async fn forward(ctx: Ctx, req: ForwardRequest) -> Result<Forwarded> {
    ctx.call_raw("crm", "UpdateLead", json!({ "id": req.id }))
        .await?;
    Ok(Forwarded { ok: true })
}

// Sessions with agents as a chat with an assistant: a sidebar of sessions (an agent tile, the time, sections, the
// open one, a row menu, a search the endpoint answers, pages), the open session on the right (a head with a tile,
// faces, whose rights its run acts with, a text button and a menu; a composer with whom it goes to); a phone opens on
// the list.
fn sessions_screen() -> Screen {
    Screen::build(SESSIONS, |s| {
        let id = s.param(SessionsParams::id);
        let fresh = s.state_phone("fresh", true, false);
        let wide = s.state("wide", false);
        let q = s.state("q", String::new());
        let to = s.state("to", String::new());
        let rows = s.query(
            "sessions",
            Query::call(sessions)
                .arg(SessionsRequest::q, q.val())
                .rows(SessionsResponse::sessions)
                .paged()
                .debounce_ms(300),
        );
        let head = s.query(
            "session",
            Query::call(session)
                .arg(SessionRequest::id, id.or_empty())
                .when(not(id.val().empty())),
        );
        let agents = s.query(
            "agents",
            Query::call(session)
                .arg(SessionRequest::id, id.or_empty())
                .rows(SessionView::agents),
        );
        let open = s.row_action("open", &rows, |a, r| a.set_param(id, r.get(Session::id)));
        let rename = s.row_action("rename", &rows, |a, _| a.toast("Renamed"));
        let archive = s.row_action("archive", &rows, |a, _| a.toast("Archived"));
        let start = s.action("start", |a| a.set_param(id, none()).set(&fresh, lit(true)));
        let close = s.action("close", |a| a.set_param(id, none()).set(&fresh, lit(false)));
        let share = s.action("share", |a| a.toast("Shared"));
        let send = s.action("send", |a| {
            a.call(post, |c| {
                c.arg(PostRequest::id, id.or_empty())
                    .arg(PostRequest::to, form::to())
                    .arg(PostRequest::text, form::text())
            })
        });
        s.title("Sessions");
        split(
            stack([
                header("Sessions")
                    .icons([icon_button("plus", "New session", &start)])
                    .into(),
                list(&rows, Session::title)
                    .subtitle(Session::line)
                    .meta(Session::when)
                    .tile(Session::icon, Some(Session::engine))
                    .selected_param(&id, Session::id)
                    .section(Session::section)
                    .search("Find a session")
                    .search_state(&q)
                    .row_button(|_| {
                        menu([menu_item("Rename", &rename), menu_item("Archive", &archive)])
                    })
                    .open(&open)
                    .empty("No sessions yet")
                    .into(),
            ]),
            stack([
                header(head.field(SessionView::title))
                    .leading_tile(
                        head.field(SessionView::icon),
                        head.field(SessionView::engine),
                    )
                    .faces(head.field(SessionView::members), "Members", &share)
                    .rights(head.field(SessionView::rights))
                    .button("Share", &share)
                    .menu([menu_item("Rename", &share)])
                    .expand()
                    .close(&close)
                    .back("Sessions")
                    .into(),
                composer(&send)
                    .placeholder("Ask anything")
                    .to(recipients(&agents, Member::name, Member::title)
                        .tile(Member::icon, Member::engine)
                        .avatar(Member::avatar)
                        .default(to.val())
                        .state(&to)
                        .title("To"))
                    .into(),
            ])
            .visible(not(id.val().empty()).or(fresh.val().eq(true))),
        )
        .fill()
        .sidebar_range(280, 240, 400)
        .expand(&wide)
    })
}

fn atlas_screen() -> Screen {
    Screen::build(ATLAS, |s| {
        let quarter = s.param(AtlasParams::quarter);
        let window = s.param(AtlasParams::window);
        let then = s.param(AtlasParams::then);
        let area = s.param(AtlasParams::area);
        let district = s.param(AtlasParams::district);
        let upto = s.param(AtlasParams::upto);
        let picked = s.state("picked", String::new());
        let on = s.state("on", String::new());
        let periods = s.query(
            "quarters",
            Query::call(quarters).rows(QuartersResponse::quarters),
        );
        let list = s.query(
            "deals",
            Query::call(deals)
                .arg(DealsRequest::quarter, quarter.or_empty())
                .arg(DealsRequest::window, window.or_empty())
                .arg(DealsRequest::area, area.or_empty())
                .arg(DealsRequest::upto, upto.or_empty())
                .rows(DealsResponse::deals),
        );
        let stock = s.query(
            "stock",
            Query::call(deals)
                .arg(DealsRequest::quarter, &on)
                .rows(DealsResponse::deals),
        );
        let by_day = s.query(
            "days",
            Query::call(days)
                .arg(DaysRequest::quarter, quarter.or_empty())
                .arg(DaysRequest::upto, upto.or_empty())
                .rows(DaysResponse::days),
        );
        s.title("Atlas");
        board()
            // a flow over a window, compared with a year before, cut at the running day
            .half(
                viz::bar::bar()
                    .title("Top deals")
                    .rows(&list, (("name", Deal::name), ("value", Deal::price)))
                    .time(
                        Time::flow(&periods, Quarter::key, Quarter::label)
                            .at(quarter)
                            .track(Quarter::total)
                            .partial(Quarter::running)
                            .date(Quarter::ends)
                            .window(window)
                            .compare(then)
                            .compare_by(TimeCompare::Year)
                            .upto(upto)
                            .control(TimeControl::Brush)
                            .grain(TimeGrain::Quarter),
                    ),
            )
            // a level on a date, its change column against the column `key`
            .half(
                viz::table::grid()
                    .title("Stock")
                    .rows(&stock, (("name", Deal::name), ("value", Deal::price)))
                    .time(
                        Time::state(&periods, Quarter::key, Quarter::label)
                            .at(&on)
                            .date(Quarter::ends)
                            .compare(then)
                            .compare_by(TimeCompare::Previous)
                            .key(1)
                            .control(TimeControl::Stepper)
                            .grain(TimeGrain::Month),
                    ),
            )
            // the earlier period's line under the shown one
            .half(
                viz::line::line()
                    .title("Revenue")
                    .dates(&by_day, DaySales::day)
                    .values(&by_day, DaySales::total)
                    .time(
                        Time::flow(&periods, Quarter::key, Quarter::label)
                            .at(quarter)
                            .partial(Quarter::running)
                            .compare(then)
                            .compare_by(TimeCompare::Year)
                            .upto(upto)
                            .control(TimeControl::Strip)
                            .grain(TimeGrain::Quarter),
                    ),
            )
            // the chart's own axis is the clock
            .half(
                viz::bar::column()
                    .title("By day")
                    .dates(&by_day, DaySales::day)
                    .values(&by_day, DaySales::total)
                    .time(
                        Time::flow(&periods, Quarter::key, Quarter::label)
                            .at(quarter)
                            .control(TimeControl::Axis)
                            .grain(TimeGrain::Day),
                    ),
            )
            // the screen's clock
            .half(
                viz::figure::metric()
                    .title("Revenue")
                    .value("value", by_day.field(DaysResponse::total))
                    .value("caption", "this quarter")
                    .time(
                        Time::flow(&periods, Quarter::key, Quarter::label)
                            .at(quarter)
                            .control(TimeControl::Screen),
                    ),
            )
            // dates still to come, on a map of places, hexagons, districts, sites and flows
            .half(
                viz::geo::map()
                    .title("Pipeline")
                    .connection("maps")
                    .option("view", json!({ "center": [-118.28, 33.97], "zoom": 10 }))
                    .layer(
                        MapLayer::points(&list)
                            .lat(Deal::lat)
                            .lon(Deal::lon)
                            .value(Deal::price)
                            .name(Deal::name)
                            .id(Deal::id)
                            .group(Deal::group)
                            .stage(Deal::stage)
                            .flag(Deal::flag)
                            .frame(Deal::frame)
                            .title("Deals")
                            .option("size", true)
                            .option("labels", 5)
                            .option("fmt", "money")
                            .select_state(&picked),
                    )
                    .layer(
                        MapLayer::hex(&list)
                            .lat(Deal::lat)
                            .lon(Deal::lon)
                            .value(Deal::price)
                            .frame(Deal::frame)
                            .option("radius", 20)
                            .option("steps", json!([1, 3, 6, 10]))
                            .option("max", 12),
                    )
                    .layer(
                        MapLayer::regions(&list)
                            .shape(Deal::outline)
                            .value(Deal::price)
                            .name(Deal::name)
                            .id(Deal::id)
                            .group(Deal::group)
                            .frame(Deal::frame)
                            .option("mode", "diverging")
                            .option("fmt", "money")
                            .select_param(district),
                    )
                    .layer(
                        MapLayer::marks(&list)
                            .lat(Deal::lat)
                            .lon(Deal::lon)
                            .value(Deal::price)
                            .name(Deal::name)
                            .id(Deal::id)
                            .frame(Deal::frame)
                            .option("shape", "square"),
                    )
                    .layer(
                        MapLayer::flows(&list)
                            .from(Deal::lat, Deal::lon)
                            .to(Deal::to_lat, Deal::to_lon)
                            .value(Deal::price)
                            .name(Deal::name)
                            .frame(Deal::frame)
                            .option("fmt", "money"),
                    )
                    .time(
                        Time::scheduled(&periods, Quarter::key, Quarter::label)
                            .at(quarter)
                            .partial(Quarter::running)
                            .control(TimeControl::Slider)
                            .grain(TimeGrain::Week),
                    ),
            )
            // the change between two dates: rings, a drawn area, new and gone places, our share
            .half(
                viz::geo::map()
                    .title("Changes")
                    .connection("maps")
                    .option("fmt", "money")
                    .layer(
                        MapLayer::rings(&list)
                            .lat(Deal::lat)
                            .lon(Deal::lon)
                            .name(Deal::name)
                            .option("distances", json!([1, 2, 3]))
                            .option("unit", "mi"),
                    )
                    .layer(MapLayer::area().title("Drawn area").select_param(area))
                    .layer(
                        MapLayer::change(&list)
                            .lat(Deal::lat)
                            .lon(Deal::lon)
                            .state(Deal::state)
                            .value(Deal::price)
                            .name(Deal::name)
                            .id(Deal::id)
                            .frame(Deal::frame)
                            .option(
                                "labels",
                                json!({ "new": "Listed", "still": "Still listed", "gone": "Sold" }),
                            )
                            .select_state(&picked),
                    )
                    .layer(
                        MapLayer::share(&list)
                            .lat(Deal::lat)
                            .lon(Deal::lon)
                            .ours(Deal::ours)
                            .frame(Deal::frame)
                            .option("min", 3)
                            .option("steps", json!([0.25, 0.5, 0.75])),
                    )
                    .layer(
                        MapLayer::points(&list)
                            .field("lat", Deal::lat)
                            .field("lon", Deal::lon)
                            .option(
                                "labels",
                                json!({ "new": "Opened", "still": "Open", "gone": "Closed" }),
                            ),
                    )
                    .time(
                        Time::flow(&periods, Quarter::key, Quarter::label)
                            .at(quarter)
                            .compare(then)
                            .compare_by(TimeCompare::Previous)
                            .control(TimeControl::Ruler)
                            .grain(TimeGrain::Year),
                    ),
            )
            .into()
    })
}

// The dialog of a move by dialog: a note, then the move (a refusal keeps it open, Cancel puts the card back).
fn why_move() -> Overlay {
    Overlay::dialog(WHY_MOVE, |o| {
        let id = o.param(WhyMoveParams::id);
        let stage = o.param(WhyMoveParams::stage);
        o.title("Why does it move?");
        o.form(
            move_listing,
            |f| {
                f.textarea(MoveListingRequest::note, "Note");
                f.cancel("Cancel");
            },
            "Move",
            |a, _| {
                a.call_form(move_listing, |c| {
                    c.arg(MoveListingRequest::id, id.val())
                        .arg(MoveListingRequest::stage, stage.val())
                })
                .close()
            },
        )
    })
}

// Listings (catalog 5): a board whose columns and lanes come from queries (editable as the member's roles and each
// card say), a board of listed columns and fixed lanes whose move opens a dialog, the open listing's head and photos
// (editable as the record says), and covers on a table, a list and a map.
fn listings_screen() -> Screen {
    Screen::build(LISTINGS, |s| {
        let open_id = s.param(ListingsParams::listing);
        s.title("Listings");
        let rows = s.query(
            "listings",
            Query::call(listings)
                .rows(ListingsResponse::listings)
                .paged(),
        );
        let stages = s.query(
            "stages",
            Query::call(listing_stages).rows(StagesResponse::stages),
        );
        let agents = s.query(
            "agents",
            Query::call(listing_agents).rows(AgentsResponse::agents),
        );
        let totals = s.query(
            "totals",
            Query::call(listing_totals).rows(TotalsResponse::totals),
        );
        let record = s.query(
            "listing",
            Query::call(listing).arg(ListingRequest::id, open_id.or_empty()),
        );
        let shots = s.query(
            "photos",
            Query::call(photos)
                .arg(PhotosRequest::id, open_id.or_empty())
                .rows(PhotosResponse::photos),
        );
        let open = s.row_action("open_listing", &rows, |a, r| {
            a.set_param(open_id, r.get(Listing::id))
        });
        let moves = s.row_action("move_listing", &rows, |a, r| {
            a.call(move_listing, |c| {
                c.arg(MoveListingRequest::id, r.get(Listing::id))
                    .arg(MoveListingRequest::stage, moved::column(Listing::stage))
                    .arg(MoveListingRequest::agent, moved::lane(Listing::agent))
                    .arg(MoveListingRequest::before, moved::before(Listing::id))
                    .arg(MoveListingRequest::index, moved::index())
            })
            .on_error(|e| e.toast_error())
        });
        // a move by dialog: the dialog asks for a note and makes the move
        let moves_stage = s.row_action("move_stage", &rows, |a, r| {
            a.open(WHY_MOVE, |o| {
                o.arg(WhyMoveParams::id, r.get(Listing::id))
                    .arg(WhyMoveParams::stage, moved::column(Listing::stage))
            })
        });
        s.overlay(why_move());
        let add = s.action("new_listing", |a| {
            a.call(new_listing, |c| {
                c.arg(NewListingRequest::stage, moved::column(Listing::stage))
                    .arg(NewListingRequest::agent, moved::lane(Listing::agent))
            })
        });
        let archive = s.row_action("archive_listing", &rows, |a, r| {
            a.call(archive_listing, |c| {
                c.arg(ArchiveListingRequest::id, r.get(Listing::id))
            })
        });
        let upload = s.action("add_photos", |a| {
            a.call(add_photos, |c| {
                c.arg(AddPhotosRequest::listing, open_id.or_empty())
            })
        });
        let reorder = s.row_action("move_photo", &shots, |a, r| {
            a.call(move_photo, |c| {
                c.arg(MovePhotoRequest::id, r.get(Photo::id))
                    .arg(MovePhotoRequest::after, moved::after(Photo::id))
                    .arg(MovePhotoRequest::index, moved::index())
            })
        });
        let cover = s.row_action("set_cover", &shots, |a, r| {
            a.call(set_cover, |c| c.arg(SetCoverRequest::id, r.get(Photo::id)))
        });
        let delete = s.row_action("delete_photo", &shots, |a, r| {
            a.confirm(Confirm::danger("Delete this photo?"))
                .call(delete_photo, |c| {
                    c.arg(DeletePhotoRequest::id, r.get(Photo::id))
                })
        });
        stack([
            kanban(&rows, Listing::id)
                .columns_from(
                    Listing::stage,
                    columns_from(&stages, StageRow::id, StageRow::name)
                        .tone(StageRow::tone)
                        .order(StageRow::position)
                        .collapsed(StageRow::folded)
                        .limit(StageRow::wip)
                        .limit_mode(StageRow::wip_mode)
                        .add(StageRow::open),
                )
                .lanes_from(
                    Listing::agent,
                    lanes_from(&agents, AgentRow::id, AgentRow::name),
                )
                .accepts(
                    |r| {
                        not(column_field(StageRow::needs_signed).eq(lit(true)))
                            .or(r.get(Listing::signed).eq(lit(true)))
                    },
                    "Needs a signed agreement.",
                )
                .totals(&totals, StageTotal::stage, StageTotal::count)
                .totals_money_in(StageTotal::price, "USD")
                .page_by(ListingsRequest::stage, 20)
                .card(|c| {
                    c.title(Listing::title)
                        .subtitle(Listing::line)
                        .money(Listing::price, Listing::currency)
                        .badge(Listing::labels)
                        .member(Listing::owner_id)
                        .cover(Listing::cover)
                        .cover_icon("building-2")
                        .editable(Listing::can_edit)
                })
                .open(&open)
                .moves(&moves)
                .add(&add)
                .menu(|_| {
                    [menu_item("Archive listing", &archive)
                        .danger()
                        .when(caller_has_role([MANAGER]).eq(true))]
                })
                .empty("No listings here")
                .editable(caller_has_role([MANAGER, Role::WORKSPACE_ADMIN]))
                .into(),
            kanban(&rows, Listing::id)
                .columns(
                    Listing::stage,
                    [
                        column(ListingStage::Lead, "Lead").collapsed(),
                        column(ListingStage::Listed, "Listed").limit(8),
                        column(ListingStage::Offer, "Under offer")
                            .tone(Tone::Attention)
                            .limit_block(3),
                        column(ListingStage::Sold, "Sold")
                            .tone(Tone::Ok)
                            .no_add()
                            .accepts(
                                |r: Row<Listing>| r.get(Listing::stage).eq(ListingStage::Offer),
                                "Sold only from Under offer.",
                            ),
                    ],
                )
                .lanes(
                    Listing::agent,
                    [lane("ana", "Ana"), lane("bo", "Bo").collapsed()],
                )
                .fixed_lanes()
                .card(|c| {
                    c.title(Listing::title)
                        .cover(Listing::cover)
                        .cover_initials()
                })
                .moves(&moves_stage)
                .into(),
            stack([
                record_header(record.field(ListingView::title))
                    .cover(record.field(ListingView::cover))
                    .cover_icon("building-2")
                    .into(),
                gallery(&shots, Photo::id, Photo::file)
                    .caption(Photo::caption)
                    .cover(Photo::is_cover)
                    .cover_action(&cover)
                    .cover_label("Set as cover")
                    .upload(&upload, AddPhotosRequest::files)
                    .upload_label("Add photos")
                    .reorder(&reorder)
                    .actions(|_| [menu_item("Delete", &delete).icon("trash-2").danger()])
                    .empty("No photos yet")
                    .help("The cover shows on the board, in lists and on the map.")
                    .editable(record.field(ListingView::can_edit))
                    .into(),
            ])
            .visible(not(open_id.val().empty())),
            table(&rows)
                .col(Listing::title, "Listing")
                .with_cover(Listing::cover)
                .cover_initials()
                .money(Listing::price, "Price", Listing::currency)
                .open(&open)
                .compact(|r| {
                    row_view(r.get(Listing::title))
                        .cover(Listing::cover)
                        .cover_icon("building-2")
                })
                .into(),
            list(&rows, Listing::title)
                .subtitle(Listing::line)
                .cover(Listing::cover)
                .cover_icon("building-2")
                .open(&open)
                .into(),
            viz::geo::map()
                .title("Listings")
                .connection("maps")
                .layer(
                    MapLayer::points(&rows)
                        .lat(Listing::lat)
                        .lon(Listing::lon)
                        .id(Listing::id)
                        .cover(Listing::cover)
                        .popup(Listing::title)
                        .popup_subtitle(Listing::line)
                        .popup_open(&open)
                        .popup_cover_icon("building-2"),
                )
                .into(),
        ])
    })
}

// The dialog of Rename: the new name, then the call.
fn rename() -> Overlay {
    Overlay::dialog(RENAME, |o| {
        let id = o.param(RenameParams::id);
        o.title("Rename");
        o.form(
            rename_document,
            |f| {
                f.text(RenameDocumentRequest::name, "Name");
                f.cancel("Cancel");
            },
            "Rename",
            |a, _| {
                a.call_form(rename_document, |c| {
                    c.arg(RenameDocumentRequest::id, id.val())
                })
                .close()
            },
        )
    })
}

// Documents (catalog 6): a file store with every option (folders and their crumbs and counts, list and grid, columns,
// uploads and New folder into the open folder, moves by drag and Move to, rename and a bulk Move to Trash, the details'
// fields and history, search, editable as the folder info and each row say, with a notice), and a client's attachments:
// a flat, compact store.
fn documents_screen() -> Screen {
    Screen::build(DOCUMENTS, |s| {
        let client = s.param(DocumentsParams::client);
        s.title("Documents");
        let docs = s.query(
            "documents",
            Query::call(documents)
                .rows(DocumentsReply::documents)
                .paged(),
        );
        let picker = s.query("folders", Query::call(folders).rows(FoldersReply::folders));
        let history = s.query(
            "document_history",
            Query::call(document_history).rows(DocumentHistoryReply::events),
        );
        let info = s.query("folder_info", Query::call(folder_info));
        let attached = s.query(
            "attachments",
            Query::call(attachments)
                .arg(AttachmentsRequest::client, client.or_empty())
                .rows(AttachmentsReply::attachments),
        );
        let upload = s.action("add_documents", |a| {
            a.call(add_documents, |c| {
                c.arg(AddDocumentsRequest::folder, moved::folder(DocumentRow::id))
            })
        });
        let folder = s.action("new_folder", |a| {
            a.call(new_folder, |c| {
                c.arg(NewFolderRequest::parent, moved::folder(DocumentRow::id))
            })
        });
        let moves = s.row_action("move_document", &docs, |a, r| {
            a.call(move_document, |c| {
                c.arg(MoveDocumentRequest::id, r.get(DocumentRow::id))
                    .arg(MoveDocumentRequest::folder, moved::folder(DocumentRow::id))
            })
            .on_error(|e| e.toast_error())
        });
        let renames = s.row_action("rename_document", &docs, |a, r| {
            a.open(RENAME, |o| o.arg(RenameParams::id, r.get(DocumentRow::id)))
        });
        s.overlay(rename());
        let trash = s.row_action("trash_document", &docs, |a, r| {
            a.confirm(Confirm::danger("Move to Trash?"))
                .call(trash_document, |c| {
                    c.arg(TrashDocumentRequest::id, r.get(DocumentRow::id))
                })
        });
        let attach = s.action("add_attachments", |a| {
            a.call(add_documents, |c| {
                c.arg(AddDocumentsRequest::client, client.or_empty())
            })
        });
        let detach = s.row_action("remove_attachment", &attached, |a, r| {
            a.confirm(Confirm::danger("Remove this attachment?"))
                .call(trash_document, |c| {
                    c.arg(TrashDocumentRequest::id, r.get(DocumentRow::id))
                })
        });
        stack([
            files(&docs, DocumentRow::id, DocumentRow::name)
                .file(DocumentRow::file)
                .folder(
                    DocumentRow::is_folder,
                    DocumentsRequest::folder,
                    DocumentsReply::path,
                )
                .count(DocumentRow::items)
                .column_as(DocumentRow::updated_at, "Modified", Format::Date {})
                .column_as(DocumentRow::updated_by, "Modified by", Format::Member {})
                .upload(&upload, AddDocumentsRequest::files)
                .upload_label("Upload")
                .new_folder(&folder)
                .moves(&moves)
                .picker(&picker, FoldersRequest::parent, Crumb::id, Crumb::name)
                .actions(|_| {
                    [
                        file_action("Rename…", &renames)
                            .icon("pencil")
                            .shortcut("F2"),
                        file_action("Move to Trash", &trash)
                            .icon("trash-2")
                            .shortcut("Delete")
                            .danger()
                            .bulk(),
                    ]
                })
                .detail(DocumentRow::client, "Client")
                .detail(DocumentRow::tags, "Tags")
                .history(
                    &history,
                    DocumentHistoryRequest::id,
                    DocumentEvent::actor,
                    DocumentEvent::what,
                    DocumentEvent::at,
                )
                .search(DocumentsRequest::q, DocumentRow::location)
                .views([FilesView::List, FilesView::Grid])
                .notice(info.field(FolderInfo::notice))
                .editable(info.field(FolderInfo::can_edit))
                .row_editable(DocumentRow::can_edit)
                .compact()
                .empty("This folder is empty")
                .help("Drop files here to upload them to this folder")
                .into(),
            files(&attached, DocumentRow::id, DocumentRow::name)
                .file(DocumentRow::file)
                .column_as(DocumentRow::updated_at, "Added", Format::Date {})
                .upload(&attach, AddDocumentsRequest::files)
                .upload_label("Attach files")
                .actions(|_| [file_action("Remove", &detach).icon("trash-2").danger()])
                .compact()
                .empty("No attachments yet")
                .into(),
        ])
    })
}

pub fn plugin() -> Plugin {
    Plugin::new("atlas", env!("CARGO_PKG_VERSION"))
        .title("Atlas")
        .describe("The SDK conformance plugin of time travel and maps.")
        .role(MANAGER)
        .scope(PROPOSE)
        .scope(SENSITIVE)
        // the sessions screen offers every agent of the workspace the person may call
        .capability(
            Capability::AGENTS_CALL,
            "Its sessions screen offers every agent the person may call.",
        )
        .calls_agents(["*"])
        .depends_on("crm", ["UpdateLead"])
        .reads(
            "crm",
            [Read::new(
                "lead",
                &[("id", "ref:crm.lead"), ("name", "string")],
            )],
        )
        .entity::<Offer>()
        .access::<Offer>(offer_access())
        .entity::<Document>()
        .connection(
            Connection::maps("maps")
                .title("Maps")
                .describe("The basemap of the deals."),
        )
        .agent(
            Agent::new(ASSISTANT)
                .title(ASSISTANT_TITLE)
                .describe("Answers in a session with the rights of whoever wrote.")
                .icon("sparkles")
                .session()
                .callers([Role::WORKSPACE_MEMBER])
                .modes([AgentMode::Delegated])
                .scopes([Scope::READ, PROPOSE])
                .dependency_scopes("crm", ["read"])
                .call_scopes([PROPOSE]),
        )
        .endpoint(
            Endpoint::new(quarters)
                .describe("The quarters, oldest first.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(deals)
                .describe("The deals of a quarter.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(days)
                .describe("The revenue of a quarter by day.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(sessions)
                .describe("The caller's sessions, newest first.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(session)
                .describe("A session's head, members and agents.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(post)
                .describe("Posts a message to a session.")
                .ui(),
        )
        .endpoint(
            Endpoint::new(forward)
                .describe("Copies an offer to the CRM as a lead.")
                .scopes([PROPOSE]),
        )
        .endpoint(
            Endpoint::new(listings)
                .describe("The listings of a stage.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(listing_stages)
                .describe("The stages of the listings board.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(listing_agents)
                .describe("The agents of the office.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(listing_totals)
                .describe("How many listings each stage holds and their sum.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(listing)
                .describe("A listing's head.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(photos)
                .describe("A listing's photos, the cover first.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(move_listing)
                .describe("Moves a listing to a stage and an agent.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(new_listing)
                .describe("Adds a listing to a stage.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(archive_listing)
                .describe("Archives a listing.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(add_photos)
                .describe("Adds uploaded photos to a listing.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(move_photo)
                .describe("Moves a photo after another.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(set_cover)
                .describe("Makes a photo the listing's cover.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(delete_photo)
                .describe("Deletes a photo.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(documents)
                .describe("The documents of a folder, folders first, or those a search finds.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(folders)
                .describe("The folders in a folder, for Move to.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(document_history)
                .describe("A document's history, newest first.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(folder_info)
                .describe("Whether the caller may change the documents.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(attachments)
                .describe("A client's attachments.")
                .ui()
                .read_only(),
        )
        .endpoint(
            Endpoint::new(add_documents)
                .describe("Adds uploaded files to a folder or to a client.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(new_folder)
                .describe("Makes a folder in a folder.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(move_document)
                .describe("Moves a document to a folder.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(rename_document)
                .describe("Renames a document.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .endpoint(
            Endpoint::new(trash_document)
                .describe("Moves a document to the Trash.")
                .ui()
                .idempotency(Idempotency::Optional),
        )
        .ui(Ui::new()
            .screen(atlas_screen())
            .screen(sessions_screen())
            .screen(listings_screen())
            .screen(documents_screen()))
}

fn main() {
    plugin().serve()
}

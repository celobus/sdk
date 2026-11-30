//! The SDK conformance plugin `atlas`: time travel and maps (catalog revision 4) as one small plugin, the same in
//! Rust, TypeScript and C#. A board of cards over a quarters clock: every read (flow, state, scheduled), every control,
//! every grain, a window, a second pin with what Compare offers first, the cut of a running period, a state's date and
//! a grid's compared column; two maps over the plugin's `maps` connection with every layer type, their roles,
//! options and selections, one of them comparing two dates. A sessions screen with an assistant in delegated mode,
//! narrowed by its scopes (the plugin's `read` and `propose`, the dependency's `crm:read`) and taking calls only with
//! `propose`: a new session starts it for the person who writes, a message to an open one is forwarded in its
//! writer's request, and the head shows whose rights the run acts with (the speaker's). Offers whose update and win
//! need `propose` and whose commission reads only with `sensitive`, which the assistant does not hold; an endpoint
//! that writes to the dependency `crm`, which refuses the assistant's runs (`crm:write` is not among its scopes). Its
//! `--describe` must equal `../descriptor.json`, as the TypeScript and C# versions' must
//! (`scripts/sdk-conformance.sh`).

use celobus_sdk::access::{Access, Rel};
use celobus_sdk::prelude::*;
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

// An offer on a deal: its owner, its stage and the commission only managers holding `sensitive` read.
#[derive(Entity, Clone, Debug)]
pub struct Offer {
    pub id: Id<Offer>,
    pub owner_id: Id<platform::User>,
    pub name: String,
    pub stage: OfferStage,
    pub commission: Option<Decimal>,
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

async fn quarters(_: Ctx, _: QuartersRequest) -> Result<QuartersResponse> {
    Ok(QuartersResponse::default())
}

async fn deals(_: Ctx, _: DealsRequest) -> Result<DealsResponse> {
    Ok(DealsResponse::default())
}

async fn days(_: Ctx, _: DaysRequest) -> Result<DaysResponse> {
    Ok(DaysResponse::default())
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

pub fn plugin() -> Plugin {
    Plugin::new("atlas", env!("CARGO_PKG_VERSION"))
        .title("Atlas")
        .describe("The SDK conformance plugin of time travel and maps.")
        .role(MANAGER)
        .scope(PROPOSE)
        .scope(SENSITIVE)
        .depends_on("crm", ["UpdateLead"])
        .entity::<Offer>()
        .access::<Offer>(offer_access())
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
        .ui(Ui::new().screen(atlas_screen()).screen(sessions_screen()))
}

fn main() {
    plugin().serve()
}

// UI catalog 5: the board (`ui.kanban`), the gallery (`ui.gallery`) and covers on the places a record is drawn.
import assert from "node:assert/strict";
import { test } from "node:test";
import { endpoint, plugin, role, t, ui } from "../dist/index.js";

const stage = t.enum("Stage", ["lead", "won"]);
const deal = t.message("Deal", {
  id: t.text(),
  title: t.text(),
  line: t.text(),
  stage,
  owner: t.text(),
  amount: t.decimal(),
  currency: t.text(),
  closes: t.text(),
  signed: t.bool(),
  labels: t.array(t.text()),
  cover: t.file().optional(),
  lat: t.double(),
  lon: t.double(),
});
const dealsRequest = t.message("DealsRequest", { stage, pageToken: t.text(), pageSize: t.int() });
const dealsResponse = t.message("DealsResponse", { deals: t.array(deal), nextPageToken: t.text() });
const stageRow = t.message("StageRow", { id: stage, name: t.text(), tone: t.text(), position: t.int(), quote: t.bool() });
const stagesResponse = t.message("StagesResponse", { stages: t.array(stageRow) });
const ownerRow = t.message("OwnerRow", { id: t.text(), name: t.text() });
const ownersResponse = t.message("OwnersResponse", { owners: t.array(ownerRow) });
const stageSum = t.message("StageSum", { stage, count: t.bigint(), amount: t.decimal() });
const sumsResponse = t.message("SumsResponse", { sums: t.array(stageSum) });
const moveRequest = t.message("MoveRequest", { id: t.text(), stage, owner: t.text(), before: t.text(), after: t.text(), index: t.int() });
const photo = t.message("Photo", { id: t.text(), file: t.file(), caption: t.text(), isCover: t.bool() });
const photosResponse = t.message("PhotosResponse", { photos: t.array(photo) });
const addRequest = t.message("AddRequest", { files: t.array(t.file()) });
const view = t.message("View", { title: t.text(), cover: t.file().optional() });
const empty = t.message("Empty", {});
const done = t.message("Done", { ok: t.bool() });

const deals = endpoint({ input: dealsRequest, output: dealsResponse, readOnly: true, handler: async () => ({ deals: [], nextPageToken: "" }) });
const stages = endpoint({ input: empty, output: stagesResponse, readOnly: true, handler: async () => ({ stages: [] }) });
const owners = endpoint({ input: empty, output: ownersResponse, readOnly: true, handler: async () => ({ owners: [] }) });
const sums = endpoint({ input: empty, output: sumsResponse, readOnly: true, handler: async () => ({ sums: [] }) });
const photos = endpoint({ input: empty, output: photosResponse, readOnly: true, handler: async () => ({ photos: [] }) });
const record = endpoint({ input: empty, output: view, readOnly: true, handler: async () => ({ title: "" }) });
const move = endpoint({ input: moveRequest, output: done, idempotency: "optional", handler: async () => ({ ok: true }) });
const add = endpoint({ input: addRequest, output: done, idempotency: "optional", handler: async () => ({ ok: true }) });

const d = deal.f;

const pipeline = plugin({
  id: "pipeline",
  version: "1.0.0",
  endpoints: {
    deals: deals.ui(),
    stages: stages.ui(),
    owners: owners.ui(),
    sums: sums.ui(),
    photos: photos.ui(),
    record: record.ui(),
    move: move.ui(),
    add: add.ui(),
  },
  ui: ui.define({
    screens: [
      ui.screen("deals", (s) => {
        const rows = s.query("deals", ui.call(deals, {}).rows(dealsResponse.f.deals).paged());
        const columns = s.query("stages", ui.call(stages, {}).rows(stagesResponse.f.stages));
        const lanes = s.query("owners", ui.call(owners, {}).rows(ownersResponse.f.owners));
        const totals = s.query("sums", ui.call(sums, {}).rows(sumsResponse.f.sums));
        const shots = s.query("photos", ui.call(photos, {}).rows(photosResponse.f.photos));
        const head = s.query("record", ui.call(record, {}));
        const open = s.rowAction("open", rows, (a) => a.toast("Opened"));
        const moves = s.rowAction("move", rows, (a, r) =>
          a.call(move, {
            id: r.get(d.id),
            stage: ui.moved.column(d.stage),
            owner: ui.moved.lane(),
            before: ui.moved.before(d.id),
            after: ui.moved.after(),
            index: ui.moved.index(),
          }),
        );
        const plus = s.action("new", (a) => a.call(move, { stage: ui.moved.column(), owner: ui.moved.lane() }));
        const upload = s.action("upload", (a) => a.call(add, {}));
        const reorder = s.rowAction("reorder", shots, (a, r) => a.call(move, { id: r.get(photo.f.id), after: ui.moved.after(), index: ui.moved.index() }));
        return ui.stack([
          ui
            .kanban(rows, d.id)
            .columnsFrom(
              d.stage,
              ui.columnsFrom(columns, stageRow.f.id, stageRow.f.name).tone(stageRow.f.tone).order(stageRow.f.position).add(stageRow.f.quote),
            )
            .lanesFrom(d.owner, ui.lanesFrom(lanes, ownerRow.f.id, ownerRow.f.name))
            .accepts((r) => ui.columnField(stageRow.f.quote).eq(false).or(r.get(d.signed).eq(true)), ui.text("deals.quote", "Needs a signed quote."))
            .accepts(ui.moved.lane().ne(""), "Pick an owner.")
            .totals(totals, stageSum.f.stage, stageSum.f.count)
            .totalsMoney(stageSum.f.amount, stageSum.f.stage)
            .pageBy(dealsRequest.f.stage, 20)
            .card((c) =>
              c
                .title(d.title)
                .subtitle(d.line)
                .money(d.amount, d.currency)
                .moneyIn(d.amount, "USD")
                .fieldAs(d.closes, "relative", { short: true })
                .fieldAs(d.amount, "number", { decimals: 0 })
                .status(d.stage, { won: "ok" })
                .badge(d.labels)
                .member(d.owner)
                .cover(d.cover)
                .coverIcon("building-2"),
            )
            .open(open)
            .moves(moves)
            .add(plus)
            .menu((r) => [ui.menuItem("Archive", open).danger().when(r.get(d.signed).eq(false))])
            .empty("No deals here"),
          ui
            .kanban(rows, d.id)
            .lanes(d.owner, [ui.lane("ana", "Ana").tone("ok"), ui.lane("bo", "Bo").collapsed()])
            .fixedLanes()
            .columns(d.stage, [
              ui.column("lead", "Lead").collapsed().limit(5).limit(5, "warn"),
              ui
                .column("won", "Won")
                .tone("ok")
                .limit(3, "block")
                .noAdd()
                .accepts((r) => r.get(d.stage).eq("lead"), "Only from Lead."),
            ])
            // lanes declared again keep `fixed`
            .lanes(d.owner, [ui.lane("ana", "Ana")]),
          ui.kanban(rows, d.id),
          ui.recordHeader(head.field(view.f.title)).cover(head.field(view.f.cover)).coverInitials(),
          ui
            .gallery(shots, photo.f.id, photo.f.file)
            .caption(photo.f.caption)
            .cover(photo.f.isCover)
            .coverAction(open)
            .coverLabel("Make cover")
            .upload(upload, addRequest.f.files)
            .uploadLabel("Add photos")
            .reorder(reorder)
            .actions(() => [ui.menuItem("Delete", open).icon("trash-2").danger()])
            .empty("No photos yet")
            .help("Images only."),
          ui.gallery(shots, photo.f.id, photo.f.file).uploadLabel("ignored without an upload"),
          ui
            .table(rows)
            .col(d.title, "Deal")
            .withCover(d.cover)
            .coverIcon("building-2")
            .col(d.line, "Line")
            .compact((r) => r.view(r.get(d.title)).cover(d.cover).coverInitials()),
          ui.list(rows, d.title).cover(d.cover).coverIcon("image"),
          ui.viz.geo
            .map()
            .layer(
              ui.layer
                .points(rows)
                .lat(d.lat)
                .lon(d.lon)
                .cover(d.cover)
                .popup(d.title)
                .popupSubtitle(d.line)
                .popupOpen(open)
                .popupCoverInitials(),
            ),
        ]);
      }),
    ],
  }),
});

const children = () => pipeline.describe().ui.screens[0].layout.stack.children;

test("a board from queries describes as the contract writes it", () => {
  assert.deepEqual(pipeline.check(), []);
  const d = pipeline.describe();
  assert.equal(d.ui.catalog, 6);
  assert.equal(d.ui.texts.en["deals.quote"], "Needs a signed quote.");
  assert.deepEqual(children()[0], {
    kanban: {
      query: "deals",
      key: "id",
      columns: { by: "stage", from: { query: "stages", value: "id", label: "name", tone: "tone", order: "position", add: "quote" } },
      lanes: { by: "owner", from: { query: "owners", value: "id", label: "name" } },
      accepts: [
        {
          when: { or: [{ eq: [{ column: "quote" }, { lit: false }] }, { eq: [{ row: "signed" }, { lit: true }] }] },
          reason: { key: "deals.quote" },
        },
        { when: { ne: [{ move: "lane" }, { lit: "" }] }, reason: "Pick an owner." },
      ],
      totals: { query: "sums", value: "stage", count: "count", sum: "amount", format: { money: { currency: "stage" } } },
      page: { arg: "stage", size: 20 },
      card: {
        title: "title",
        subtitle: "line",
        fields: [
          { field: "amount", format: { money: { currency: "currency" } } },
          { field: "amount", format: { money: { code: "USD" } } },
          { field: "closes", format: { relative: { short: true } } },
          { field: "amount", format: { number: { decimals: 0 } } },
        ],
        badges: [{ field: "stage", tones: { won: "ok" } }, { field: "labels" }],
        member: "owner",
        cover: "cover",
        cover_fallback: { icon: "building-2" },
      },
      open: "open",
      move: "move",
      add: "new",
      menu: [{ label: "Archive", action: "open", danger: true, visible: { eq: [{ row: "signed" }, { lit: false }] } }],
      empty: "No deals here",
    },
  });
});

test("the drop values are read by the move, add and reorder actions", () => {
  const actions = Object.fromEntries(pipeline.describe().ui.screens[0].actions.map((a) => [a.name, a.steps[0].call?.args]));
  assert.deepEqual(actions.move.slice(1), [
    { field: "stage", value: { move: "column" } },
    { field: "owner", value: { move: "lane" } },
    { field: "before", value: { move: "before" } },
    { field: "after", value: { move: "after" } },
    { field: "index", value: { move: "index" } },
  ]);
  assert.deepEqual(actions.new, [
    { field: "stage", value: { move: "column" } },
    { field: "owner", value: { move: "lane" } },
  ]);
  assert.deepEqual(actions.reorder.slice(1), [
    { field: "after", value: { move: "after" } },
    { field: "index", value: { move: "index" } },
  ]);
});

test("a board of listed columns and fixed lanes leaves the defaults out", () => {
  const [, listed, bare] = children();
  assert.deepEqual(listed, {
    kanban: {
      query: "deals",
      key: "id",
      columns: {
        by: "stage",
        list: [
          { value: "lead", label: "Lead", collapsed: true, limit: { max: 5 } },
          {
            value: "won",
            label: "Won",
            tone: "ok",
            limit: { max: 3, mode: "block" },
            add: false,
            accepts: [{ when: { eq: [{ row: "stage" }, { lit: "lead" }] }, reason: "Only from Lead." }],
          },
        ],
      },
      lanes: { by: "owner", list: [{ value: "ana", label: "Ana" }], fixed: true },
      card: { title: "" },
    },
  });
  // nothing declared: the board still names its (empty) grouping and card, as the other SDKs write it
  assert.deepEqual(bare, { kanban: { query: "deals", key: "id", columns: { by: "" }, card: { title: "" } } });
});

test("a gallery describes every slot; a label without its slot is left out", () => {
  const [, , , , gallery, bare] = children();
  assert.deepEqual(gallery, {
    gallery: {
      query: "photos",
      key: "id",
      file: "file",
      caption: "caption",
      cover: { field: "is_cover", action: "open", label: "Make cover" },
      upload: { action: "upload", files: "files", label: "Add photos" },
      reorder: "reorder",
      actions: [{ label: "Delete", action: "open", icon: "trash-2", danger: true }],
      empty: "No photos yet",
      help: "Images only.",
    },
  });
  assert.deepEqual(bare, { gallery: { query: "photos", key: "id", file: "file" } });
});

test("covers on a record header, a table's first column, its compact row, a list and a map's popup", () => {
  const [, , , header, , , table, list, map] = children();
  assert.deepEqual(header.record_header, {
    title: { data: { query: "record", field: "title" } },
    cover: { data: { query: "record", field: "cover" } },
    cover_fallback: { initials: true },
  });
  assert.deepEqual(table.table.columns, [
    { field: "title", title: "Deal", cover: "cover", cover_fallback: { icon: "building-2" } },
    { field: "line", title: "Line" },
  ]);
  assert.deepEqual(table.table.compact, { title: { row: "title" }, cover: "cover", cover_fallback: { initials: true } });
  assert.deepEqual(list.list, { query: "deals", title: "title", cover: "cover", cover_fallback: { icon: "image" } });
  assert.deepEqual(map.viz.layers, [
    {
      type: "points",
      query: "deals",
      fields: { lat: "lat", lon: "lon", cover: "cover" },
      popup: { title: "title", subtitle: "line", open: "open", cover_fallback: { initials: true } },
    },
  ]);
});

test("a part that needs another first says so", () => {
  const q = { name: "deals" };
  assert.throws(() => ui.kanban(q, d.id).totalsSum(stageSum.f.amount), /declare the totals first/);
  assert.throws(() => ui.layer.points(q).popupOpen({ name: "open" }), /declare the popup first/);
  assert.throws(() => ui.gallery(q, photo.f.id, photo.f.file).coverAction({ name: "open" }), /declare the cover field first/);
  // fixed lanes need the lanes; a cover's fallback needs the cover: both are left out otherwise
  const board = ui.kanban(q, d.id).fixedLanes();
  assert.equal(board.body.lanes, undefined);
  const table = ui.table(q).col(d.title, "Deal").coverIcon("image");
  assert.equal(table.body.columns[0].cover_fallback, undefined);
});

test("editable, a caller's roles and a move by dialog describe as the contract writes it", () => {
  const manager = role({ title: "Manager" });
  const card = t.message("Card", { id: t.text(), title: t.text(), stage, canEdit: t.bool() });
  const cardsResponse = t.message("CardsResponse", { cards: t.array(card), canEdit: t.bool() });
  const moveCard = t.message("MoveCard", { id: t.text(), stage, reason: t.text() });
  const cards = endpoint({ input: empty, output: cardsResponse, readOnly: true, handler: async () => ({ cards: [], canEdit: false }) });
  const moved = endpoint({ input: moveCard, output: done, idempotency: "optional", handler: async () => ({ ok: true }) });
  const whyParams = t.message("WhyParams", { id: t.text(), stage });
  const WHY = ui.overlayKey("why", whyParams);
  const p = plugin({
    id: "leads",
    version: "1.0.0",
    roles: { manager },
    endpoints: { cards: cards.ui(), moved: moved.ui(), photos: photos.ui() },
    ui: ui.define({
      screens: [
        ui.screen("board", (s) => {
          const rows = s.query("cards", ui.call(cards, {}).rows(cardsResponse.f.cards));
          const all = s.query("all", ui.call(cards, {}));
          const shots = s.query("photos", ui.call(photos, {}).rows(photosResponse.f.photos));
          const byDialog = s.rowAction("move_why", rows, (a, r) => a.open(WHY, { id: r.get(card.f.id), stage: ui.moved.column(card.f.stage) }));
          const archive = s.rowAction("archive", rows, (a) => a.toast("Archived"));
          s.overlay(
            ui.dialog(WHY, (o) => {
              const id = o.param(whyParams.f.id);
              const st = o.param(whyParams.f.stage);
              o.title("Why does it move?");
              return o.form(
                moved,
                (f) => {
                  f.textarea(moveCard.f.reason, "Reason");
                  f.cancel("Cancel");
                },
                "Move",
                (a) => a.callForm(moved, { id, stage: st }).close(),
              );
            }),
          );
          return ui.stack([
            ui
              .kanban(rows, card.f.id)
              .columns(card.f.stage, [ui.column("lead", "Lead"), ui.column("won", "Won").accepts(() => ui.callerHasRole([manager]).eq(true), "Managers only.")])
              .card((c) => c.title(card.f.title).editable(card.f.canEdit))
              .moves(byDialog)
              .menu(() => [ui.menuItem("Archive", archive).when(ui.callerHasRole([manager, "workspace.admin"]).eq(true))])
              .editable(all.field(cardsResponse.f.canEdit)),
            ui.gallery(shots, photo.f.id, photo.f.file).editable(ui.callerHasRole([manager])),
          ]);
        }),
      ],
    }),
  });
  assert.deepEqual(p.check(), []);
  const screen = p.describe().ui.screens[0];
  const [k, g] = screen.layout.stack.children;
  assert.equal(k.kanban.card.editable, "can_edit");
  assert.deepEqual(k.kanban.editable, { data: { query: "all", field: "can_edit" } });
  assert.deepEqual(k.kanban.menu[0].visible, { eq: [{ role: ["manager", "workspace.admin"] }, { lit: true }] });
  assert.deepEqual(k.kanban.columns.list[1].accepts[0].when.eq[0], { role: ["manager"] });
  assert.deepEqual(g.gallery.editable, { role: ["manager"] });
  const mv = screen.actions.find((a) => a.name === "move_why");
  assert.deepEqual(mv.steps, [{ open: { overlay: "why", args: [{ field: "id", value: { row: "id" } }, { field: "stage", value: { move: "column" } }] } }]);
});

test("a role a plugin does not declare is refused", () => {
  const stray = role({});
  const p = plugin({
    id: "leads",
    version: "1.0.0",
    endpoints: { photos: photos.ui() },
    ui: ui.define({
      screens: [
        ui.screen("board", (s) => {
          const shots = s.query("photos", ui.call(photos, {}).rows(photosResponse.f.photos));
          return ui.gallery(shots, photo.f.id, photo.f.file).editable(ui.callerHasRole([stray]));
        }),
      ],
    }),
  });
  assert.ok(p.check().some((e) => e.code === "E_UI_ROLE"), JSON.stringify(p.check()));
});

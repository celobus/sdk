// The SDK conformance plugin `atlas`, TypeScript: time travel and maps (catalog revision 4) as one small plugin, the
// same as the Rust and C# versions. A board of cards over a quarters clock: every read (flow, state, scheduled), every
// control, every grain, a window, a second pin with what Compare offers first, the cut of a running period, a state's
// date and a grid's compared column; two maps over the plugin's `maps` connection with every layer type, their roles,
// options and selections, one of them comparing two dates. A sessions screen with an assistant in delegated mode,
// narrowed by its scopes (the plugin's `read` and `propose`, the dependency's `crm:read`) and taking calls only with
// `propose`: a new session starts it for the person who writes, a message to an open one is forwarded in its writer's
// request, and the head shows whose rights the run acts with (the speaker's). Offers whose update and win need
// `propose` and whose commission reads only with `sensitive`, which the assistant does not hold; an endpoint that
// writes to the dependency `crm`, which refuses the assistant's runs (`crm:write` is not among its scopes). A listings
// screen of catalog revision 5: a board with columns and lanes from queries (every column part, a rule reading the
// target column, totals, per-column pages, a card with a cover, open, move, add and a menu; editable for the members
// holding `manager` or `workspace.admin`, each card as its row says, its menu item for managers), a board with listed
// columns and fixed lanes (a tone, a collapsed column, a warning and a blocking limit, a column without add and with
// its own rule) whose move opens a dialog, a record header with a cover, a gallery with every slot, editable as the
// record says, and covers on a table, its compact row, a list and a map's popup. A documents screen of catalog
// revision 6: a file store with every option (folders, crumbs and counts, list and grid, columns, upload and New
// folder into the open folder, moves by drag and Move to, rename by dialog and a bulk Move to Trash, details and
// history, search, a notice, editable as a query and each row say) over an entity of documents, and a client's
// attachments as a flat, compact store. `--describe` must print sdk/conformance/atlas/descriptor.json.
import { Decimal, endpoint, entity, plugin, role, t, ui, workspace } from '@celobus/sdk';
import * as platform from '@celobus/sdk/platform';

// --- offers ---------------------------------------------------------------------------------------

export const manager = role({ title: 'Deal manager' });
const PROPOSE = 'propose';
const SENSITIVE = 'sensitive';

// Where an offer is.
export const offerStage = t.enum('OfferStage', ['open', 'won', 'lost']);

// A lead of the dependency `crm`, which the plugin reads (as `celobus plugin add crm --reads lead` generates it).
export const crmLead = entity({ plugin: 'crm', name: 'lead', key: 'uuid', columns: { name: t.text() } });

// An offer on a deal: its owner, its stage and the commission only managers holding `sensitive` read; the CRM's lead
// it is made to, which takes its offers when it is deleted for good, and the lead that referred it, cleared then. The
// owner and managers read and create offers; changing one, and marking it won (managers only), also needs `propose`.
export const offer = entity({
  key: 'uuid',
  label: 'name',
  columns: {
    ownerId: t.ref(platform.user),
    name: t.text(),
    stage: offerStage,
    commission: t.decimal().optional(),
    leadId: t.ref(crmLead, { onDelete: 'cascade' }),
    referrerId: t.ref(crmLead, { onDelete: 'setNull' }).optional(),
  },
  access: (a) => {
    const owner = a.relation('owner', a.column('ownerId'));
    a.read(owner, manager);
    a.create(owner, manager);
    a.update(owner, manager).scope(PROPOSE);
    a.guard('stage').to('won', manager).scope(PROPOSE);
    a.mask('commission', [manager]).scope(SENSITIVE);
  },
});

export const forwardRequest = t.message('ForwardRequest', { id: t.text() });
export const forwarded = t.message('Forwarded', { ok: t.bool() });

// --- messages -------------------------------------------------------------------------------------

// A period of the clock: a quarter, its total, whether it still runs.
export const quarter = t.message('Quarter', {
  key: t.text(),
  label: t.text(),
  ends: t.text(),
  total: t.decimal(),
  running: t.bool(),
});
export const quartersRequest = t.message('QuartersRequest', {});
export const quartersResponse = t.message('QuartersResponse', { quarters: t.array(quarter) });

// A deal at a place: where it is and where it goes, its price, its district's outline (GeoJSON text) and how the map
// colours it.
export const deal = t.message('Deal', {
  id: t.text(),
  name: t.text(),
  lat: t.double(),
  lon: t.double(),
  toLat: t.double(),
  toLon: t.double(),
  price: t.decimal(),
  outline: t.text(),
  ours: t.bool(),
  group: t.text(),
  stage: t.text(),
  flag: t.bool(),
  frame: t.text(),
  state: t.text(), // new, still or gone
});
export const dealsRequest = t.message('DealsRequest', { quarter: t.text(), window: t.int(), area: t.text(), upto: t.int() });
export const dealsResponse = t.message('DealsResponse', { deals: t.array(deal) });

export const daySales = t.message('DaySales', { day: t.date(), total: t.decimal() });
export const daysRequest = t.message('DaysRequest', { quarter: t.text(), upto: t.int() });
export const daysResponse = t.message('DaysResponse', { days: t.array(daySales), total: t.decimal() });

export const atlasParams = t.message('AtlasParams', {
  quarter: t.text().optional(),
  window: t.int().optional(),
  then: t.text().optional(),
  area: t.text().optional(),
  district: t.text().optional(),
  upto: t.int().optional(),
});

export const ATLAS = ui.screenKey('atlas', atlasParams);

// A session with an agent in a sidebar (catalog 4): its title, line, time, agent tile and section.
export const session = t.message('Session', {
  id: t.text(),
  title: t.text(),
  line: t.text(),
  when: t.text(),
  icon: t.text(),
  engine: t.text(),
  section: t.text(),
});
export const sessionsRequest = t.message('SessionsRequest', { q: t.text(), pageToken: t.text(), pageSize: t.int() });
export const sessionsResponse = t.message('SessionsResponse', { sessions: t.array(session), nextPageToken: t.text() });

// Someone in a session: a person (avatar) or an agent (icon, engine).
export const member = t.message('Member', {
  name: t.text(),
  title: t.text(),
  avatar: t.text(),
  icon: t.text(),
  engine: t.text(),
});
export const sessionRequest = t.message('SessionRequest', { id: t.text() });
export const sessionView = t.message('SessionView', {
  title: t.text(),
  icon: t.text(),
  engine: t.text(),
  members: t.array(member),
  agents: t.array(member),
  rights: t.array(t.text()),
});
export const postRequest = t.message('PostRequest', { id: t.text(), to: t.text(), text: t.text() });
export const posted = t.message('Posted', { ok: t.bool() });
export const sessionsParams = t.message('SessionsParams', { id: t.text().optional() });

export const SESSIONS = ui.screenKey('sessions', sessionsParams);

// Where a listing is (catalog 5): the columns of the listings board.
export const listingStage = t.enum('ListingStage', ['lead', 'listed', 'offer', 'sold']);

// A listing on the board: its stage and agent (the board's columns and lanes), a price, labels, a cover.
export const listing = t.message('Listing', {
  id: t.text(),
  title: t.text(),
  line: t.text(),
  stage: listingStage,
  agent: t.text(),
  ownerId: t.text(),
  price: t.decimal(),
  currency: t.text(),
  labels: t.array(t.text()),
  signed: t.bool(),
  cover: t.file().optional(),
  lat: t.double(),
  lon: t.double(),
  canEdit: t.bool(),
});
export const listingsRequest = t.message('ListingsRequest', { stage: listingStage, pageToken: t.text(), pageSize: t.int() });
export const listingsResponse = t.message('ListingsResponse', { listings: t.array(listing), nextPageToken: t.text() });

// A stage as the plugin's members define it: the board's columns from a query.
export const stageRow = t.message('StageRow', {
  id: listingStage,
  name: t.text(),
  tone: t.text(),
  position: t.int(),
  folded: t.bool(),
  wip: t.int(),
  wipMode: t.text(),
  open: t.bool(),
  needsSigned: t.bool(),
});
export const stagesResponse = t.message('StagesResponse', { stages: t.array(stageRow) });

// An agent of the office: the board's lanes from a query.
export const agentRow = t.message('AgentRow', { id: t.text(), name: t.text() });
export const agentsResponse = t.message('AgentsResponse', { agents: t.array(agentRow) });

// A column's numbers: how many listings and their sum.
export const stageTotal = t.message('StageTotal', { stage: listingStage, count: t.bigint(), price: t.decimal() });
export const totalsResponse = t.message('TotalsResponse', { totals: t.array(stageTotal) });

export const moveListingRequest = t.message('MoveListingRequest', {
  id: t.text(),
  stage: listingStage,
  agent: t.text(),
  before: t.text(),
  index: t.int(),
  note: t.text(),
});
export const newListingRequest = t.message('NewListingRequest', { stage: listingStage, agent: t.text() });
export const listingStagesRequest = t.message('ListingStagesRequest', {});
export const listingAgentsRequest = t.message('ListingAgentsRequest', {});
export const listingTotalsRequest = t.message('ListingTotalsRequest', {});
export const listingRequest = t.message('ListingRequest', { id: t.text() });
export const photosRequest = t.message('PhotosRequest', { id: t.text() });
export const archiveListingRequest = t.message('ArchiveListingRequest', { id: t.text() });
export const setCoverRequest = t.message('SetCoverRequest', { id: t.text() });
export const deletePhotoRequest = t.message('DeletePhotoRequest', { id: t.text() });
export const listingView = t.message('ListingView', { title: t.text(), cover: t.file().optional(), canEdit: t.bool() });

// A listing's photo: its file, caption and whether it is the cover.
export const photo = t.message('Photo', { id: t.text(), file: t.file(), caption: t.text(), isCover: t.bool() });
export const photosResponse = t.message('PhotosResponse', { photos: t.array(photo) });
export const addPhotosRequest = t.message('AddPhotosRequest', { listing: t.text(), files: t.array(t.file()) });
export const movePhotoRequest = t.message('MovePhotoRequest', { id: t.text(), after: t.text(), index: t.int() });
export const done = t.message('Done', { ok: t.bool() });
export const listingsParams = t.message('ListingsParams', { listing: t.text().optional() });

export const LISTINGS = ui.screenKey('listings', listingsParams);

// What a move by dialog passes to its dialog: the card and the column it was dropped in.
export const whyMoveParams = t.message('WhyMoveParams', { id: t.text(), stage: listingStage });
export const WHY_MOVE = ui.overlayKey('why_move', whyMoveParams);

// A document of the firm (catalog 6): folders and files in one entity, a folder a row with `isFolder` set, each in
// its parent folder (none: the root).
export const document = entity({
  key: 'uuid',
  label: 'name',
  columns: {
    name: t.text(),
    isFolder: t.bool(),
    parent: t.ref(() => document).optional(),
    file: t.file().optional(),
    updatedBy: t.ref(platform.user),
    client: t.text(),
    tags: t.array(t.text()),
  },
});

// An item of the file store as the documents query answers it: the stored document with what the store also shows
// (a folder's count, when and by whom it changed, where a search found it, whether the caller may change it).
export const documentRow = t.message('DocumentRow', {
  id: t.ref(document),
  name: t.text(),
  isFolder: t.bool(),
  file: t.file().optional(),
  items: t.int(),
  updatedAt: t.timestamp(),
  updatedBy: t.ref(platform.user),
  client: t.text(),
  tags: t.array(t.text()),
  location: t.text(),
  canEdit: t.bool(),
});
// A folder by its key and name: a crumb of the path and a folder of Move to.
export const crumb = t.message('Crumb', { id: t.ref(document), name: t.text() });
export const documentsRequest = t.message('DocumentsRequest', {
  folder: t.ref(document).optional(),
  q: t.text(),
  pageToken: t.text(),
  pageSize: t.int(),
});
export const documentsReply = t.message('DocumentsReply', {
  documents: t.array(documentRow),
  path: t.array(crumb),
  nextPageToken: t.text(),
});
export const foldersRequest = t.message('FoldersRequest', { parent: t.ref(document).optional() });
export const foldersReply = t.message('FoldersReply', { folders: t.array(crumb) });
// What happened to a document: who, what and when.
export const documentEvent = t.message('DocumentEvent', { actor: t.ref(platform.user), what: t.text(), at: t.timestamp() });
export const documentHistoryRequest = t.message('DocumentHistoryRequest', { id: t.ref(document) });
export const documentHistoryReply = t.message('DocumentHistoryReply', { events: t.array(documentEvent) });
export const folderInfoRequest = t.message('FolderInfoRequest', {});
// Whether the caller may change the documents, and the line saying why not.
export const folderInfo = t.message('FolderInfo', { notice: t.text(), canEdit: t.bool() });
export const attachmentsRequest = t.message('AttachmentsRequest', { client: t.text() });
export const attachmentsReply = t.message('AttachmentsReply', { attachments: t.array(documentRow) });
export const addDocumentsRequest = t.message('AddDocumentsRequest', {
  folder: t.ref(document).optional(),
  client: t.text(),
  files: t.array(t.file()),
});
export const newFolderRequest = t.message('NewFolderRequest', { parent: t.ref(document).optional() });
export const moveDocumentRequest = t.message('MoveDocumentRequest', { id: t.ref(document), folder: t.ref(document).optional() });
export const renameDocumentRequest = t.message('RenameDocumentRequest', { id: t.ref(document), name: t.text() });
export const trashDocumentRequest = t.message('TrashDocumentRequest', { id: t.ref(document) });
export const documentsParams = t.message('DocumentsParams', { client: t.text().optional() });

export const DOCUMENTS = ui.screenKey('documents', documentsParams);

// What the rename dialog gets: the item.
export const renameParams = t.message('RenameParams', { id: t.ref(document) });
export const RENAME = ui.overlayKey('rename', renameParams);


// --- endpoints ------------------------------------------------------------------------------------

export const quarters = endpoint({
  description: 'The quarters, oldest first.',
  input: quartersRequest,
  output: quartersResponse,
  readOnly: true,
  handler: async () => ({ quarters: [] }),
});

export const deals = endpoint({
  description: 'The deals of a quarter.',
  input: dealsRequest,
  output: dealsResponse,
  readOnly: true,
  handler: async () => ({ deals: [] }),
});

export const days = endpoint({
  description: 'The revenue of a quarter by day.',
  input: daysRequest,
  output: daysResponse,
  readOnly: true,
  handler: async () => ({ days: [], total: Decimal.from('0') }),
});

export const sessions = endpoint({
  description: "The caller's sessions, newest first.",
  input: sessionsRequest,
  output: sessionsResponse,
  readOnly: true,
  handler: async () => ({ sessions: [], nextPageToken: '' }),
});

// The assistant of the sessions: it acts in delegated mode, for the person who wrote the turn it answers.
const ASSISTANT = 'assistant';
const ASSISTANT_TITLE = 'Assistant';

/** A session (its id is its run's) and whom a message goes to; whose rights its run acts with: the speaker of the
 * turn ("Laura"), none while no one has written. */
export const sessionHead = endpoint({
  description: "A session's head, members and agents.",
  input: sessionRequest,
  output: sessionView,
  readOnly: true,
  handler: async (ctx, req) => {
    const assistant = { name: ASSISTANT, title: ASSISTANT_TITLE, avatar: '', icon: 'sparkles', engine: '' };
    const view = { title: '', icon: '', engine: '', members: [], agents: [assistant], rights: [] as string[] };
    if (req.id === '') return view;
    const run = await ctx.agents.get(req.id);
    if (run.speaker) view.rights = [run.speaker.displayName];
    return view;
  },
});

/** Posts the caller's message. A new session starts the assistant in delegated mode with the caller its first speaker;
 * in an open one the message is forwarded in the caller's own request, so the turn that answers it acts for them. */
export const post = endpoint({
  description: 'Posts a message to a session.',
  input: postRequest,
  output: posted,
  handler: async (ctx, req) => {
    if (req.id === '') await ctx.agents.run(ASSISTANT, req.text, { mode: 'delegated', session: true });
    else await ctx.agents.send(req.id, req.text);
    return { ok: true };
  },
});

/** Copies an offer to the CRM as a lead. The call carries the caller's scopes: the assistant's runs reach this
 * endpoint (it needs `propose`), but hold only `crm:read` of the CRM, so its `UpdateLead` (a write) refuses them with
 * 403 `missing_scope`. */
export const forward = endpoint({
  description: 'Copies an offer to the CRM as a lead.',
  input: forwardRequest,
  output: forwarded,
  scopes: [PROPOSE],
  handler: async (ctx, req) => {
    await ctx.call('crm', 'UpdateLead', { id: req.id });
    return { ok: true };
  },
});

export const listings = endpoint({
  description: 'The listings of a stage.',
  input: listingsRequest,
  output: listingsResponse,
  readOnly: true,
  handler: async () => ({ listings: [], nextPageToken: '' }),
});

export const listingStages = endpoint({
  description: 'The stages of the listings board.',
  input: listingStagesRequest,
  output: stagesResponse,
  readOnly: true,
  handler: async () => ({ stages: [] }),
});

export const listingAgents = endpoint({
  description: 'The agents of the office.',
  input: listingAgentsRequest,
  output: agentsResponse,
  readOnly: true,
  handler: async () => ({ agents: [] }),
});

export const listingTotals = endpoint({
  description: 'How many listings each stage holds and their sum.',
  input: listingTotalsRequest,
  output: totalsResponse,
  readOnly: true,
  handler: async () => ({ totals: [] }),
});

export const listingHead = endpoint({
  description: "A listing's head.",
  input: listingRequest,
  output: listingView,
  readOnly: true,
  handler: async () => ({ title: '', canEdit: false }),
});

export const photos = endpoint({
  description: "A listing's photos, the cover first.",
  input: photosRequest,
  output: photosResponse,
  readOnly: true,
  handler: async () => ({ photos: [] }),
});

export const moveListing = endpoint({
  description: 'Moves a listing to a stage and an agent.',
  input: moveListingRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const newListing = endpoint({
  description: 'Adds a listing to a stage.',
  input: newListingRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const archiveListing = endpoint({
  description: 'Archives a listing.',
  input: archiveListingRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const addPhotos = endpoint({
  description: 'Adds uploaded photos to a listing.',
  input: addPhotosRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const movePhoto = endpoint({
  description: 'Moves a photo after another.',
  input: movePhotoRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const setCover = endpoint({
  description: "Makes a photo the listing's cover.",
  input: setCoverRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const deletePhoto = endpoint({
  description: 'Deletes a photo.',
  input: deletePhotoRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const documents = endpoint({
  description: 'The documents of a folder, folders first, or those a search finds.',
  input: documentsRequest,
  output: documentsReply,
  readOnly: true,
  handler: async () => ({ documents: [], path: [], nextPageToken: '' }),
});

export const folders = endpoint({
  description: 'The folders in a folder, for Move to.',
  input: foldersRequest,
  output: foldersReply,
  readOnly: true,
  handler: async () => ({ folders: [] }),
});

export const documentHistory = endpoint({
  description: "A document's history, newest first.",
  input: documentHistoryRequest,
  output: documentHistoryReply,
  readOnly: true,
  handler: async () => ({ events: [] }),
});

export const folderInfoHead = endpoint({
  description: 'Whether the caller may change the documents.',
  input: folderInfoRequest,
  output: folderInfo,
  readOnly: true,
  handler: async () => ({ notice: '', canEdit: false }),
});

export const attachments = endpoint({
  description: "A client's attachments.",
  input: attachmentsRequest,
  output: attachmentsReply,
  readOnly: true,
  handler: async () => ({ attachments: [] }),
});

export const addDocuments = endpoint({
  description: 'Adds uploaded files to a folder or to a client.',
  input: addDocumentsRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const newFolder = endpoint({
  description: 'Makes a folder in a folder.',
  input: newFolderRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const moveDocument = endpoint({
  description: 'Moves a document to a folder.',
  input: moveDocumentRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const renameDocument = endpoint({
  description: 'Renames a document.',
  input: renameDocumentRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

export const trashDocument = endpoint({
  description: 'Moves a document to the Trash.',
  input: trashDocumentRequest,
  output: done,
  idempotency: 'optional',
  handler: async () => ({ ok: true }),
});

// --- the screen -----------------------------------------------------------------------------------

const d = deal.f;
const p = quarter.f;

export const atlasScreen = ui.screen(ATLAS, (s) => {
  const q = s.param(atlasParams.f.quarter);
  const window = s.param(atlasParams.f.window);
  const then = s.param(atlasParams.f.then);
  const area = s.param(atlasParams.f.area);
  const district = s.param(atlasParams.f.district);
  const upto = s.param(atlasParams.f.upto);
  const picked = s.state('picked', t.text(), '');
  const on = s.state('on', t.text(), '');
  const periods = s.query('quarters', ui.call(quarters, {}).rows(quartersResponse.f.quarters));
  const list = s.query('deals', ui.call(deals, { quarter: q, window, area, upto }).rows(dealsResponse.f.deals));
  const stock = s.query('stock', ui.call(deals, { quarter: on }).rows(dealsResponse.f.deals));
  const byDay = s.query('days', ui.call(days, { quarter: q, upto }).rows(daysResponse.f.days));
  s.title('Atlas');
  return (
    ui
      .board()
      // a flow over a window, compared with a year before, cut at the running day
      .half(
        ui.viz.bar
          .bar()
          .title('Top deals')
          .rows(list, { name: d.name, value: d.price })
          .time(
            ui.time
              .flow(periods, p.key, p.label)
              .at(q)
              .track(p.total)
              .partial(p.running)
              .date(p.ends)
              .window(window)
              .compare(then)
              .compareBy('year')
              .upto(upto)
              .control('brush')
              .grain('quarter'),
          ),
      )
      // a level on a date, its change column against the column `key`
      .half(
        ui.viz.table
          .grid()
          .title('Stock')
          .rows(stock, { name: d.name, value: d.price })
          .time(
            ui.time
              .state(periods, p.key, p.label)
              .at(on)
              .date(p.ends)
              .compare(then)
              .compareBy('previous')
              .key(1)
              .control('stepper')
              .grain('month'),
          ),
      )
      // the earlier period's line under the shown one
      .half(
        ui.viz.line
          .line()
          .title('Revenue')
          .dates(byDay, daySales.f.day)
          .values(byDay, daySales.f.total)
          .time(
            ui.time
              .flow(periods, p.key, p.label)
              .at(q)
              .partial(p.running)
              .compare(then)
              .compareBy('year')
              .upto(upto)
              .control('strip')
              .grain('quarter'),
          ),
      )
      // the chart's own axis is the clock
      .half(
        ui.viz.bar
          .column()
          .title('By day')
          .dates(byDay, daySales.f.day)
          .values(byDay, daySales.f.total)
          .time(ui.time.flow(periods, p.key, p.label).at(q).control('axis').grain('day')),
      )
      // the screen's clock
      .half(
        ui.viz.figure
          .metric()
          .title('Revenue')
          .value('value', byDay.field(daysResponse.f.total))
          .value('caption', 'this quarter')
          .time(ui.time.flow(periods, p.key, p.label).at(q).control('screen')),
      )
      // dates still to come, on a map of places, hexagons, districts, sites and flows
      .half(
        ui.viz.geo
          .map()
          .title('Pipeline')
          .connection('maps')
          .option('view', { center: [-118.28, 33.97], zoom: 10 })
          .layer(
            ui.layer
              .points(list)
              .lat(d.lat)
              .lon(d.lon)
              .value(d.price)
              .name(d.name)
              .id(d.id)
              .group(d.group)
              .stage(d.stage)
              .flag(d.flag)
              .frame(d.frame)
              .title('Deals')
              .option('size', true)
              .option('labels', 5)
              .option('fmt', 'money')
              .selectState(picked),
          )
          .layer(
            ui.layer
              .hex(list)
              .lat(d.lat)
              .lon(d.lon)
              .value(d.price)
              .frame(d.frame)
              .option('radius', 20)
              .option('steps', [1, 3, 6, 10])
              .option('max', 12),
          )
          .layer(
            ui.layer
              .regions(list)
              .shape(d.outline)
              .value(d.price)
              .name(d.name)
              .id(d.id)
              .group(d.group)
              .frame(d.frame)
              .option('mode', 'diverging')
              .option('fmt', 'money')
              .selectParam(district),
          )
          .layer(
            ui.layer
              .marks(list)
              .lat(d.lat)
              .lon(d.lon)
              .value(d.price)
              .name(d.name)
              .id(d.id)
              .frame(d.frame)
              .option('shape', 'square'),
          )
          .layer(
            ui.layer
              .flows(list)
              .from(d.lat, d.lon)
              .to(d.toLat, d.toLon)
              .value(d.price)
              .name(d.name)
              .frame(d.frame)
              .option('fmt', 'money'),
          )
          .time(ui.time.scheduled(periods, p.key, p.label).at(q).partial(p.running).control('slider').grain('week')),
      )
      // the change between two dates: rings, a drawn area, new and gone places, our share
      .half(
        ui.viz.geo
          .map()
          .title('Changes')
          .connection('maps')
          .option('fmt', 'money')
          .layer(ui.layer.rings(list).lat(d.lat).lon(d.lon).name(d.name).option('distances', [1, 2, 3]).option('unit', 'mi'))
          .layer(ui.layer.area().title('Drawn area').selectParam(area))
          .layer(
            ui.layer
              .change(list)
              .lat(d.lat)
              .lon(d.lon)
              .state(d.state)
              .value(d.price)
              .name(d.name)
              .id(d.id)
              .frame(d.frame)
              .option('labels', { new: 'Listed', still: 'Still listed', gone: 'Sold' })
              .selectState(picked),
          )
          .layer(
            ui.layer
              .share(list)
              .lat(d.lat)
              .lon(d.lon)
              .ours(d.ours)
              .frame(d.frame)
              .option('min', 3)
              .option('steps', [0.25, 0.5, 0.75]),
          )
          .layer(
            ui.layer
              .points(list)
              .field('lat', d.lat)
              .field('lon', d.lon)
              .option('labels', { new: 'Opened', still: 'Open', gone: 'Closed' }),
          )
          .time(
            ui.time.flow(periods, p.key, p.label).at(q).compare(then).compareBy('previous').control('ruler').grain('year'),
          ),
      )
  );
});

// Sessions with agents as a chat with an assistant: a sidebar of sessions (an agent tile, the time, sections, the
// open one, a row menu, a search the endpoint answers, pages), the open session on the right (a head with a tile,
// faces, whose rights its run acts with, a text button and a menu; a composer with whom it goes to); a phone opens on
// the list.
export const sessionsScreen = ui.screen(SESSIONS, (s) => {
  const id = s.param(sessionsParams.f.id);
  const fresh = s.state('fresh', t.bool(), true, { phone: false });
  const wide = s.state('wide', t.bool(), false);
  const q = s.state('q', t.text(), '');
  const to = s.state('to', t.text(), '');
  const rows = s.query('sessions', ui.call(sessions, { q }).rows(sessionsResponse.f.sessions).paged().debounceMs(300));
  const head = s.query('session', ui.call(sessionHead, { id }).when(ui.not(id.val().empty())));
  const agents = s.query('agents', ui.call(sessionHead, { id }).rows(sessionView.f.agents));
  const open = s.rowAction('open', rows, (a, r) => a.setParam(id, r.get(session.f.id)));
  const rename = s.rowAction('rename', rows, (a) => a.toast('Renamed'));
  const archive = s.rowAction('archive', rows, (a) => a.toast('Archived'));
  const start = s.action('start', (a) => a.setParam(id, ui.none()).set(fresh, true));
  const close = s.action('close', (a) => a.setParam(id, ui.none()).set(fresh, false));
  const share = s.action('share', (a) => a.toast('Shared'));
  const send = s.action('send', (a) => a.call(post, { id, to: ui.form.to(), text: ui.form.text() }));
  s.title('Sessions');
  return ui
    .split(
      ui.stack([
        ui.header('Sessions').icons([ui.iconButton('plus', 'New session', start)]),
        ui
          .list(rows, session.f.title)
          .subtitle(session.f.line)
          .meta(session.f.when)
          .tile(session.f.icon, session.f.engine)
          .selected(id, session.f.id)
          .section(session.f.section)
          .search('Find a session')
          .searchState(q)
          .rowButton(ui.menu([ui.menuItem('Rename', rename), ui.menuItem('Archive', archive)]))
          .open(open)
          .empty('No sessions yet'),
      ]),
      ui
        .stack([
          ui
            .header(head.field(sessionView.f.title))
            .leadingTile(head.field(sessionView.f.icon), head.field(sessionView.f.engine))
            .faces(head.field(sessionView.f.members), 'Members', share)
            .rights(head.field(sessionView.f.rights))
            .button('Share', share)
            .menu([ui.menuItem('Rename', share)])
            .expand()
            .close(close)
            .back('Sessions'),
          ui
            .composer(send)
            .placeholder('Ask anything')
            .to(
              ui
                .recipients(agents, member.f.name, member.f.title)
                .tile(member.f.icon, member.f.engine)
                .avatar(member.f.avatar)
                .default(to)
                .state(to)
                .title('To'),
            ),
        ])
        .visible(ui.not(id.val().empty()).or(fresh.val().eq(true))),
    )
    .fill()
    .sidebar(280, { min: 240, max: 400 })
    .expand(wide);
});

// The dialog of a move by dialog: a note, then the move (a refusal keeps it open, Cancel puts the card back).
const whyMove = ui.dialog(WHY_MOVE, (o) => {
  const id = o.param(whyMoveParams.f.id);
  const stage = o.param(whyMoveParams.f.stage);
  o.title('Why does it move?');
  return o.form(
    moveListing,
    (f) => {
      f.textarea(moveListingRequest.f.note, 'Note');
      f.cancel('Cancel');
    },
    'Move',
    (a) => a.callForm(moveListing, { id, stage }).close(),
  );
});

// Listings (catalog 5): a board whose columns and lanes come from queries (editable as the member's roles and each
// card say), a board of listed columns and fixed lanes whose move opens a dialog, the open listing's head and photos
// (editable as the record says), and covers on a table, a list and a map.
const l = listing.f;

export const listingsScreen = ui.screen(LISTINGS, (s) => {
  const openId = s.param(listingsParams.f.listing);
  s.title('Listings');
  const rows = s.query('listings', ui.call(listings, {}).rows(listingsResponse.f.listings).paged());
  const stages = s.query('stages', ui.call(listingStages, {}).rows(stagesResponse.f.stages));
  const agents = s.query('agents', ui.call(listingAgents, {}).rows(agentsResponse.f.agents));
  const totals = s.query('totals', ui.call(listingTotals, {}).rows(totalsResponse.f.totals));
  const record = s.query('listing', ui.call(listingHead, { id: openId }));
  const shots = s.query('photos', ui.call(photos, { id: openId }).rows(photosResponse.f.photos));
  const open = s.rowAction('open_listing', rows, (a, r) => a.setParam(openId, r.get(l.id)));
  const moves = s.rowAction('move_listing', rows, (a, r) =>
    a
      .call(moveListing, {
        id: r.get(l.id),
        stage: ui.moved.column(l.stage),
        agent: ui.moved.lane(l.agent),
        before: ui.moved.before(l.id),
        index: ui.moved.index(),
      })
      .onError((e) => e.toastError()),
  );
  // a move by dialog: the dialog asks for a note and makes the move
  const movesStage = s.rowAction('move_stage', rows, (a, r) =>
    a.open(WHY_MOVE, { id: r.get(l.id), stage: ui.moved.column(l.stage) }),
  );
  s.overlay(whyMove);
  const add = s.action('new_listing', (a) => a.call(newListing, { stage: ui.moved.column(), agent: ui.moved.lane() }));
  const archive = s.rowAction('archive_listing', rows, (a, r) => a.call(archiveListing, { id: r.get(l.id) }));
  const upload = s.action('add_photos', (a) => a.call(addPhotos, { listing: openId }));
  const reorder = s.rowAction('move_photo', shots, (a, r) =>
    a.call(movePhoto, { id: r.get(photo.f.id), after: ui.moved.after(), index: ui.moved.index() }),
  );
  const cover = s.rowAction('set_cover', shots, (a, r) => a.call(setCover, { id: r.get(photo.f.id) }));
  const remove = s.rowAction('delete_photo', shots, (a, r) =>
    a.confirm(ui.confirm.danger('Delete this photo?')).call(deletePhoto, { id: r.get(photo.f.id) }),
  );
  return ui.stack([
    ui
      .kanban(rows, l.id)
      .columnsFrom(
        l.stage,
        ui
          .columnsFrom(stages, stageRow.f.id, stageRow.f.name)
          .tone(stageRow.f.tone)
          .order(stageRow.f.position)
          .collapsed(stageRow.f.folded)
          .limit(stageRow.f.wip)
          .limitMode(stageRow.f.wipMode)
          .add(stageRow.f.open),
      )
      .lanesFrom(l.agent, ui.lanesFrom(agents, agentRow.f.id, agentRow.f.name))
      .accepts(
        (r) => ui.not(ui.columnField(stageRow.f.needsSigned).eq(ui.lit(true))).or(r.get(l.signed).eq(ui.lit(true))),
        'Needs a signed agreement.',
      )
      .totals(totals, stageTotal.f.stage, stageTotal.f.count)
      .totalsMoneyIn(stageTotal.f.price, 'USD')
      .pageBy(listingsRequest.f.stage, 20)
      .card((c) =>
        c
          .title(l.title)
          .subtitle(l.line)
          .money(l.price, l.currency)
          .badge(l.labels)
          .member(l.ownerId)
          .cover(l.cover)
          .coverIcon('building-2')
          .editable(l.canEdit),
      )
      .open(open)
      .moves(moves)
      .add(add)
      .menu(() => [ui.menuItem('Archive listing', archive).danger().when(ui.callerHasRole([manager]).eq(true))])
      .empty('No listings here')
      .editable(ui.callerHasRole([manager, 'workspace.admin'])),
    ui
      .kanban(rows, l.id)
      .columns(l.stage, [
        ui.column('lead', 'Lead').collapsed(),
        ui.column('listed', 'Listed').limit(8),
        ui.column('offer', 'Under offer').tone('attention').limit(3, 'block'),
        ui
          .column('sold', 'Sold')
          .tone('ok')
          .noAdd()
          .accepts((r) => r.get(l.stage).eq('offer'), 'Sold only from Under offer.'),
      ])
      .lanes(l.agent, [ui.lane('ana', 'Ana'), ui.lane('bo', 'Bo').collapsed()])
      .fixedLanes()
      .card((c) => c.title(l.title).cover(l.cover).coverInitials())
      .moves(movesStage),
    ui
      .stack([
        ui.recordHeader(record.field(listingView.f.title)).cover(record.field(listingView.f.cover)).coverIcon('building-2'),
        ui
          .gallery(shots, photo.f.id, photo.f.file)
          .caption(photo.f.caption)
          .cover(photo.f.isCover)
          .coverAction(cover)
          .coverLabel('Set as cover')
          .upload(upload, addPhotosRequest.f.files)
          .uploadLabel('Add photos')
          .reorder(reorder)
          .actions(() => [ui.menuItem('Delete', remove).icon('trash-2').danger()])
          .empty('No photos yet')
          .help('The cover shows on the board, in lists and on the map.')
          .editable(record.field(listingView.f.canEdit)),
      ])
      .visible(ui.not(openId.val().empty())),
    ui
      .table(rows)
      .col(l.title, 'Listing')
      .withCover(l.cover)
      .coverInitials()
      .money(l.price, 'Price', l.currency)
      .open(open)
      .compact((r) => r.view(r.get(l.title)).cover(l.cover).coverIcon('building-2')),
    ui.list(rows, l.title).subtitle(l.line).cover(l.cover).coverIcon('building-2').open(open),
    ui.viz.geo
      .map()
      .title('Listings')
      .connection('maps')
      .layer(
        ui.layer
          .points(rows)
          .lat(l.lat)
          .lon(l.lon)
          .id(l.id)
          .cover(l.cover)
          .popup(l.title)
          .popupSubtitle(l.line)
          .popupOpen(open)
          .popupCoverIcon('building-2'),
      ),
  ]);
});

// The dialog of Rename: the new name, then the call.
const renameDialog = ui.dialog(RENAME, (o) => {
  const id = o.param(renameParams.f.id);
  o.title('Rename');
  return o.form(
    renameDocument,
    (f) => {
      f.text(renameDocumentRequest.f.name, 'Name');
      f.cancel('Cancel');
    },
    'Rename',
    (a) => a.callForm(renameDocument, { id }).close(),
  );
});

// Documents (catalog 6): a file store with every option (folders and their crumbs and counts, list and grid, columns,
// uploads and New folder into the open folder, moves by drag and Move to, rename and a bulk Move to Trash, the details'
// fields and history, search, editable as the folder info and each row say, with a notice), and a client's attachments:
// a flat, compact store.
const doc = documentRow.f;

export const documentsScreen = ui.screen(DOCUMENTS, (s) => {
  const client = s.param(documentsParams.f.client);
  s.title('Documents');
  const docs = s.query('documents', ui.call(documents, {}).rows(documentsReply.f.documents).paged());
  const picker = s.query('folders', ui.call(folders, {}).rows(foldersReply.f.folders));
  const history = s.query('document_history', ui.call(documentHistory, {}).rows(documentHistoryReply.f.events));
  const info = s.query('folder_info', ui.call(folderInfoHead, {}));
  const attached = s.query('attachments', ui.call(attachments, { client }).rows(attachmentsReply.f.attachments));
  const upload = s.action('add_documents', (a) => a.call(addDocuments, { folder: ui.moved.folder(doc.id) }));
  const folder = s.action('new_folder', (a) => a.call(newFolder, { parent: ui.moved.folder(doc.id) }));
  const moves = s.rowAction('move_document', docs, (a, r) =>
    a.call(moveDocument, { id: r.get(doc.id), folder: ui.moved.folder(doc.id) }).onError((e) => e.toastError()),
  );
  const renames = s.rowAction('rename_document', docs, (a, r) => a.open(RENAME, { id: r.get(doc.id) }));
  s.overlay(renameDialog);
  const trash = s.rowAction('trash_document', docs, (a, r) =>
    a.confirm(ui.confirm.danger('Move to Trash?')).call(trashDocument, { id: r.get(doc.id) }),
  );
  const attach = s.action('add_attachments', (a) => a.call(addDocuments, { client }));
  const detach = s.rowAction('remove_attachment', attached, (a, r) =>
    a.confirm(ui.confirm.danger('Remove this attachment?')).call(trashDocument, { id: r.get(doc.id) }),
  );
  return ui.stack([
    ui
      .files(docs, doc.id, doc.name)
      .file(doc.file)
      .folder(doc.isFolder, documentsRequest.f.folder, documentsReply.f.path)
      .count(doc.items)
      .columnAs(doc.updatedAt, 'Modified', 'date')
      .columnAs(doc.updatedBy, 'Modified by', 'member')
      .upload(upload, addDocumentsRequest.f.files)
      .uploadLabel('Upload')
      .newFolder(folder)
      .moves(moves)
      .picker(picker, foldersRequest.f.parent, crumb.f.id, crumb.f.name)
      .actions(() => [
        ui.fileAction('Rename…', renames).icon('pencil').shortcut('F2'),
        ui.fileAction('Move to Trash', trash).icon('trash-2').shortcut('Delete').danger().bulk(),
      ])
      .detail(doc.client, 'Client')
      .detail(doc.tags, 'Tags')
      .history(history, documentHistoryRequest.f.id, documentEvent.f.actor, documentEvent.f.what, documentEvent.f.at)
      .search(documentsRequest.f.q, doc.location)
      .views(['list', 'grid'])
      .notice(info.field(folderInfo.f.notice))
      .editable(info.field(folderInfo.f.canEdit))
      .rowEditable(doc.canEdit)
      .compact()
      .empty('This folder is empty')
      .help('Drop files here to upload them to this folder'),
    ui
      .files(attached, doc.id, doc.name)
      .file(doc.file)
      .columnAs(doc.updatedAt, 'Added', 'date')
      .upload(attach, addDocumentsRequest.f.files)
      .uploadLabel('Attach files')
      .actions(() => [ui.fileAction('Remove', detach).icon('trash-2').danger()])
      .compact()
      .empty('No attachments yet'),
  ]);
});

export default plugin({
  id: 'atlas', // the version is package.json's
  title: 'Atlas',
  description: 'The SDK conformance plugin of time travel and maps.',
  roles: { manager },
  scopes: {
    [PROPOSE]: { title: 'Propose and change offers' },
    [SENSITIVE]: { title: 'See commissions', sensitive: true },
  },
  // the sessions screen offers every agent of the workspace the person may call
  capabilities: { 'agents:call': { reason: 'Its sessions screen offers every agent the person may call.', agents: ['*'] } },
  dependencies: [
    {
      plugin: 'crm',
      calls: ['UpdateLead'],
      reads: [{ entity: 'lead', fields: [{ name: 'id', type: 'ref:crm.lead' }, { name: 'name', type: 'string' }] }],
    },
  ],
  entities: { offer, document },
  connections: { maps: { kind: 'maps', title: 'Maps', description: 'The basemap of the deals.' } },
  agents: {
    [ASSISTANT]: {
      title: ASSISTANT_TITLE,
      description: 'Answers in a session with the rights of whoever wrote.',
      icon: 'sparkles',
      session: true,
      callers: [workspace.member],
      modes: ['delegated'],
      scopes: ['read', PROPOSE, 'crm:read'],
      callScopes: [PROPOSE],
    },
  },
  endpoints: {
    quarters: quarters.ui(),
    deals: deals.ui(),
    days: days.ui(),
    sessions: sessions.ui(),
    session: sessionHead.ui(),
    post: post.ui(),
    forward,
    listings: listings.ui(),
    listingStages: listingStages.ui(),
    listingAgents: listingAgents.ui(),
    listingTotals: listingTotals.ui(),
    listing: listingHead.ui(),
    photos: photos.ui(),
    moveListing: moveListing.ui(),
    newListing: newListing.ui(),
    archiveListing: archiveListing.ui(),
    addPhotos: addPhotos.ui(),
    movePhoto: movePhoto.ui(),
    setCover: setCover.ui(),
    deletePhoto: deletePhoto.ui(),
    documents: documents.ui(),
    folders: folders.ui(),
    documentHistory: documentHistory.ui(),
    folderInfo: folderInfoHead.ui(),
    attachments: attachments.ui(),
    addDocuments: addDocuments.ui(),
    newFolder: newFolder.ui(),
    moveDocument: moveDocument.ui(),
    renameDocument: renameDocument.ui(),
    trashDocument: trashDocument.ui(),
  },
  ui: ui.define({ screens: [atlasScreen, sessionsScreen, listingsScreen, documentsScreen] }),
});

// The SDK conformance plugin `atlas`, TypeScript: time travel and maps (catalog revision 4) as one small plugin, the
// same as the Rust and C# versions. A board of cards over a quarters clock: every read (flow, state, scheduled), every
// control, every grain, a window, a second pin with what Compare offers first, the cut of a running period, a state's
// date and a grid's compared column; two maps over the plugin's `maps` connection with every layer type, their roles,
// options and selections, one of them comparing two dates. A sessions screen with an assistant in delegated mode,
// narrowed by its scopes (the plugin's `read` and `propose`, the dependency's `crm:read`) and taking calls only with
// `propose`: a new session starts it for the person who writes, a message to an open one is forwarded in its writer's
// request, and the head shows whose rights the run acts with (the speaker's). Offers whose update and win need
// `propose` and whose commission reads only with `sensitive`, which the assistant does not hold; an endpoint that
// writes to the dependency `crm`, which refuses the assistant's runs (`crm:write` is not among its scopes).
// `--describe` must print sdk/conformance/atlas/descriptor.json.
import { Decimal, endpoint, entity, plugin, role, t, ui, workspace } from '@celobus/sdk';
import * as platform from '@celobus/sdk/platform';

// --- offers ---------------------------------------------------------------------------------------

export const manager = role({ title: 'Deal manager' });
const PROPOSE = 'propose';
const SENSITIVE = 'sensitive';

// Where an offer is.
export const offerStage = t.enum('OfferStage', ['open', 'won', 'lost']);

// An offer on a deal: its owner, its stage and the commission only managers holding `sensitive` read. The owner and
// managers read and create offers; changing one, and marking it won (managers only), also needs `propose`.
export const offer = entity({
  key: 'uuid',
  label: 'name',
  columns: {
    ownerId: t.ref(platform.user),
    name: t.text(),
    stage: offerStage,
    commission: t.decimal().optional(),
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

export default plugin({
  id: 'atlas', // the version is package.json's
  title: 'Atlas',
  description: 'The SDK conformance plugin of time travel and maps.',
  roles: { manager },
  scopes: {
    [PROPOSE]: { title: 'Propose and change offers' },
    [SENSITIVE]: { title: 'See commissions', sensitive: true },
  },
  dependencies: [{ plugin: 'crm', calls: ['UpdateLead'] }],
  entities: { offer },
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
  },
  ui: ui.define({ screens: [atlasScreen, sessionsScreen] }),
});

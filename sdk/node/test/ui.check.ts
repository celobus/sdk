// Static types of UI declarations: field handles come from the message definitions, so a wrong field name, a field
// of another message or a value of the wrong type does not compile. Compiled (not run) by `npm test`; each
// `@ts-expect-error` must be an error.
import { endpoint, t, topic, ui } from '@celobus/sdk';

const status = t.enum('OrderStatus', ['placed', 'paid']);
const order = t.message('Order', { id: t.uuid(), number: t.text(), total: t.decimal(), currency: t.text(), status });
const customer = t.message('Customer', { id: t.uuid(), name: t.text() });
const listRequest = t.message('ListOrdersRequest', { status: status.optional(), pageToken: t.text() });
const listResponse = t.message('ListOrdersResponse', { orders: t.array(order), nextPageToken: t.text() });
const cancelRequest = t.message('CancelOrderRequest', { id: t.uuid(), reason: t.text(), notify: t.bool() });
const orderKey = t.message('OrderKey', { id: t.uuid() });
const params = t.message('OrdersParams', { status: status.optional() });

const listOrders = endpoint({ input: listRequest, output: listResponse, readOnly: true, handler: () => ({ orders: [], nextPageToken: '' }) });
const cancelOrder = endpoint({ input: cancelRequest, output: order, handler: () => ({ id: '', number: '', total: undefined!, currency: '', status: 'paid' as const }) });
const ORDER = topic('order', orderKey);
const ORDERS_SCREEN = ui.screenKey('orders', params);

// @ts-expect-error no such field
void order.f.nope;

// @ts-expect-error the key's field must be a field of the key message
ORDER.by(order.f.id, order.f.id);
// @ts-expect-error a key field and a response field of different types
ORDER.by(orderKey.f.id, order.f.total);
cancelOrder.invalidates(ORDER.by(orderKey.f.id, order.f.id));

ui.screen(ORDERS_SCREEN, (s) => {
  const st = s.param(params.f.status);
  // @ts-expect-error a param must be a field of the screen's params message
  s.param(order.f.status);

  // @ts-expect-error not a field of the request
  ui.call(listOrders, { stauts: st });
  // @ts-expect-error a string param where the request takes the enum
  ui.call(listOrders, { status: ui.lit('x' as string) });
  // @ts-expect-error rows must be a repeated field of the response
  ui.call(listOrders, {}).rows(listResponse.f.nextPageToken);
  // @ts-expect-error rows must be a field of the response
  ui.call(listOrders, {}).rows(order.f.id);

  const orders = s.query('orders', ui.call(listOrders, { status: st }).rows(listResponse.f.orders).paged());
  const one = s.query('one', ui.call(cancelOrder, {}));
  one.field(order.f.number);
  // @ts-expect-error a field of another message
  one.field(customer.f.name);

  const cancel = s.rowAction('cancel', orders, (a, r) =>
    a
      .call(cancelOrder, { id: r.get(order.f.id), notify: true })
      // @ts-expect-error a field of a row of another message
      .call(cancelOrder, { id: r.get(customer.f.id) })
      // @ts-expect-error a string where the request takes a bool
      .call(cancelOrder, { notify: 'yes' })
      .navigate(ORDERS_SCREEN, { status: 'paid' })
      // @ts-expect-error not a value of the enum
      .navigate(ORDERS_SCREEN, { status: 'gone' }),
  );

  s.form(
    cancelOrder,
    (f) => {
      f.textarea(cancelRequest.f.reason, 'Why');
      f.checkbox(cancelRequest.f.notify, 'Tell the customer');
      // @ts-expect-error a form input must be a field of the endpoint's request
      f.text(order.f.number, 'Number');
      // @ts-expect-error a checkbox needs a bool field
      f.checkbox(cancelRequest.f.reason, 'Reason');
    },
    'Cancel',
    (a, v) => a.callForm(cancelOrder, { reason: v.get(cancelRequest.f.reason) }),
  );

  const view = s.state('view', t.enum(t.enum('View', ['list', 'board'])), 'list');
  ui.segmented(view, [['list', 'List'], ['board', 'Board']]);
  // @ts-expect-error not a value of the state's type
  s.action('x', (a) => a.set(view, 'grid'));

  // a segmented over a param takes values of the param's type, optional or not
  ui.segmented(st, [['placed', 'Placed'], ['paid', 'Paid']]);
  // @ts-expect-error not a value of the param's enum
  ui.segmented(st, [['refunded', 'Refunded']]);
  // @ts-expect-error an option is a value, never an absent one
  ui.segmented(st, [[undefined, 'Any']]);
  // @ts-expect-error not a value of the state's type
  ui.segmented(view, [['grid', 'Grid']]);
  // a crumb's args are the params of its screen, like a link's
  ui.breadcrumbs([ui.crumb('Orders', ORDERS_SCREEN, { status: 'paid' }), ui.crumb('Order')]);
  // @ts-expect-error not a value of the param's enum
  ui.crumb('Orders', ORDERS_SCREEN, { status: 'refunded' });
  // a param with a default always has a value: its handle is of the plain type
  const paid = s.paramOr(params.f.status, 'paid');
  s.action('y', (a) => a.setParam(paid, 'placed').navigate(ORDERS_SCREEN, { status: paid }));
  // @ts-expect-error the default is a value of the param's type
  s.paramOr(params.f.status, 'refunded');
  // @ts-expect-error a param with a default is a field of the screen's params message
  s.paramOr(order.f.status, 'paid');
  // a command's args are the params of its screen
  ui.command.navigate('paid', 'Paid orders', ORDERS_SCREEN, { status: 'paid' });
  // @ts-expect-error not a param of the screen the command opens
  ui.command.navigate('paid', 'Paid orders', ORDERS_SCREEN, { state: 'paid' });
  // @ts-expect-error not a value of the param's enum
  ui.command.navigate('paid', 'Paid orders', ORDERS_SCREEN, { status: 'refunded' });

  return ui.stack([
    ui.filterBar([st.select()]),
    ui
      .table(orders)
      .col(order.f.number, 'Order')
      .money(order.f.total, 'Total', order.f.currency)
      .status(order.f.status, 'Status', { placed: 'attention', paid: 'ok' })
      // @ts-expect-error a column of another message
      .col(customer.f.name, 'Customer')
      // @ts-expect-error not a value of the enum
      .status(order.f.status, 'Status', { shipped: 'ok' })
      // @ts-expect-error not a tone
      .status(order.f.status, 'Status', { paid: 'green' })
      .rowButton((r) => ui.button('Cancel', cancel).danger().visible(r.get(order.f.status).eq('placed')))
      // @ts-expect-error not a value of the enum
      .rowButton((r) => ui.button('Cancel', cancel).visible(r.get(order.f.status).eq('shipped'))),
    ui
      .table(orders)
      .col(order.f.number, 'Order')
      .secondLine(order.f.currency)
      // @ts-expect-error a second line of another message
      .secondLine(customer.f.name)
      .compact((r) => r.view(r.get(order.f.number)).money(order.f.currency))
      // @ts-expect-error a compact row's currency of another message
      .compact((r) => r.view(r.get(order.f.number)).money(customer.f.name)),
    ui.list(orders, order.f.number),
    // @ts-expect-error a list title of another message
    ui.list(orders, customer.f.name),
    ui.viz.bar
      .column()
      .labels(orders, order.f.number)
      .values(orders, order.f.total)
      .series(orders, [[order.f.total, 'Total']])
      .rows(orders, { name: order.f.number, value: order.f.total })
      .value('value', one.field(order.f.total))
      .selectState(view)
      .selectParam(st)
      .open(ORDERS_SCREEN, { status: 'paid' })
      // @ts-expect-error a column of another message
      .values(orders, customer.f.name)
      // @ts-expect-error a series of another message
      .series(orders, [[customer.f.name, 'Name']])
      // @ts-expect-error a row key of another message
      .rows(orders, { name: customer.f.name })
      // @ts-expect-error not a param of the screen the link leads to
      .open(ORDERS_SCREEN, { state: 'paid' }),
    ui.viz.meter.meterList(),
    ui.board().quarter(ui.viz.figure.metric()).span(8, ui.table(orders)).full(ui.heading('All')),
    // @ts-expect-error an item is a node
    ui.board().half('Revenue'),
    ui.viz('figure', 'metric'),
    // a pair the catalogue does not have is still a node (`plugin check` names it); a constructor is not
    ui.viz('figure', 'column'),
    // @ts-expect-error no such kind in the family
    ui.viz.figure.column(),
    // @ts-expect-error no such family
    ui.viz.pie.pie(),
    ui.fields([ui.item('Total', one.field(order.f.total)).moneyIn('USD')]),
    ui.text(ui.row(order.f.number)),
  ]);
});

// ctx.invalidate takes the topic's key message
const ALL_ORDERS = topic('orders', t.message('AllOrders', {}));
endpoint({
  input: cancelRequest,
  output: order,
  handler: (ctx, { id }) => {
    ctx.invalidate(ORDER, { id });
    ctx.invalidateAll(ALL_ORDERS);
    // @ts-expect-error not a field of the key message
    ctx.invalidate(ORDER, { number: '1' });
    // @ts-expect-error the key's field has the wrong type
    ctx.invalidate(ORDER, { id: 1 });
    return { id, number: '', total: undefined!, currency: '', status: 'paid' as const };
  },
});

// catalog 3: paths, joins, post templates and steps are typed by the row message
const face = t.message('Face', { id: t.text(), name: t.text(), agent: t.bool() });
const summary = t.message('Summary', { count: t.int() });
const msg = t.message('Msg', { id: t.text(), by: t.text(), text: t.text(), thread: summary.optional(), faces: t.array(face), mine: t.bool() });
const channelView = t.message('ChannelView', { messages: t.array(msg), people: t.array(face), older: t.text() });
const channelRequest = t.message('ChannelRequest', { id: t.text(), pageToken: t.text() });
const getChannel = endpoint({ input: channelRequest, output: channelView, readOnly: true, handler: () => ({ messages: [], people: [], older: '' }) });
const posted = t.message('Posted', { message: msg.optional(), order: order.optional() });
const who = ui.via('who', msg, face);
ui.path(msg.f.thread, summary.f.count);
ui.path(msg.f.faces, face.f.name);
// @ts-expect-error a field of another message than the one the path leads to
ui.path(msg.f.thread, face.f.name);
// @ts-expect-error a path continues only into a message
ui.path(msg.f.text, face.f.name);
// @ts-expect-error a field of another message than the joined one
who.f(summary.f.count);

ui.screen('channel', (s) => {
  const msgs = s.query(
    'channel',
    ui.call(getChannel, { id: 'c' })
      .rows(channelView.f.messages)
      .older(channelView.f.older, channelRequest.f.pageToken)
      .join(who, channelView.f.people, face.f.id, msg.f.by),
  );
  // @ts-expect-error the key and the row's field have different types
  ui.call(getChannel, {}).rows(channelView.f.messages).join(who, channelView.f.people, face.f.agent, msg.f.by);
  // @ts-expect-error the older token is a field of the response
  ui.call(getChannel, {}).older(channelRequest.f.pageToken, channelRequest.f.pageToken);
  const thread = s.rowAction('thread', msgs, (a, r) => a.replyTo(r.at(who.f(face.f.name)), r.get(msg.f.id)));
  s.action('merge', (a) => a.merge(msgs, ui.result(posted.f.message)));
  // @ts-expect-error a row of another message
  s.action('merge2', (a) => a.merge(msgs, ui.result(posted.f.order)));
  return ui.stream(msgs).key(msg.f.id).post((p) =>
    p
      .author(who.f(face.f.name))
      .markdown(msg.f.text)
      .mine(msg.f.mine)
      .summary(ui.path(msg.f.thread, summary.f.count), thread)
      .process(msg.f.thread, (w) => w.state(summary.f.count))
      // @ts-expect-error a template's field of another message
      .time(order.f.number)
      // @ts-expect-error `mine` is a bool field
      .mine(msg.f.text),
  );
});

// catalog 4: time travel (`ui.time`) and maps (`ui.viz.geo.map()`, `ui.layer`); the periods' and the layers' fields
// are typed by their rows
const period = t.message('Period', { key: t.text(), label: t.text(), total: t.decimal(), running: t.bool(), on: t.date() });
const periodsResponse = t.message('PeriodsResponse', { periods: t.array(period) });
const place = t.message('Place', {
  id: t.text(), name: t.text(), lat: t.double(), lon: t.double(), price: t.decimal(), group: t.text(), stage: t.text(),
  flag: t.bool(), frame: t.text(), shape: t.text(), state: t.text(), ours: t.bool(),
  fromLat: t.double(), fromLon: t.double(), toLat: t.double(), toLon: t.double(),
});
const placesResponse = t.message('PlacesResponse', { places: t.array(place) });
const atlasParams = t.message('AtlasParams', {
  at: t.text().optional(), then: t.text().optional(), window: t.int().optional(), upto: t.int().optional(), area: t.text().optional(),
});
const getPeriods = endpoint({ input: t.message('PeriodsRequest', {}), output: periodsResponse, readOnly: true, handler: () => ({ periods: [] }) });
const getPlaces = endpoint({ input: t.message('PlacesRequest', {}), output: placesResponse, readOnly: true, handler: () => ({ places: [] }) });

ui.screen(ui.screenKey('atlas', atlasParams), (s) => {
  const at = s.param(atlasParams.f.at);
  const then = s.param(atlasParams.f.then);
  const window = s.param(atlasParams.f.window);
  const upto = s.param(atlasParams.f.upto);
  const area = s.param(atlasParams.f.area);
  const shown = s.state('shown', t.text(), '');
  const before = s.state('before', t.text(), '');
  const cut = s.state('cut', t.int(), 0);
  const width = s.state('width', t.int(), 1);
  const picked = s.state('picked', t.text(), '');
  const periods = s.query('periods', ui.call(getPeriods, {}).rows(periodsResponse.f.periods));
  const places = s.query('places', ui.call(getPlaces, {}).rows(placesResponse.f.places));

  const flow = ui.time
    .flow(periods, period.f.key, period.f.label)
    .at(at)
    .compare(then)
    .compareBy('year')
    .upto(upto)
    .window(window)
    .control('brush')
    .grain('quarter')
    .track(period.f.total)
    .partial(period.f.running)
    .key(1);
  const level = ui.time
    .state(periods, period.f.key, period.f.label)
    .at(shown)
    .compare(before)
    .compareBy('previous')
    .upto(cut)
    .window(width)
    .date(period.f.on)
    .grain('month');
  const booked = ui.time.scheduled(periods, period.f.key, period.f.label).at(shown).partial(period.f.running).grain('week');
  for (const c of ['strip', 'brush', 'ruler', 'slider', 'stepper', 'screen', 'axis'] as const) flow.control(c);
  for (const g of ['day', 'week', 'month', 'quarter', 'year'] as const) level.grain(g);
  // @ts-expect-error a grain the contract does not have
  level.grain('hour');
  // @ts-expect-error a control the contract does not have
  flow.control('wheel');
  // @ts-expect-error "Compare" offers a year or the period before
  flow.compareBy('month');
  // @ts-expect-error the running period is a bool field
  booked.partial(period.f.label);
  // @ts-expect-error the column of a grid's change is its index
  flow.key('total');

  const map = ui.viz.geo
    .map()
    .title('Places')
    .connection('maps')
    .time(flow)
    .layer(
      ui.layer
        .points(places)
        .lat(place.f.lat).lon(place.f.lon).value(place.f.price).name(place.f.name).id(place.f.id)
        .group(place.f.group).stage(place.f.stage).flag(place.f.flag).frame(place.f.frame)
        .title('Places').option('size', true).selectState(picked),
    )
    .layer(ui.layer.hex(places).lat(place.f.lat).lon(place.f.lon).value(place.f.price))
    .layer(ui.layer.regions(places).shape(place.f.shape).value(place.f.price).name(place.f.name).id(place.f.id).group(place.f.group))
    .layer(ui.layer.marks(places).lat(place.f.lat).lon(place.f.lon).value(place.f.price).name(place.f.name).id(place.f.id))
    .layer(ui.layer.flows(places).from(place.f.fromLat, place.f.fromLon).to(place.f.toLat, place.f.toLon).value(place.f.price).name(place.f.name))
    .layer(ui.layer.rings(places).lat(place.f.lat).lon(place.f.lon).name(place.f.name).option('distances', [1, 2, 3]))
    .layer(ui.layer.change(places).lat(place.f.lat).lon(place.f.lon).state(place.f.state).value(place.f.price).name(place.f.name).id(place.f.id))
    .layer(ui.layer.share(places).lat(place.f.lat).lon(place.f.lon).ours(place.f.ours).field('value', place.f.price))
    .layer(ui.layer.area().title('Drawn area').selectParam(area))
    .layer(ui.layer.area().selectState(picked));
  // @ts-expect-error a layer's field is a field of its rows
  ui.layer.points(places).lat(period.f.total);
  // @ts-expect-error a flag is a bool field
  ui.layer.points(places).flag(place.f.name);
  // @ts-expect-error a layer type the contract does not have
  ui.layer.heat(places);
  // @ts-expect-error a map takes layers, not rows
  ui.viz.geo.map().layer(places);

  return ui
    .board()
    .half(ui.viz.bar.bar().title('Top').rows(places, { name: place.f.name, value: place.f.price }).time(flow))
    .half(ui.viz.figure.metric().time(level))
    .half(ui.viz.time.schedule().time(booked))
    .half(ui.viz.table.grid().time(flow))
    .full(map);
});

// catalog 4: a sessions sidebar, a state's phone default, a rich side list, the composer's recipients
const sessionParams = t.message('SessionParams', { s: t.text().optional() });
ui.screen(ui.screenKey('sessions', sessionParams), (s) => {
  const open = s.param(sessionParams.f.s);
  const agent = s.state('agent', t.text(), '');
  const q = s.state('q', t.text(), '');
  s.state('fresh', t.bool(), true, { phone: false });
  // @ts-expect-error the phone default has the state's type
  s.state('wide', t.bool(), true, { phone: 'no' });
  const people = s.query('people', ui.call(getChannel, {}).rows(channelView.f.people));
  // @ts-expect-error a search state holds text
  ui.list(people, face.f.name).searchState(s.state('n', t.bool(), false));
  return ui.split(
    ui.list(people, face.f.name).tile(face.f.name).selected(open, face.f.id).section(face.f.name).search('Find').searchState(q),
    ui.stack([
      ui.list(people, face.f.name).tile(face.f.name, face.f.id).selected(agent, face.f.id),
      ui.composer(s.action('send', (a) => a.toast('sent')))
        .to(ui.recipients(people, face.f.id, face.f.name).tile(face.f.name, face.f.id).default(agent).state(agent).title('To')),
      ui.composer(s.action('send2', (a) => a.toast('sent'))).to(ui.recipients(people, face.f.id, face.f.name).default('a-1')),
    ]),
  ).fill().sidebar(280, { min: 240, max: 400 });
});

// catalog 5: a board, a gallery and covers
const dealStage = t.enum('DealStage', ['lead', 'won']);
const dealCard = t.message('DealCard', {
  id: t.text(),
  title: t.text(),
  stage: dealStage,
  owner: t.text(),
  amount: t.decimal(),
  currency: t.text(),
  signed: t.bool(),
  labels: t.array(t.text()),
  cover: t.file().optional(),
});
const dealsReq = t.message('DealCardsRequest', { stage: dealStage, pageToken: t.text() });
const dealsResp = t.message('DealCardsResponse', { deals: t.array(dealCard), nextPageToken: t.text() });
const stageItem = t.message('StageItem', { id: dealStage, name: t.text(), tone: t.text(), position: t.int(), open: t.bool() });
const stagesResp = t.message('StageItems', { stages: t.array(stageItem) });
const ownerItem = t.message('OwnerItem', { id: t.text(), name: t.text() });
const ownersResp = t.message('OwnerItems', { owners: t.array(ownerItem) });
const stageSum = t.message('StageSum', { stage: dealStage, count: t.bigint(), amount: t.decimal() });
const sumsResp = t.message('StageSums', { sums: t.array(stageSum) });
const moveReq = t.message('MoveDealRequest', { id: t.text(), stage: dealStage, owner: t.text(), before: t.text(), index: t.int() });
const shot = t.message('Shot', { id: t.text(), file: t.file(), caption: t.text(), isCover: t.bool(), files: t.array(t.file()) });
const shotsResp = t.message('Shots', { shots: t.array(shot) });
const addShotsReq = t.message('AddShotsRequest', { files: t.array(t.file()), note: t.text() });
const listDeals = endpoint({ input: dealsReq, output: dealsResp, readOnly: true, handler: () => ({ deals: [], nextPageToken: '' }) });
const listStages = endpoint({ input: params, output: stagesResp, readOnly: true, handler: () => ({ stages: [] }) });
const listOwners = endpoint({ input: params, output: ownersResp, readOnly: true, handler: () => ({ owners: [] }) });
const listSums = endpoint({ input: params, output: sumsResp, readOnly: true, handler: () => ({ sums: [] }) });
const listShots = endpoint({ input: params, output: shotsResp, readOnly: true, handler: () => ({ shots: [] }) });
const moveDeal = endpoint({ input: moveReq, output: orderKey, handler: () => ({ id: '' }) });
const addShots = endpoint({ input: addShotsReq, output: orderKey, handler: () => ({ id: '' }) });
const dealView = t.message('DealView', { title: t.text(), cover: t.file().optional() });
const getDeal = endpoint({ input: params, output: dealView, readOnly: true, handler: () => ({ title: '' }) });

ui.screen('pipeline', (s) => {
  const deals = s.query('deals', ui.call(listDeals, {}).rows(dealsResp.f.deals).paged());
  const stages = s.query('stages', ui.call(listStages, {}).rows(stagesResp.f.stages));
  const owners = s.query('owners', ui.call(listOwners, {}).rows(ownersResp.f.owners));
  const sums = s.query('sums', ui.call(listSums, {}).rows(sumsResp.f.sums));
  const shots = s.query('shots', ui.call(listShots, {}).rows(shotsResp.f.shots));
  const head = s.query('deal', ui.call(getDeal, {}));
  // the drop values take their type from the field or from where they go
  const move = s.rowAction('move', deals, (a, r) =>
    a.call(moveDeal, {
      id: r.get(dealCard.f.id),
      stage: ui.moved.column(),
      owner: ui.moved.lane(dealCard.f.owner),
      before: ui.moved.before(),
      index: ui.moved.index(),
    }),
  );
  s.rowAction('move2', deals, (a) => a.call(moveDeal, { stage: ui.moved.column(dealCard.f.stage), before: ui.moved.after(dealCard.f.id) }));
  // @ts-expect-error the drop's index is an int
  s.rowAction('move3', deals, (a) => a.call(moveDeal, { before: ui.moved.index() }));
  // @ts-expect-error a column's value of another field type
  s.rowAction('move4', deals, (a) => a.call(moveDeal, { stage: ui.moved.column(dealCard.f.owner) }));
  const upload = s.action('upload', (a) => a.toast('Uploaded'));

  const board = ui
    .kanban(deals, dealCard.f.id)
    .columnsFrom(
      dealCard.f.stage,
      ui.columnsFrom(stages, stageItem.f.id, stageItem.f.name).tone(stageItem.f.tone).order(stageItem.f.position).add(stageItem.f.open),
    )
    .lanesFrom(dealCard.f.owner, ui.lanesFrom(owners, ownerItem.f.id, ownerItem.f.name))
    .accepts((r) => ui.columnField(stageItem.f.open).eq(true).and(r.get(dealCard.f.signed).eq(true)), 'Closed stage.')
    .accepts(ui.moved.lane().ne(''), 'Pick an owner.')
    .totals(sums, stageSum.f.stage, stageSum.f.count)
    .totalsSum(stageSum.f.amount)
    .pageBy(dealsReq.f.stage, 20)
    .card((c) =>
      c
        .title(dealCard.f.title)
        .moneyIn(dealCard.f.amount, 'USD')
        .fieldAs(dealCard.f.amount, 'number')
        .status(dealCard.f.stage, { won: 'ok' })
        .badge(dealCard.f.labels)
        .member(dealCard.f.owner)
        .cover(dealCard.f.cover)
        .coverInitials(),
    )
    .moves(move)
    .menu((r) => [ui.menuItem('Archive', move).when(r.get(dealCard.f.signed).eq(false))]);
  // @ts-expect-error the totals' sum is a field of the totals' rows
  board.totalsSum(dealCard.f.amount);
  // @ts-expect-error the totals' currency is a field of the totals' rows
  board.totalsMoney(stageSum.f.amount, dealCard.f.currency);
  // @ts-expect-error a sum needs the totals first
  ui.kanban(deals, dealCard.f.id).totalsSum(stageSum.f.amount);
  // @ts-expect-error a status's tones are values of the enum
  ui.kanban(deals, dealCard.f.id).card((c) => c.status(dealCard.f.stage, { gone: 'ok' }));
  // @ts-expect-error a format the kit does not have
  ui.kanban(deals, dealCard.f.id).card((c) => c.fieldAs(dealCard.f.amount, 'currency'));
  // @ts-expect-error a card's cover is a file field
  ui.kanban(deals, dealCard.f.id).card((c) => c.cover(dealCard.f.title));
  // @ts-expect-error the key is a field of the board's rows
  ui.kanban(deals, stageItem.f.id);

  const listed = ui
    .kanban(deals, dealCard.f.id)
    .columns(dealCard.f.stage, [
      ui.column('lead', 'Lead').collapsed().limit(5),
      ui.column('won', 'Won').tone('ok').limit(3, 'block').noAdd().accepts((r) => r.get(dealCard.f.signed).eq(true), 'Needs a signed quote.'),
    ])
    .lanes(dealCard.f.owner, [ui.lane('ana', 'Ana'), ui.lane('bo', 'Bo').collapsed()])
    .fixedLanes()
    .card((c) => c.title(dealCard.f.title));
  // columns of a bool or an int field, lanes of an optional field, columns from a query by an optional field
  const flags = t.message('Flags', { id: t.text(), done: t.bool(), rank: t.int(), team: t.text().optional(), stage: dealStage.optional() });
  const flagsResp = t.message('FlagsResponse', { flags: t.array(flags) });
  const listFlags = endpoint({ input: params, output: flagsResp, readOnly: true, handler: () => ({ flags: [] }) });
  const flagRows = s.query('flags', ui.call(listFlags, {}).rows(flagsResp.f.flags));
  ui.kanban(flagRows, flags.f.id).columns(flags.f.done, [ui.column(false, 'Open'), ui.column(true, 'Done')]).lanes(flags.f.team, [ui.lane('a', 'A')]);
  ui.kanban(flagRows, flags.f.id).columns(flags.f.rank, [ui.column(1, 'First'), ui.column(2, 'Second')]);
  ui.kanban(flagRows, flags.f.id).columnsFrom(flags.f.stage, ui.columnsFrom(stages, stageItem.f.id, stageItem.f.name));
  // @ts-expect-error a bool field's columns are bools
  ui.kanban(flagRows, flags.f.id).columns(flags.f.done, [ui.column('yes', 'Yes')]);
  // @ts-expect-error not a value of the column field's enum
  ui.kanban(deals, dealCard.f.id).columns(dealCard.f.stage, [ui.column('gone', 'Gone')]);
  // @ts-expect-error a lane of a string field takes strings
  ui.kanban(deals, dealCard.f.id).lanes(dealCard.f.owner, [ui.lane(1, 'One')]);
  // @ts-expect-error a limit mode the contract does not have
  ui.column('lead', 'Lead').limit(3, 'hard');
  // @ts-expect-error columns from a query whose value field has another type
  ui.kanban(deals, dealCard.f.id).columnsFrom(dealCard.f.stage, ui.columnsFrom(owners, ownerItem.f.id, ownerItem.f.name));
  // @ts-expect-error an order is an int field
  ui.columnsFrom(stages, stageItem.f.id, stageItem.f.name).order(stageItem.f.name);
  // @ts-expect-error a collapsed field is a bool
  ui.columnsFrom(stages, stageItem.f.id, stageItem.f.name).collapsed(stageItem.f.name);
  // @ts-expect-error a field of another query's rows
  ui.columnsFrom(stages, stageItem.f.id, stageItem.f.name).tone(ownerItem.f.name);

  const photos = ui
    .gallery(shots, shot.f.id, shot.f.file)
    .caption(shot.f.caption)
    .cover(shot.f.isCover)
    .coverAction(move)
    .coverLabel('Make cover')
    .upload(upload, addShotsReq.f.files)
    .uploadLabel('Add photos')
    .reorder(move)
    .actions((r) => [ui.menuItem('Delete', move).danger().when(r.get(shot.f.isCover).eq(false))])
    .empty('No photos')
    .help('Images only');
  // @ts-expect-error a gallery's file is a single file
  ui.gallery(shots, shot.f.id, shot.f.files);
  // @ts-expect-error the cover is a bool field
  ui.gallery(shots, shot.f.id, shot.f.file).cover(shot.f.caption);
  // @ts-expect-error a caption is a string field
  ui.gallery(shots, shot.f.id, shot.f.file).caption(shot.f.isCover);
  // @ts-expect-error uploads go into a file field
  ui.gallery(shots, shot.f.id, shot.f.file).upload(upload, addShotsReq.f.note);

  return ui.stack([
    board,
    listed,
    ui.recordHeader(head.field(dealView.f.title)).cover(head.field(dealView.f.cover)).coverIcon('building-2'),
    // @ts-expect-error a record's cover is a file value
    ui.recordHeader(head.field(dealView.f.title)).cover(head.field(dealView.f.title)),
    photos,
    ui.table(deals).col(dealCard.f.title, 'Deal').withCover(dealCard.f.cover).coverIcon('building-2')
      .compact((r) => r.view(r.get(dealCard.f.title)).cover(dealCard.f.cover).coverInitials()),
    // @ts-expect-error a table's cover is a file field
    ui.table(deals).col(dealCard.f.title, 'Deal').withCover(dealCard.f.title),
    ui.list(deals, dealCard.f.title).cover(dealCard.f.cover).coverInitials(),
    ui.viz.geo.map().layer(
      ui.layer.points(deals).cover(dealCard.f.cover).popup(dealCard.f.title).popupSubtitle(dealCard.f.owner).popupOpen(move).popupCoverInitials(),
    ),
  ]);
});

// catalog 6: a file store
const fileDoc = t.message('FileDoc', { id: t.uuid(), name: t.text(), file: t.file().optional(), files: t.array(t.file()), isFolder: t.bool(), items: t.int(), location: t.text(), canEdit: t.bool() });
const fileCrumb = t.message('FileCrumb', { id: t.uuid(), name: t.text() });
const fileDocsReq = t.message('FileDocsRequest', { folder: t.uuid(), q: t.text() });
const fileDocsResp = t.message('FileDocs', { docs: t.array(fileDoc), path: t.array(fileCrumb), title: t.text() });
const fileFolder = t.message('FileFolder', { id: t.uuid(), name: t.text(), size: t.int() });
const fileFoldersResp = t.message('FileFolders', { folders: t.array(fileFolder) });
const fileEvent = t.message('FileEvent', { actor: t.text(), what: t.text(), at: t.bigint(), n: t.int() });
const fileEventsResp = t.message('FileEvents', { events: t.array(fileEvent) });
const addDocsReq = t.message('AddDocsRequest', { files: t.array(t.file()), folder: t.uuid(), note: t.text() });
const listDocs = endpoint({ input: fileDocsReq, output: fileDocsResp, readOnly: true, handler: () => ({ docs: [], path: [], title: '' }) });
const listFolders = endpoint({ input: fileDocsReq, output: fileFoldersResp, readOnly: true, handler: () => ({ folders: [] }) });
const listEvents = endpoint({ input: orderKey, output: fileEventsResp, readOnly: true, handler: () => ({ events: [] }) });
const addDocs = endpoint({ input: addDocsReq, output: orderKey, handler: () => ({ id: '' }) });

ui.screen('documents', (s) => {
  const docs = s.query('docs', ui.call(listDocs, {}).rows(fileDocsResp.f.docs));
  const folders = s.query('folders', ui.call(listFolders, {}).rows(fileFoldersResp.f.folders));
  const events = s.query('events', ui.call(listEvents, {}).rows(fileEventsResp.f.events));
  const add = s.action('add', (a) => a.call(addDocs, { folder: ui.moved.folder() }));
  const store = ui
    .files(docs, fileDoc.f.id, fileDoc.f.name)
    .file(fileDoc.f.file)
    .folder(fileDoc.f.isFolder, fileDocsReq.f.folder, fileDocsResp.f.path)
    .count(fileDoc.f.items)
    .column(fileDoc.f.location, 'Where')
    .columnAs(fileDoc.f.items, 'Items', 'number', { decimals: 0 })
    .detailAs(fileDoc.f.location, 'Where', 'mono')
    .upload(add, addDocsReq.f.files)
    .moves(add)
    .picker(folders, fileDocsReq.f.folder, fileFolder.f.id, fileFolder.f.name)
    .actions((r) => [ui.fileAction('Rename…', add).icon('pencil').shortcut('F2').when(r.get(fileDoc.f.canEdit).eq(true))])
    .history(events, orderKey.f.id, fileEvent.f.actor, fileEvent.f.what, fileEvent.f.at)
    .search(fileDocsReq.f.q, fileDoc.f.location)
    .views(['grid', 'list'])
    .rowEditable(fileDoc.f.canEdit);
  // @ts-expect-error a store's name is a string field
  ui.files(docs, fileDoc.f.id, fileDoc.f.isFolder);
  // @ts-expect-error a store's file is a single file
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).file(fileDoc.f.files);
  // @ts-expect-error the folder mark is a bool field
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).folder(fileDoc.f.name, fileDocsReq.f.folder, fileDocsResp.f.path);
  // @ts-expect-error the crumbs are a list field of the answer
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).folder(fileDoc.f.isFolder, fileDocsReq.f.folder, fileDocsResp.f.title);
  // @ts-expect-error a count is an int field
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).folder(fileDoc.f.isFolder, fileDocsReq.f.folder, fileDocsResp.f.path).count(fileDoc.f.name);
  // @ts-expect-error uploads go into a file field
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).upload(add, addDocsReq.f.note);
  // @ts-expect-error a picker's name is a string field
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).picker(folders, fileDocsReq.f.folder, fileFolder.f.id, fileFolder.f.size);
  // @ts-expect-error search text goes into a string field
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).search(fileDoc.f.items, fileDoc.f.location);
  // @ts-expect-error a view is list or grid
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).views(['table']);
  // @ts-expect-error row edit rights are a bool field
  ui.files(docs, fileDoc.f.id, fileDoc.f.name).rowEditable(fileDoc.f.name);
  return store;
});

// catalog 7: who sees a screen, an entry and a command
{
  const admins = ui.callerHasRole(['workspace.admin']);
  ui.screen('visible', () => ui.divider()).visible(admins.eq(true));
  ui.entry(ui.screenKey('visible'), 'Visible').visible(admins.eq(true));
  ui.command.navigate('visible', 'Visible', ui.screenKey('visible')).visible(ui.not(admins.eq(true)));
  // @ts-expect-error a condition, not a bool value
  ui.screen('visible', () => ui.divider()).visible(admins);
  // @ts-expect-error a condition, not a bool value
  ui.entry(ui.screenKey('visible'), 'Visible').visible(admins);
  // @ts-expect-error a condition, not a bool value
  ui.command.navigate('visible', 'Visible', ui.screenKey('visible')).visible(admins);
  // @ts-expect-error an overlay has no visible: what opens it has
  ui.dialog('visible', () => ui.divider()).visible(admins.eq(true));
}

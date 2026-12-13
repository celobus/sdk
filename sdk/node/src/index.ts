// @celobus/sdk: the celobus plugin SDK for Node.js (TypeScript).
//
//   import { endpoint, plugin, role, t } from '@celobus/sdk';
//   const clerk = role({ title: 'Order clerk' });
//   export default plugin({
//     id: 'hello', title: 'Hello', roles: { clerk },
//     endpoints: {
//       hello: endpoint({
//         input: t.message('HelloRequest', { name: t.text() }),
//         output: t.message('HelloReply', { text: t.text() }),
//         roles: [clerk],
//         async handler(ctx, { name }) { return { text: `Hello, ${name}!` }; },
//       }),
//     },
//   });
//   // src/main.ts: import plugin from './index.js'; await plugin.serve();
//
// A public endpoint: `endpoint({ .., auth: 'public' })` (or a raw one) takes callers without a token
// (`ctx.caller.kind === 'anonymous'`), who read only what is granted `public` and write nothing themselves:
// the handler writes with `ctx.asSystem(reason)`. A raw endpoint takes the HTTP request as it came and answers any
// response: `export const paymentHook = raw({ auth: 'public', methods: ['POST'], async handler(ctx, req) { if
// (!verifyHmac({ secret, body: req.body, signature: req.header('x-signature') })) return
// HttpResponse.status(400).text('bad signature'); .. return HttpResponse.ok(); } })`, listed in
// `plugin({ raw: { paymentHook } })`.
//
// A background job: `export const remindUnpaid = job({ payload: { olderThanDays: t.int() }, cron: '0 9 * * 1-5',
// roles: ['workspace.admin'], async handler(ctx, p) { .. } })`, listed in `plugin({ jobs: { remindUnpaid } })`,
// started with `ctx.jobs.enqueue(remindUnpaid, { olderThanDays: 7 })` by a caller holding one of its `roles` (a job
// without `roles` is enqueued by the system only: its schedule, a run as the system).
//
// Files: a field `t.file({ maxSize: '1 GiB', accept: ['text/csv'] })` (a list: `t.array(t.file())`) holds a `File`
// (`{ id, name, type, size }`), never its bytes; `ctx.files.open(file)` streams them (`.lines()`),
// `ctx.files.create(name, type)` writes a new file (`write`, then `finish` gives its `File`), `ctx.files.head(file)`.
// Screens bind them with `f.upload(..)` in a form, `.attach(..)` on a composer, `.files(..)` on a post, a `file` column.
//
// An analytic view: `export const sales = view({ columns: { day: t.date(), amount: t.decimal() }, query: (q) =>
// q.from(orderLine).join(order, orderLine.f.orderId).where(order.f.paidAt.geCol(daysAgo(365)))
// .columns({ day: order.f.paidAt.day(), amount: orderLine.f.amount }) })`, listed in `plugin({ views: { sales } })`,
// read with `ctx.query(sales)` or `ctx.analytics().query(sales)`.
//
// The Data Lakehouse: `export const stock = lakeTable({ layer: core, columns: { day: t.date(), sku: t.text() },
// partition: ['day'], key: ['day', 'sku'], read: [analyst] })`, listed in `plugin({ layers: { core }, lakeTables:
// { stock } })`, written with `ctx.lake().table(stock).replace(..)`, `.append(rows, { key })` or `.merge(rows)`, read
// with `ctx.lake().query(stock)`; a table computed by the platform declares its `model: (m) => m.from(stockFile)
// ..columns({..})`; models and loads refresh automatically after the tables they read change (`RefreshPolicy.auto()`,
// their default over lake tables and histories: after a quiet period of 30 s, at the latest after 10 minutes), or
// only when asked (`RefreshPolicy.manual()`, `ctx.lake().refresh(stock)`); a writer settles its writes
// (`ctx.lake().settle()` → a `VisibilityToken`) and a reader waits until they are visible to its analytic reads
// (`ctx.analytics().waitVisible(token)`). An entity keeps its history with
// `entity({ history: { layer: audit, read: [analyst] }, columns: { status: t.text().history() } })`, read with
// `ctx.lake().history(ticket)` (`historyOf(ticket).f.validFrom`, `.eachDay()`). An entity stored in OLAP
// (`entity({ storage: 'olap', olapKey: [..], load: (l) => l.from(mart)..columns({..}) })`) is filled automatically
// after the tables its load reads change, or when the plugin asks (`ctx.analytics().snapshot().load(e).request()` → a
// `Ticket`), and read with `ctx.analytics().query(e)`.
// Geodata: a `t.geometry()` column holds a GeoJSON geometry (`point(lon, lat)`, `geometry(text | bytes)`); lake and
// analytic queries, views, models and loads test it (`geom.within(..)`, `.dwithin(p, 5000)`, `.inBox(w, s, e, n)`),
// measure it (`.distance(p)`, `.area()`, `.simplify(m)`) and join on it (`join(district, poi.f.geom.within(
// district.f.geom))`).
//
// Locales: the text written in code is English (`ui.text('orders.title', 'Orders')`); each other locale is registered
// with `plugin({ i18n: { defaultLocale: 'en', locales: ['en', 'es'] } })` and its texts are read from
// `locales/es.yaml` in the plugin's package (nested maps or flat dotted keys) when the plugin describes itself.
// A text the code builds is declared with `text(key, en)` (its English goes into the descriptor by itself) and built
// in the workspace's language with `ctx.text(it, args)` (`ctx.locale`).
export { Decimal, type DecimalLike } from "./decimal.js";
export {
  EntityDef,
  EnumDef,
  Field,
  FieldRef,
  Filter,
  MessageDef,
  Order,
  and,
  not,
  or,
  PlatformEntity,
  ColCmp,
  Bucket,
  DaysAgo,
  Parsed,
  GeoTerm,
  SpatialCond,
  ViewDef,
  daysAgo,
  entity,
  view,
  t,
  type AnyField,
  type File,
  type FileOptions,
  type EntityOptions,
  type ForeignEntityOptions,
  type FieldRefs,
  type Infer,
  type IoType,
  type Insert,
  type IoValue,
  type KeyType,
  type Patch,
  type RefTarget,
  type Row,
  type ScalarType,
  type Shape,
  type Stored,
  type ValueOf,
  type Included,
  type IncludedRow,
  type RefOptions,
  type OnDelete,
  type ColumnOf,
  type PlatformRow,
  type TargetOf,
  type UntypedRef,
  type BucketUnit,
  type DayOf,
  type ViewOptions,
  type ViewRow,
  type HistoryOptions,
  type ParseKind,
  type ParseValue,
  type MessageKind,
  type MessageOptions,
  type SettingBound,
  type GeoOperand,
} from "./schema.js";
export {
  geometry,
  point,
  type Geometry,
  type GeometryCollection,
  type LineString,
  type MultiLineString,
  type MultiPoint,
  type MultiPolygon,
  type Point,
  type Polygon,
  type Position,
} from "./geo.js";
export { Secret } from "./secret.js";
export { SettingsDef, settingsDef, type SettingsChange, type SettingsOptions } from "./settings.js";
export type { I18nOptions } from "./i18n.js";
export { text, type Text, type TextValue } from "./texts.js";
export {
  HistoryDef,
  historyOf,
  type ChangedByKind,
  type HistoryChange,
  type HistoryColumns,
  type HistoryRow,
} from "./history.js";
export {
  Delete,
  Find,
  ReadRepository,
  Repository,
  TxFind,
  TxRepository,
  Update,
  type AggregateQuery,
  type ColumnKey,
  type GetOptions,
  type GroupKey,
  type LockStrength,
  type LockWait,
  type Page,
  type SumOf,
  type TxGetOptions,
} from "./db.js";
export type { SqlRow } from "./sql.js";
export {
  Agg,
  Alias,
  AliasCol,
  Analytics,
  LabelItem,
  QCond,
  QOrder,
  Query,
  Selected,
  type AsOf,
  type CondLike,
  type ItemValue,
  type JoinRefOf,
  type Label,
  type Queryable,
  type QueryEngine,
  type QueryPage,
  type RowOf,
  type SelectItem,
  ViewDecl,
  ViewQuery,
  ViewStart,
  type ViewItemFor,
  ModelDecl,
  ModelQuery,
  ModelStart,
  type ModelItemFor,
  LoadDecl,
  LoadQuery,
  LoadStart,
} from "./query.js";
export { LoadTicket, Snapshot, ticketPending, type LoadTicketState, type LoadTicketStatus, type Loaded } from "./olap.js";
export { AccessBuilder, AccessRule, Grant, Guard, MaskRule, Relation, RowsRel, WhenTest, type GrantLike, type Rel } from "./access.js";
export {
  EndpointDef,
  JobDef,
  RawDef,
  RoleDef,
  endpoint,
  job,
  raw,
  role,
  workspace,
  type AgentEngine,
  type AgentMode,
  type AgentOptions,
  type AgentTimeout,
  type Auth,
  type BypassScope,
  type ConnectionOptions,
  type OAuthOptions,
  type DefaultFor,
  type Dependency,
  type DependencyRead,
  type EndpointOptions,
  type Duration,
  type HttpMethod,
  type Idempotency,
  type JobOptions,
  type JobPayload,
  type JobPayloadType,
  type JobRetry,
  type PluginOptions,
  type RawOptions,
  type RoleOptions,
  type ScopeOptions,
  type Timeout,
} from "./declare.js";
export {
  DomainError,
  InvalidError,
  RpcError,
  conflict,
  domainError,
  forbidden,
  invalid,
  notFound,
  permanent,
  unauthenticated,
  unavailable,
  type DomainErrorKind,
  type ErrorClass,
  type ErrorDetails,
} from "./errors.js";
export {
  Caller,
  Ctx,
  JobCtx,
  TxCtx,
  type AgentActor,
  type AgentEvent,
  type AgentEvents,
  type AgentRun,
  type AgentRunOptions,
  type AgentRunStatus,
  type AgentSendOptions,
  type Agents,
  type AvailableAgent,
  type BodyFormat,
  type CallerActor,
  type CallerKind,
  type ConnectionAuth,
  type Enqueued,
  type EnqueueOptions,
  type JobInfo,
  type Jobs,
  type RunState,
  type Group,
  type Member,
  type PluginInfo,
  type RequestInfo,
  type RunChange,
  type RunChangeHandler,
  type TransactionOptions,
  type RoleLike,
} from "./ctx.js";
export {
  AccessIntrospection,
  mask,
  type AccessExplain,
  type AccessHolder,
  type AccessList,
  type AccessPerm,
  type AccessReason,
  type HolderKind,
  type ReasonKind,
  type WhoOptions,
} from "./introspect.js";
export {
  NotificationKind,
  Notifications,
  NotifyButton,
  NotifyKey,
  NotifyLink,
  notification,
  notify,
  type Ask,
  type Follow,
  type FollowReason,
  type Notice,
  type NotificationOptions,
  type NotificationTab,
  type NotifySource,
} from "./notify.js";
export {
  Lake,
  LakeTableDef,
  LakeWriter,
  LayerDef,
  RefreshPolicy,
  VisibilityToken,
  lakeTable,
  layer,
  type AppendOptions,
  type RefreshMode,
  type Visible,
  type WaitVisibleOptions,
  type LakeRow,
  type LakeTableOptions,
  type LayerOptions,
  type OnDuplicate,
  type WriteOptions,
  type Written,
  type RefreshOptions,
  type Refreshed,
  type LakeColumn,
  type LakeRows,
} from "./lake.js";
export {
  Workspace,
  type Invitation,
  type InvitationRequest,
  type InvitationsCreated,
  type WorkspaceCallOptions,
  type WorkspaceCallResult,
} from "./workspace.js";
export { DescribeErrors, formatError, type DescribeError, type Descriptor } from "./descriptor.js";
export { HttpRequest, HttpResponse, type Form, type HttpHeader, type TestHeaders, type TestRequestOptions } from "./http.js";
export { verifyHmac, type HmacAlg, type SigEncoding, type VerifyHmacOptions } from "./webhook.js";
export { type LogFields, type Logger, type LogLevel } from "./log.js";
export { Plugin, plugin } from "./plugin.js";
export { testCtx, type TestCaller, type TestCtxOptions, type TestRun } from "./testing.js";
export {
  MemoryFiles,
  type CreateOptions,
  type FileInfo,
  type FileStream,
  type FileWriter,
  type Files,
  type OpenOptions,
} from "./files.js";
export {
  ActionRef,
  AgentRunB,
  ConversationB,
  ChatB,
  Chain,
  ChartB,
  BoardB,
  CommandB,
  Cond,
  ConfirmB,
  EntryB,
  FollowKey,
  FormB,
  FormVals,
  HomeB,
  InputB,
  Invalidation,
  ItemB,
  ListB,
  MenuItemB,
  N,
  NavB,
  Node,
  OverlayDef,
  OverlayKey,
  ParamRef,
  Q,
  QueryDef,
  RecordHeaderB,
  RowForm,
  RowRef,
  RowViewB,
  ScreenBuilder,
  ScreenDef,
  ScreenKey,
  SearchB,
  StateRef,
  TabB,
  TableB,
  TextKey,
  TimelineB,
  TopicDecl,
  TopicDef,
  UiDoc,
  Val,
  VizB,
  TimeB,
  MapLayerB,
  WidgetBuilder,
  CardB,
  ComposerB,
  HeaderB,
  HeaderTabB,
  MentionsB,
  RecipientsB,
  PathOf,
  PickB,
  PostB,
  PostEntryB,
  ProcessB,
  SegB,
  StreamB,
  StripB,
  StripButtonB,
  Via,
  KanbanB,
  KanbanCardB,
  GroupB,
  GroupsFromB,
  GalleryB,
  FilesB,
  FileActionB,
  topic,
  ui,
  type ArgsOf,
  type FieldFormat,
  type LimitMode,
  type FilesView,
  type ComposerTool,
  type Elem,
  type RowPathLike,
  type FollowLike,
  type Gap,
  type InvalidationLike,
  type NoticeTone,
  type OverlayKind,
  type ScreenBuild,
  type Size,
  type Tone,
  type Tones,
  type TopicLike,
  type Txt,
  type UiOptions,
  type ValueLike,
  type VizAs,
  type VizCatalogue,
  type VizFamily,
  type TimeRead,
  type TimeControl,
  type TimeCompare,
  type TimeGrain,
  type MapLayerKind,
  type VizKind,
  type VizSource,
} from "./ui.js";
export { VIZ_KINDS } from "./viz-kinds.js";
export { remote, type Remote } from "./remote.js";
export { type ServeOptions } from "./serve.js";

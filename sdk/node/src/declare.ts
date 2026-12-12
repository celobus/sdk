// Declarations of identity and behavior: roles, endpoints, background jobs and the plugin's options. Names come from
// the keys these objects are registered under in `plugin({...})`, so a declaration carries no name of its own.
import { noted } from "./keys.js";
import type { Ctx, JobCtx, RoleLike, RunChangeHandler } from "./ctx.js";
import type { NotificationKind } from "./notify.js";
import type { EntityDef, EnumDef, Infer, IoType, IoValue, MessageDef, Shape, ViewDef } from "./schema.js";
import type { InvalidationLike, TopicLike, UiDoc } from "./ui.js";
import type { LakeTableDef, LayerDef } from "./lake.js";
import type { SettingsDef } from "./settings.js";
import type { I18nOptions } from "./i18n.js";
import type { HttpRequest, HttpResponse } from "./http.js";

export type DefaultFor = "none" | "member" | "admin";

export interface RoleOptions {
  title?: string;
  description?: string;
  /** Only explicit assignment: `workspace.admin` does not substitute for it. */
  strict?: boolean;
  /** Whom the role is given to by default when the plugin is installed. */
  defaultFor?: DefaultFor;
}

/** A role of the plugin; its name is its key in `plugin({ roles })`, in snake_case. */
export class RoleDef {
  readonly __role = true as const;
  constructor(readonly options: RoleOptions) {}
}

/** `export const manager = role({ title: 'Order manager', strict: true })`. */
export function role(options: RoleOptions = {}): RoleDef {
  return noted(new RoleDef(options), "role", options);
}

/** The platform's base roles, by their full names. */
export const workspace = {
  owner: "workspace.owner",
  admin: "workspace.admin",
  member: "workspace.member",
  guest: "workspace.guest",
} as const;

export type Auth = "user" | "service" | "any" | "public";
export type Idempotency = "off" | "optional" | "required";
/** Milliseconds, or a string: `'500ms'`, `'10s'`, `'2m'`. */
export type Timeout = number | `${number}ms` | `${number}s` | `${number}m`;

export interface EndpointOptions<I extends IoType, O extends IoType> {
  description?: string;
  /**
   * A message (`t.message(...)`), an entity, or inline fields (the message `<Name>Request`). A caller may send it as
   * JSON or as a form (urlencoded, or multipart's plain parts) whose fields the platform maps onto its top-level
   * fields by name; `ctx.bodyFormat` says which came.
   */
  input: I;
  /** A message, an entity (the handler returns a row), or inline fields (the message `<Name>Reply`). */
  output: O;
  /** Any of these roles (default: any member who passes the scopes). Checked by the platform, not the SDK. */
  roles?: readonly RoleLike[];
  /** All of these scopes; default `['write']`, or `['read']` when `readOnly`. */
  scopes?: readonly string[];
  readOnly?: boolean;
  /**
   * Default `user`. `public`: anyone may call it, without a token (`ctx.caller.kind` is then `anonymous`); a caller who
   * sends one is still checked and seen. A public endpoint declares no roles and no scopes, and no file fields in its
   * input.
   */
  auth?: Auth;
  /** Default `off`. */
  idempotency?: Idempotency;
  /** Default 30 s, at most 600 s. */
  timeout?: Timeout;
  /** Screens may call it: queries (when it is `readOnly`) and actions. Other endpoints stay out of reach of a UI. */
  ui?: boolean;
  /**
   * After a 2xx answer the platform invalidates these topics (every key: `ORDERS`; or the key taken from the response:
   * `ORDER.by(orderKey.f.id, order.f.id)`); open screens following them re-read.
   */
  invalidates?: readonly InvalidationLike[];
  handler(ctx: Ctx, input: IoValue<I>): Promise<IoValue<O>> | IoValue<O>;
}

/** An endpoint; its name is its key in `plugin({ endpoints })` in PascalCase (`placeOrder` → `PlaceOrder`). */
export class EndpointDef<I extends IoType = IoType, O extends IoType = IoType> {
  /** @internal The declaration this one was derived from (`.ui()` and the rest return new ones); UI references
   * resolve through it, so `ui.call(listOrders)` names the endpoint registered as `listOrders.ui()`. */
  readonly root: EndpointDef<any, any>;

  constructor(
    readonly options: EndpointOptions<I, O>,
    root?: EndpointDef<any, any>,
  ) {
    this.root = root ?? this;
  }

  private with(extra: Partial<EndpointOptions<I, O>>): EndpointDef<I, O> {
    return new EndpointDef({ ...this.options, ...extra }, this.root);
  }

  /** Screens may call it (see `EndpointOptions.ui`). */
  ui(): EndpointDef<I, O> {
    return this.with({ ui: true });
  }

  /** The endpoint only reads: its scope is `read`, and UI queries may call it. */
  readOnly(): EndpointDef<I, O> {
    return this.with({ readOnly: true });
  }

  /** After a 2xx answer the platform invalidates the topic (see `EndpointOptions.invalidates`). */
  invalidates(...topics: InvalidationLike[]): EndpointDef<I, O> {
    return this.with({ invalidates: [...(this.options.invalidates ?? []), ...topics] });
  }
}

export function endpoint<I extends IoType, O extends IoType>(options: EndpointOptions<I, O>): EndpointDef<I, O> {
  return noted(new EndpointDef(options), "endpoint", options);
}

/** A method a raw endpoint takes. */
export type HttpMethod = "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "OPTIONS";

export interface RawOptions {
  description?: string;
  /**
   * Default `user`. `public`: anyone may call it, without a token (`ctx.caller.kind` is then `anonymous`); a caller who
   * sends one is still checked and seen. A public endpoint declares no roles and no scopes.
   */
  auth?: Auth;
  /** Any of these roles (default: any member who passes the scopes); none on a public endpoint. */
  roles?: readonly RoleLike[];
  /** All of these scopes; default `['write']`, none on a public endpoint. */
  scopes?: readonly string[];
  /**
   * The methods it takes (default `['POST']`): any of `GET`, `HEAD`, `POST`, `PUT`, `PATCH`, `DELETE`, `OPTIONS`. Any
   * other method is refused with 405 before the handler runs. Declare `OPTIONS` to answer browsers' preflights yourself.
   */
  methods?: readonly HttpMethod[];
  /** Default 30 s, at most 600 s. */
  timeout?: Timeout;
  /**
   * Gets the request as it came (method, URL, headers, body bytes, the caller's address) and answers an
   * `HttpResponse`: any status 200 … 599, headers, a body. A thrown error answers as on a typed endpoint (its status,
   * a JSON error body).
   */
  handler(ctx: Ctx, req: HttpRequest): Promise<HttpResponse> | HttpResponse;
}

/**
 * A raw endpoint: its name is its key in `plugin({ raw })` in PascalCase (`paymentHook` → `PaymentHook`), at
 * `/w/<workspace>/p/<plugin>/<id>.v1.<Service>/<Name>` like a typed one.
 */
export class RawDef {
  readonly __raw = true as const;
  constructor(readonly options: RawOptions) {}
}

/**
 * `export const paymentHook = raw({ auth: 'public', methods: ['POST', 'GET'], async handler(ctx, req) { .. } })`,
 * listed in `plugin({ raw: { paymentHook } })`. A webhook verifies the sender's signature over `req.body`
 * (`verifyHmac`), stores the event once (`ctx.asSystem(reason)`: an anonymous caller writes nothing itself) and answers
 * fast; the work runs from the stored row.
 */
export function raw(options: RawOptions): RawDef {
  return noted(new RawDef(options), "raw", options);
}

/**
 * @internal The name each endpoint has in its plugin's descriptor and its request message (an inline input's
 * generated one), set when the plugin is described: what an ask's button sends.
 */
export const describedEndpoints = new WeakMap<EndpointDef<any, any>, { name: string; input: MessageDef<any> | EntityDef<any> }>();

/** Milliseconds, or a string: `'500ms'`, `'10s'`, `'2m'`, `'1h'`. */
export type Duration = number | `${number}ms` | `${number}s` | `${number}m` | `${number}h`;

/** @internal Milliseconds of a duration, or `undefined` when it cannot be read. */
export function durationMs(d: unknown): number | undefined {
  if (typeof d === "number") return Number.isFinite(d) ? d : undefined;
  const m = typeof d === "string" ? /^(\d+(?:\.\d+)?)(ms|s|m|h)$/.exec(d) : null;
  return m ? Number(m[1]) * { ms: 1, s: 1000, m: 60_000, h: 3_600_000 }[m[2] as "ms" | "s" | "m" | "h"] : undefined;
}

/** A job's payload: a message (`t.message(...)`) or inline fields (the message named as the job, in PascalCase). */
export type JobPayloadType = MessageDef<any> | Shape;
/** The value of a job's payload in its handler and in `ctx.jobs.enqueue`. */
export type JobPayload<P> = P extends MessageDef<infer S> ? Infer<S> : P extends Shape ? Infer<P> : never;

/**
 * How a job's failed attempts are retried: `retries` attempts after the first (at most 20), the first `delay` after
 * the failure (at most an hour), then the same delay (`fixed`) or doubling (`exponential`, each ±20 %, at most an
 * hour). Unset members: 3 retries, 30 s, exponential. `{ retries: 0 }`: one attempt only.
 */
export interface JobRetry {
  retries?: number;
  delay?: Duration;
  backoff?: "fixed" | "exponential";
}

export interface JobOptions<P extends JobPayloadType> {
  /** The payload message, or inline fields (`{ olderThanDays: t.int() }`: the message `RemindUnpaid` of `remindUnpaid`). */
  payload: P;
  /** What the job does, for the workspace's list of jobs: plain text or a key of the UI's text catalog. */
  description?: string;
  /**
   * A schedule: five fields in UTC, `minute hour day-of-month month day-of-week` (`'0 9 * * 1-5'`: weekdays at 09:00
   * UTC). Each occurrence starts a run with the payload's defaults; an occurrence that comes due while the previous
   * scheduled run is still pending or running is not started. Unset: the job runs only when enqueued.
   */
  cron?: string;
  /** `'system'`: its runs run as the plugin's system principal, whoever enqueued them. Unset: as the enqueuer. */
  as?: "system";
  /**
   * Who may enqueue it besides the plugin's code with no caller: a caller holding one of these roles, a role of this
   * plugin or a workspace role (`workspace.member`; at most 32, each once). Anyone else is refused with `missing_role`,
   * and so is everyone when it has no roles. Its runs run as the caller who enqueued them (as the system with
   * `as: 'system'`); a scheduled run always runs as the system. The workspace's "run now" follows the same rule for the
   * person who starts it.
   */
  roles?: readonly RoleLike[];
  /** Unset: 3 retries, 30 s apart, backing off exponentially. */
  retry?: JobRetry;
  /** How long an attempt may run, 1 s to 1 h (default 5 minutes); past it `ctx.signal` aborts and the attempt fails as `timeout`. */
  timeout?: Duration;
  /** How many runs of the job run at once in the workspace, 1 to 64 (default 1). */
  concurrency?: number;
  /** The job's name instead of its key in snake_case: snake_case, at most 32 characters. */
  name?: string;
  /**
   * The run: `ctx.job` says which (run id, attempt), `ctx.signal` aborts when it must stop. Resolving ends the attempt
   * as done; throwing fails it, and the run is retried unless the error is permanent (`permanent(..)`, an error marked
   * `.asPermanent()`, a refusal the platform classes permanent (`errorClass`: `lake_duplicate_key`, the size limits,
   * ..), or `invalid`, `not_found`, `permission_denied`, `payload_invalid`). Its lake appends have a default write key
   * (`JobCtx`).
   */
  handler(ctx: JobCtx, payload: JobPayload<P>): Promise<void> | void;
}

/**
 * A background job; its name is its key in `plugin({ jobs })` in snake_case (`remindUnpaid` → `remind_unpaid`), and
 * `ctx.jobs.enqueue(remindUnpaid, {..})` starts a run of it.
 */
export class JobDef<P extends JobPayloadType = JobPayloadType> {
  readonly __job = true as const;
  constructor(readonly options: JobOptions<P>) {}
}

/**
 * `export const remindUnpaid = job({ payload: { olderThanDays: t.int() }, cron: '0 9 * * 1-5', as: 'system',
 * roles: [workspace.admin], async handler(ctx, p) { .. } })`, listed in `plugin({ jobs: { remindUnpaid } })`.
 */
export function job<P extends JobPayloadType>(options: JobOptions<P>): JobDef<P> {
  return noted(new JobDef(options), "job", options);
}

export interface ScopeOptions {
  /** Consent text. */
  title?: string;
  description?: string;
  sensitive?: boolean;
}

export interface Dependency {
  plugin: string;
  /** The endpoints this plugin calls (`['GetCustomer']`); the platform refuses others. */
  calls?: readonly string[];
  /**
   * The dependency's exported entities this plugin reads (`ctx.query`), with the fields it reads and their types,
   * as `celobus plugin add` generates them; the platform refuses other reads.
   */
  reads?: readonly DependencyRead[];
}

/** One entity of a dependency this plugin reads: its name there and the fields read, each with its descriptor type. */
export interface DependencyRead {
  entity: string;
  fields: readonly { name: string; type: string }[];
}

/** The coding-agent CLI that runs an agent. */
export type AgentEngine = "claude" | "codex" | "pi";

/** How long an agent's run may take: `'90s'`, `'15m'`, `'2h'`. */
export type AgentTimeout = `${number}s` | `${number}m` | `${number}h`;

/**
 * How a run of an agent acts. `service`: as the agent's own account, with its declared roles, whoever asked.
 * `delegated`: for one person at a time, the speaker: whoever wrote the turn it serves (`AgentRun.speaker`). Each turn
 * serves the inputs of one person, in the order they came, and the speaker changes only between turns. Every call acts
 * as the speaker with all their roles (`ctx.caller.kind` is `delegated`, `ctx.caller.actors` the agents it came
 * through); a speaker who left the workspace has that call refused (403 `speaker_left`), and a call of a turn that has
 * ended is 409 `turn_ended`. A run started from it acts for the same person. What it writes is the person's, made via
 * the agent. In both modes the agent's `scopes` narrow what its runs may do: a call carries only the scopes both the
 * agent and whoever wrote into the turn hold.
 */
export type AgentMode = "service" | "delegated";

/**
 * An agent of the plugin: a service account with the roles it holds, and how its runs are made. Its system
 * prompt, its skills and its extra MCP servers are files of the plugin: `agents/<name>/soul.md`,
 * `agents/<name>/skills/<skill>/SKILL.md`, `agents/<name>/mcp.json`.
 */
export interface AgentOptions {
  roles?: readonly RoleLike[];
  /**
   * The workspace permissions the agent asks for (`['plugins.install']`): with one, the agent does the workspace
   * operations that take it as a workspace admin would. Whoever installs the plugin sees the list.
   */
  workspace?: readonly string[];
  /**
   * The `llm` connection its runs use: a connection of this plugin by its key (`research`), or `<dependency>.<name>`
   * (`ai.anthropic`). An owner or admin may choose another one of the plugin or its dependencies in the agent's
   * settings. Whoever installs the plugin sees it.
   */
  connection?: string;
  /**
   * The agent has an SSH key of its own (ed25519, one per workspace), in `~/.ssh` of its runs: its public key is shown
   * in the workspace's settings, to add to the agent's account at GitHub or GitLab.
   */
  sshKey?: boolean;
  /**
   * The agent's service account asks for base role admin instead of member: it does whatever a workspace admin does,
   * not only the operations of its `workspace` permissions. Only an owner installs or upgrades to a version that asks
   * for it, and whoever installs the plugin sees it; an owner may still change the account's role. Never owner.
   */
  admin?: boolean;
  /**
   * Who may start the agent and write to its runs, on every path (the web client, the CLI, `ctx.agents`, A2A, another
   * agent bringing it into its group or writing to it): a role of this plugin or a workspace role
   * (`workspace.member`; at most 32, each once). Without any, nobody may (the plugin's own code with no caller still
   * may). Owners and admins are not exempt: name `workspace.admin` to let them in. The pickers show a person only the
   * agents they may start.
   */
  callers?: readonly RoleLike[];
  /**
   * How its runs may act (`['service', 'delegated']`): `service` (as the agent's own account, with its roles),
   * `delegated` (for the person who wrote the turn it serves, with that person's roles), or both. Without any:
   * `service` only. A run started by a person over the web client, the CLI or A2A of an agent that declares both acts
   * in `delegated` mode; only the plugin's code starts one in `service` mode (`AgentRunOptions.mode`). An agent that
   * declares `delegated` declares its `scopes`, calls the workspace only from its own live runs, and does workspace
   * operations only through its plugin's code (`ctx.workspace`). Whoever installs the plugin sees how the agent acts.
   */
  modes?: readonly AgentMode[];
  /**
   * The scopes that narrow what its runs may do, in both modes (`['read', 'propose', 'crm:read']`): a scope of this
   * plugin by its name, or a dependency's as `<dependency>:<scope>`. A call of its run carries only those of them
   * whoever wrote into the turn holds too (a person holds every scope); an endpoint, an access rule or a dependency's
   * endpoint that needs a scope the run lacks refuses it (403 `missing_scope`). A scope never grants anything by
   * itself. Without any: no narrowing beyond what the agent's account reaches (`service` only). At most 32, each once.
   * Whoever installs the plugin sees them.
   */
  scopes?: readonly string[];
  /**
   * The scopes of this plugin, by their names, a caller must carry to start the agent or write to its runs (403
   * `missing_scope` otherwise; a person carries every scope, another agent's run its own scopes). Without any: none.
   */
  callScopes?: readonly string[];
  /** The agent's display name. */
  title?: string;
  /** What the agent is for, in a sentence. */
  description?: string;
  /**
   * The agent's own glyph, a lucide icon's name (`rocket`, `git-pull-request`): the client draws it over its engine's
   * mark wherever the agent is shown, so two agents on one engine are told apart.
   */
  icon?: string;
  /**
   * The engine of its runs, unless whoever starts one names another (default: the one its connection's protocol picks:
   * Claude Code for `anthropic`, Codex for `openai_responses`, Pi for `openai_chat`).
   */
  engine?: AgentEngine;
  /**
   * The model of its runs when its connection lists it, unless whoever starts a run or the workspace's settings name
   * another (default: the connection's default model).
   */
  model?: string;
  /** Its runs are sessions: they wait for follow-up messages after every turn. */
  session?: boolean;
  /** The longest a run takes, from a minute to six hours (default: 30 minutes). */
  timeout?: AgentTimeout;
  /** The shared skills of the plugin (`skills/<name>/`) the agent has besides its own. */
  skills?: readonly string[];
  /**
   * A topic of the plugin (one of `plugin({ topics })`) the platform invalidates, for every key, whenever a run of the
   * agent changes: its status, a new event, the text being written. Screens that follow it re-read the run through
   * the plugin's endpoints (`ctx.agents.get`, `ctx.agents.events`).
   */
  topic?: TopicLike;
}

/**
 * A connection the plugin declares: installing the plugin creates it, not set up, in the
 * workspace, and an owner or admin fills it in. `llm`: a language model provider for agents; `stt`: speech recognition
 * for dictation; `maps`: a basemap provider for the plugin's maps (`ui.viz.geo.map().connection(..)`; not set up, it
 * draws OpenStreetMap); `api`: an outside API the plugin's code (`ctx.connection(name)`) and its agents call, used by
 * the holders of its `roles`.
 *
 * ```ts
 * connections: {
 *   github: {
 *     kind: "api", title: "GitHub", baseUrl: "https://api.github.com",
 *     oauth: { grant: "device_code", scopes: ["repo"] },
 *     roles: [release, workspace.admin],
 *   },
 * }
 * ```
 */
export interface ConnectionOptions {
  kind: "llm" | "stt" | "maps" | "api";
  /** Its display name (at most 80 characters). */
  title?: string;
  /** What it is for, in a sentence (at most 500 characters). */
  description?: string;
  /**
   * `api`: the API's URL (`https://api.github.com`), when the plugin knows it: an http(s) URL without a query. An owner
   * or admin may change it; `ctx.connection(name)` gives the one in effect.
   */
  baseUrl?: string;
  /**
   * `api`: the API signs in with OAuth 2.0: what the plugin's calls need, the grant, the scopes and the audience,
   * defaults an owner or admin may change. The provider (where it is: a discovery URL, an issuer or the endpoints) and
   * the client (its id and secret) are set up by the workspace's owner or admin; the platform signs in, keeps the
   * tokens and refreshes them.
   */
  oauth?: OAuthOptions;
  /**
   * `api` (required): who may read its credentials, a role of this plugin or a workspace role (`workspace.admin`; at
   * most 32, each once). `ctx.connection(name)` answers a caller holding one of them (code with no caller always) and
   * refuses anyone else with `missing_role`; an agent reaches it when its own roles include one. Only a new version of
   * the plugin changes the list; whoever installs it sees the list. Other kinds take no roles: the platform itself uses
   * them.
   */
  roles?: readonly RoleLike[];
}

/**
 * The OAuth 2.0 an `api` connection signs in with: what the plugin's calls need. The provider itself is set up by the
 * workspace's owner or admin on the connection.
 */
export interface OAuthOptions {
  /**
   * `authorization_code`: a person signs in in the browser; `device_code`: a person signs in on another device with a
   * short code; `client_credentials`: no person, the workspace's client gets its own tokens.
   */
  grant: "authorization_code" | "device_code" | "client_credentials";
  /** The scopes asked for, each once (at most 32). */
  scopes?: readonly string[];
  /** The `audience` sent with the token requests, for providers that take one. */
  audience?: string;
}

/**
 * What a system context (`ctx.asSystem(reason)`) may do on an entity: the scope of `authz:bypass`
 * (`capabilities: { 'authz:bypass': { reason, on: [{ entity: note, ops: ['read'] }] } }`).
 */
export interface BypassScope {
  entity: EntityDef<any>;
  ops: readonly ("read" | "create" | "update" | "delete")[];
}

export interface PluginOptions {
  /** `^[a-z][a-z0-9]{1,15}$`, not reserved. */
  id: string;
  /** Semver; by default the `version` of the plugin's package.json. */
  version?: string;
  /** Default: the id, humanized. */
  title?: string;
  description?: string;
  roles?: Record<string, RoleDef>;
  /** Extra scopes and the titles of `read` and `write` (implicit). */
  scopes?: Record<string, ScopeOptions>;
  /**
   * `{ 'push:send': 'Reminds clerks of their unpaid orders.' }`: a reason for each. `on`: the scope of `authz:bypass`
   * (`BypassScope`). `agents`: the agents of other plugins the plugin's code starts and messages (`ctx.agents.run`,
   * `send`), the scope of `agents:call` (`{ 'agents:call': { reason, agents: ['crm.helper', 'billing.clerk'] } }`):
   * `'*'`, alone, for every agent of every installed plugin, or `'<plugin>.<name>'` of each agent, once, at most 32.
   * The person who installs the plugin reviews them. Its own agents need no entry; a start of, or a message to,
   * another plugin's agent not named is refused with 403 `capability_missing`, and `ctx.agents.available()` lists, of
   * other plugins' agents, only these.
   */
  capabilities?: Record<string, string | { reason: string; on?: readonly BypassScope[]; agents?: readonly string[] }>;
  /** Directory data beyond names: `['members.email']`. */
  permissions?: readonly string[];
  /**
   * The plugin's agents by name (`assistant: { roles: [manager], engine: 'claude' }`); a camelCase key is the
   * snake_case name (`orderHelper` is `order_helper`).
   */
  agents?: Record<string, AgentOptions>;
  /** The plugin's connections by name (`anthropic: { kind: 'llm', title: 'Shared Anthropic' }`); a camelCase key is the snake_case name. */
  connections?: Record<string, ConnectionOptions>;
  /**
   * The `api` connections of its dependencies the plugin's code reads with `ctx.connection("<dependency>.<name>")`
   * (`['jira.cloud']`); its own it reads without an entry. Whoever installs the plugin sees the list.
   */
  usesConnections?: readonly string[];
  /**
   * The workspace operations the plugin's code does as its callers with `ctx.workspace` (`['groups_add_member',
   * 'invitations_create']`): operations on the workspace's members, invitations, groups or
   * access (`invitations_create`, `invitations_revoke`,
   * `groups_create`, `groups_rename`, `groups_delete`, `groups_add_member`, `groups_remove_member`, `access_grant`,
   * `access_revoke`, …). One not listed is refused (403 `forbidden`). Whoever installs the plugin sees the list.
   */
  workspaceOperations?: readonly string[];
  dependencies?: readonly (string | Dependency)[];
  entities?: Record<string, EntityDef<any>>;
  /**
   * The plugin's analytic views by key (`views: { sales, salesByMonth }`, each `view({..})`); a camelCase key is the
   * snake_case name (`sales_by_month`), its row message the PascalCase one (`SalesByMonth`).
   */
  views?: Record<string, ViewDef<any>>;
  /**
   * The layers of the plugin's part of the Data Lakehouse by key (`layers: { raw, core }`, each `layer({..})`); a camelCase
   * key is the snake_case name.
   */
  layers?: Record<string, LayerDef>;
  /**
   * The plugin's lake tables by key (`lakeTables: { stockFile, stock }`, each `lakeTable({ layer, columns, .. })`); a
   * camelCase key is the snake_case name unless the table names itself.
   */
  lakeTables?: Record<string, LakeTableDef<any, false>>;
  /** Other plugins' exported lake tables this plugin reads (`lakeTable({ plugin: 'retail', name: 'stock', columns })`). */
  lakeDependencies?: readonly LakeTableDef<any, true>[];
  /**
   * Other plugins' entities whose exported histories this plugin reads (`ctx.lake().history(e)`; the entity as
   * declared with its owner and name, `entity({ plugin: 'helpdesk', name: 'ticket', columns })`). In the descriptor each is
   * named in its dependency's `lake`, after the lake tables of `lakeDependencies`.
   */
  historyDependencies?: readonly EntityDef<any, true>[];
  endpoints?: Record<string, EndpointDef<any, any>>;
  /**
   * The plugin's raw endpoints by key (`raw: { paymentHook }`, each `raw({..})`): handlers of the HTTP request as it
   * came, named in PascalCase like the endpoints (`PaymentHook`); a name is either a typed endpoint's or a raw one's.
   */
  raw?: Record<string, RawDef>;
  /**
   * The kinds of notification the plugin sends (`notification('mention', {..})`, `ctx.notifications`); they need the
   * capability `push:send`.
   */
  notifications?: readonly NotificationKind[];
  /**
   * The plugin's background jobs by key (`jobs: { remindUnpaid }`); a camelCase key is the snake_case name
   * (`remind_unpaid`).
   */
  jobs?: Record<string, JobDef<any>>;
  /** How many runs of its jobs one process runs at once, apart from its requests: 1 to 64 (default 16). */
  jobSlots?: number;
  /** Messages no endpoint or entity uses (they follow the others in the descriptor). */
  messages?: readonly MessageDef<any>[];
  /** Enums no message uses. */
  enums?: readonly EnumDef<any>[];
  /** Topics screens follow and endpoints invalidate (`[ORDERS.roles([clerk]), ORDER.authorize(getOrder)]`). */
  topics?: readonly TopicLike[] | Record<string, TopicLike>;
  /** The plugin's UI: `ui.define({ nav, screens, commands, ... })`. */
  ui?: UiDoc;
  /**
   * The run-change hook (or `plugin({..}).onRunChange(handler)`): the platform
   * calls it when a run the plugin sees changes. The descriptor then says `runs: {on_change: true}`.
   */
  onRunChange?: RunChangeHandler;
  /**
   * The plugin's settings: what an owner or an admin of the workspace sets for it, one message of kind `settings` read
   * with `ctx.settings(schema)`: `settings: settingsDef(chatSettings, { onChange })`. The descriptor then says
   * `settings: {message, on_change, form}`.
   */
  settings?: SettingsDef<any>;
  /**
   * The plugin's locales: `i18n: { defaultLocale: 'en', locales: ['en', 'es'] }`. The text written in code
   * (`ui.text(key, en)`) is English; each other locale's texts are read from `locales/<tag>.yaml` in the plugin's
   * package root when the plugin describes itself, and go into the descriptor's `ui.texts[<tag>]`; serving reads them
   * again, for `ctx.text` (`celobus plugin build` puts `locales/` in the package). A file maps keys to
   * texts, nested (`orders:` then `  title: Pedidos`, the key `orders.title`), flat (`orders.title: Pedidos`) or both;
   * a key a file gives twice, or that `ui.define({ texts })` also gives for that locale, is a definition error. The
   * package root is the directory of the nearest `package.json` above the program being run (`node dist/main.js`),
   * whatever the working directory.
   */
  i18n?: I18nOptions;
}

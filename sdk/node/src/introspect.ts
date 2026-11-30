// Access introspection (`ctx.access`): who holds a permission on one row of the plugin's own entity, and why; and
// whether one member does. The answer is exactly the people the entity's access rules admit: the members who read the
// row (or change it, or act on it) themselves, people and service accounts alike, an agent's account named as one.
//
//   const who = await ctx.access.who(project, id, "read");
//   for (const p of who.people) console.log(p.name, p.reasons.map((r) => r.text).join("; "));
//   // a mention directory: the readers whose name contains "ann", at most 20
//   const some = await ctx.access.who(project, id, "read", { search: "ann", limit: 20 });
//   // who reads a masked field
//   const paid = await ctx.access.who(project, id, mask("salary"));
//   // why one member may (or may not) edit it
//   const why = await ctx.access.explain(project, id, "update", userId);
import { checkCall } from "./keys.js";
import { internal, invalid } from "./errors.js";
import { snake } from "./names.js";
import { ViewDef, entityNames, foreignPlugin, type EntityDef } from "./schema.js";
import type { SyscallResult } from "./ctx.js";

/**
 * What access introspection asks about: an operation (`"read"`, `"update"`, `"delete"`), an action the entity
 * declares (`a.permit("edit", ..)`: `"edit"`), or who reads a masked field (`mask("salary")`: `"mask:salary"`).
 * `"create"` is no permission on a row (400 `invalid`).
 */
export type AccessPerm = "read" | "update" | "delete" | (string & {});

/**
 * Who reads the masked `field` of a row (`ctx.access.who(e, id, mask("salary"))`): who reads the row and holds
 * one of the mask's roles (a field without a mask: who reads the row). The field as the entity's columns name it
 * (`ownerId` or `owner_id`).
 */
export function mask(field: string): AccessPerm {
  return `mask:${snake(field)}`;
}

/** The options of `ctx.access.who`: a search over names and how many people to list. */
export interface WhoOptions {
  /** Only the people whose name contains this (case-insensitive). */
  search?: string;
  /** At most this many people (default 100, at most 500); `total` still counts them all. */
  limit?: number;
}

/**
 * What a reason is: `everyone` (every member, or everyone), `role` (a role of the plugin or of the workspace),
 * `relation` (a relation of the row names them, or a group of theirs), `via` (through a row the row refers to),
 * `holds` (through an action's grant), `admin` (a workspace admin, standing in for a role that is not strict).
 */
export type ReasonKind = "everyone" | "role" | "relation" | "via" | "holds" | "admin";

/** One reason a member holds a permission (or, in `AccessExplain` of one who does not, a grant they fail). */
export interface AccessReason {
  /** For a person to read: `role crm.owner`, `leader_id → employee.oversee → supervisor`. */
  text: string;
  kind: ReasonKind;
  /** Through a `via`: each hop (`leader_id → employee.oversee`), then the reason on the last row; empty otherwise. */
  path: string[];
}

/** What kind of account a holder is: a person, a service account, or the account of a plugin's agent. */
export type HolderKind = "person" | "service" | "agent";

/** A member who holds the permission, with why. */
export interface AccessHolder {
  /** The member's user id (as `ctx.caller.userId` and `ctx.members` name it). */
  user: string;
  /** The member's display name. */
  name: string;
  kind: HolderKind;
  /** `<plugin>.<agent>` for an agent's account; absent otherwise. */
  agent?: string;
  reasons: AccessReason[];
}

/** Who holds a permission: at most the limit, sorted by name, of `total`. */
export interface AccessList {
  people: AccessHolder[];
  /** How many hold it (of those the search keeps). */
  total: number;
  /** More hold it than `people` lists. */
  truncated: boolean;
}

/** Whether one member holds a permission: why, or which grants they fail. */
export interface AccessExplain {
  allowed: boolean;
  /** Allowed: the reasons they hold it; else the grants they fail. */
  reasons: AccessReason[];
}

/** @internal `AccessReason` as the platform sends it (enums by name). */
interface WireReason {
  text: string;
  kind: string;
  path?: string[];
}

/** @internal `AccessHolder` as the platform sends it. */
interface WireHolder {
  userId: string;
  name: string;
  kind: string;
  agent: string;
  reasons?: WireReason[];
}

/** @internal What the platform answers an access introspection call with. */
export interface AccessResult {
  accessList?: { people?: WireHolder[]; total: number; truncated: boolean } | null;
  accessExplanation?: { allowed: boolean; reasons?: WireReason[] } | null;
}

/** @internal What access introspection needs of a context. */
export interface AccessLink {
  syscall(call: Record<string, unknown>): Promise<SyscallResult>;
  requestId: string;
  asSystem: string;
}

const REASON_KINDS: Record<string, ReasonKind> = {
  EVERYONE: "everyone",
  ROLE: "role",
  RELATION: "relation",
  VIA: "via",
  HOLDS: "holds",
  ADMIN: "admin",
};

const HOLDER_KINDS: Record<string, HolderKind> = { PERSON: "person", SERVICE: "service", AGENT: "agent" };

function reasonOf(r: WireReason): AccessReason {
  return { text: r.text ?? "", kind: REASON_KINDS[r.kind] ?? "everyone", path: [...(r.path ?? [])] };
}

/** @internal The platform's answer to a `who`, as the plugin reads it. */
export function accessListOf(l: NonNullable<AccessResult["accessList"]>): AccessList {
  return {
    people: (l.people ?? []).map((h) => ({
      user: h.userId,
      name: h.name ?? "",
      kind: HOLDER_KINDS[h.kind] ?? "person",
      ...(h.agent ? { agent: h.agent } : {}),
      reasons: (h.reasons ?? []).map(reasonOf),
    })),
    total: Number(l.total ?? 0),
    truncated: !!l.truncated,
  };
}

/** @internal The platform's answer to an `explain`, as the plugin reads it. */
export function accessExplainOf(x: NonNullable<AccessResult["accessExplanation"]>): AccessExplain {
  return { allowed: !!x.allowed, reasons: (x.reasons ?? []).map(reasonOf) };
}

/** The name of one of the plugin's own entities; a dependency's entity or a view is refused (400 `invalid`). */
function ownEntity(entity: EntityDef<any>, call: string): string {
  if ((entity as unknown) instanceof ViewDef) throw invalid(`${call}: access introspection is of the plugin's own entities, not a view`);
  const provider = foreignPlugin(entity);
  if (provider) {
    throw invalid(`${call}: access introspection is of the plugin's own entities, not ${provider}.${entity.options.name}`);
  }
  const name = entityNames.get(entity) ?? entity.options.name;
  if (!name) throw internal(new Error(`${call}: the entity is not in plugin({ entities })`));
  return name;
}

/**
 * Access introspection of the plugin's own entities (`ctx.access`): who holds a permission on a row, and why
 * (`who`), and whether one member does (`explain`).
 *
 * Who may ask: a caller who holds the same permission on the row (anyone else gets 404, as a read of a hidden row
 * does), a workspace admin about any row, and the system context (`ctx.asSystem(..)`, within the plugin's
 * `authz:bypass` scope of the entity's `read`, recorded in the audit) about any row. Code with no caller and no system
 * context holds nothing. It sees committed rows only (never part of a transaction): ask about a row a transaction
 * creates after it commits. Errors: 400 `invalid` (an unknown action or field, `"create"`, a dependency's entity), 404
 * `not_found` (no such row, a deleted one, or one the caller does not hold the permission on), 403
 * `capability_missing`, 503 `unavailable`.
 */
export class AccessIntrospection {
  /** @internal */
  constructor(private readonly link: AccessLink) {}

  /**
   * Every active member who holds `perm` on the row `id` of `entity`, sorted by name (at most 100, or
   * `options.limit` up to 500), with why; `options.search` keeps the people whose name contains it.
   */
  async who(entity: EntityDef<any>, id: string, perm: AccessPerm, options: WhoOptions = {}): Promise<AccessList> {
    checkCall("ctx.access.who()", options);
    const name = ownEntity(entity, "ctx.access.who()");
    const r = (await this.link.syscall({
      accessWho: {
        requestId: this.link.requestId,
        entity: name,
        id: String(id),
        perm,
        search: options.search ?? "",
        limit: options.limit ?? 0,
        asSystem: this.link.asSystem,
      },
    })) as SyscallResult & AccessResult;
    if (!r.accessList) throw internal(new Error("the platform answered access.who with something else"));
    return accessListOf(r.accessList);
  }

  /**
   * Whether the member `userId` holds `perm` on the row `id` of `entity`: the reasons they hold it, or the grants
   * they fail. A user who is no active member holds nothing.
   */
  async explain(entity: EntityDef<any>, id: string, perm: AccessPerm, userId: string): Promise<AccessExplain> {
    const name = ownEntity(entity, "ctx.access.explain()");
    const r = (await this.link.syscall({
      accessWhy: { requestId: this.link.requestId, entity: name, id: String(id), perm, userId, asSystem: this.link.asSystem },
    })) as SyscallResult & AccessResult;
    if (!r.accessExplanation) throw internal(new Error("the platform answered access.explain with something else"));
    return accessExplainOf(r.accessExplanation);
  }
}

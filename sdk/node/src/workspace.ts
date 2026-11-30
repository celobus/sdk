// Workspace operations as the caller (`ctx.workspace`): invitations, groups, role grants, and any other operation of
// the workspace API by its name, done as the caller of the request, never as the plugin.
//
//   plugin({ workspaceOperations: ['groups_create', 'groups_add_member'], .. })
//   const group = await ctx.workspace.groups.create('Night shift');
//   await ctx.workspace.groups.addMember(group.id, userId);
//
// Each operation must be declared in `plugin({ workspaceOperations })` (403 `forbidden` otherwise; whoever installs the
// plugin sees the list). It is done with the caller's workspace permissions, and the workspace's audit log names the
// caller, the plugin and, from an agent's run, the chain of agents it came through; in a call of a delegated run it is
// done for the person the run acts for (the speaker), by their permissions: the agent's own add nothing. Without a caller (a job, a schedule, `ctx.asSystem(..)`) it is 403 `forbidden`. A refusal of the operation
// itself throws an `RpcError` with its status and code (`taken`, `seat_limit`, ...); 503 `unavailable` means the
// outcome is unknown: call again with the same idempotency key.
import { RpcError, internal, unavailable } from "./errors.js";
import { stringify } from "./codec.js";
import { checkCall } from "./keys.js";

/** @internal What `ctx.workspace` needs of its context. */
export interface WorkspaceLink {
  /** Sends a syscall; rejects with the error a handler sees. */
  syscall(call: Record<string, unknown>): Promise<{ workspaceCall?: { status: number; bodyJson: string } | null }>;
  requestId: string;
  /** The reason of a system context ("": the caller's). */
  asSystem: string;
  /** A role as its full name (`<plugin>.<role>`); `undefined`: not a role of the plugin. */
  roleName(role: unknown): string | undefined;
}

/** What `ctx.workspace.call` answers: the operation's HTTP status (2xx) and its answer, parsed JSON. */
export interface WorkspaceCallResult<T = unknown> {
  status: number;
  body: T;
}

export interface WorkspaceCallOptions {
  /**
   * A repeated key answers the first call's result for 24 hours. Default: the request and the call's place in it, so
   * a retried request does the same operations once.
   */
  idempotencyKey?: string;
}

/** People to invite (`ctx.workspace.invitations.create`). */
export interface InvitationRequest {
  /** 1 to 20 email addresses. */
  emails: readonly string[];
  /** The base role they get: `member` or `admin` (only an owner invites admins). */
  role: "member" | "admin";
  /** Plugin roles they get on accepting: role objects of this plugin, or full names (`crm.manager`). */
  grants?: readonly (string | { readonly __role: true })[];
  /** The ids of the groups they join on accepting. */
  groups?: readonly string[];
}

/** One invitation made (`InvitationsCreated.invited`). */
export interface Invitation {
  id: string;
  email: string;
  role: string;
  /** When it expires (30 days from now), RFC 3339. */
  expiresAt: string;
}

/** What `invitations.create` answers: the invitations made, and the addresses skipped with why. */
export interface InvitationsCreated {
  invited: Invitation[];
  /** `reason`: `invalid` (not an address), `member` (a member already), `invited` (invited already). */
  skipped: { email: string; reason: string }[];
}

/**
 * The workspace operations of the request's caller (`ctx.workspace`): typed methods for invitations, groups and role
 * grants, and `call` for any operation by its name. Every operation must be in `plugin({ workspaceOperations })`.
 */
export class Workspace {
  /** Invitations to the workspace (`invitations_create`, `invitations_revoke`). */
  readonly invitations: {
    /** Invites people by email; each invitation is mailed, reserves a seat and expires after 30 days. */
    create(request: InvitationRequest): Promise<InvitationsCreated>;
    /** Revokes a pending invitation by its id. */
    revoke(invitation: string): Promise<void>;
  };
  /**
   * The workspace's groups (`groups_create`, `groups_rename`, `groups_delete`, `groups_add_member`,
   * `groups_remove_member`).
   */
  readonly groups: {
    /** Creates an empty group (1 to 80 characters, unique in the workspace: 409 `taken` otherwise). */
    create(name: string): Promise<{ id: string; name: string }>;
    /** Gives a group a new name; its members and the roles granted to it stay. */
    rename(group: string, name: string): Promise<void>;
    /** Deletes a group and the roles granted to it. */
    delete(group: string): Promise<void>;
    /** Puts an active member into a group; one already in it changes nothing. */
    addMember(group: string, user: string): Promise<void>;
    /** Takes a member out of a group; they stay a member of the workspace. */
    removeMember(group: string, user: string): Promise<void>;
  };
  /** Role grants to members (`access_grant`, `access_revoke`). */
  readonly access: {
    /**
     * Grants a plugin role to a member: a role object of this plugin, its short name (`clerk`) or a full name
     * (`crm.manager`); `workspace.*` roles are not granted so. Granting what is granted changes nothing.
     */
    grant(user: string, role: string | { readonly __role: true }): Promise<void>;
    /** Removes the member's grant of the role (they keep it when a group or a default gives it too). */
    revoke(user: string, role: string | { readonly __role: true }): Promise<void>;
  };

  constructor(private readonly link: WorkspaceLink) {
    const role = (r: string | { readonly __role: true }): string => {
      const name = link.roleName(r);
      if (name === undefined) throw internal(new Error("ctx.workspace: the role is not in plugin({ roles })"));
      return name;
    };
    this.invitations = {
      create: async (request) => {
        const input: Record<string, unknown> = { emails: [...request.emails], role: request.role };
        if (request.grants?.length) input.grants = request.grants.map(role);
        if (request.groups?.length) input.groups = [...request.groups];
        const { body } = await this.call<{ invited?: Record<string, unknown>[]; skipped?: { email: string; reason: string }[] }>(
          "invitations_create",
          input,
        );
        return {
          invited: (body?.invited ?? []).map((i) => ({
            id: String(i.id ?? ""),
            email: String(i.email ?? ""),
            role: String(i.role ?? ""),
            expiresAt: String(i.expires_at ?? i.expiresAt ?? ""),
          })),
          skipped: (body?.skipped ?? []).map((s) => ({ email: String(s.email ?? ""), reason: String(s.reason ?? "") })),
        };
      },
      revoke: async (invitation) => {
        await this.call("invitations_revoke", { invitation });
      },
    };
    this.groups = {
      create: async (name) => {
        const { body } = await this.call<{ id?: string; name?: string }>("groups_create", { name });
        return { id: String(body?.id ?? ""), name: String(body?.name ?? name) };
      },
      rename: async (group, name) => {
        await this.call("groups_rename", { group, name });
      },
      delete: async (group) => {
        await this.call("groups_delete", { group });
      },
      addMember: async (group, user) => {
        await this.call("groups_add_member", { group, user });
      },
      removeMember: async (group, user) => {
        await this.call("groups_remove_member", { group, user });
      },
    };
    this.access = {
      grant: async (user, r) => {
        await this.call("access_grant", { role: role(r), subject: { kind: "member", id: user } });
      },
      revoke: async (user, r) => {
        await this.call("access_revoke", { role: role(r), subject: { kind: "member", id: user } });
      },
    };
  }

  /**
   * Does the workspace operation `operation` (its name in the workspace API: `invitations_create`, `members_list`, …)
   * with `input`, a JSON object of its path placeholders and body fields (`{ group, user }`), as the caller. Answers
   * its status and parsed answer when it succeeds; a non-2xx answer throws an `RpcError` with its status and the code
   * and message of its body.
   */
  async call<T = unknown>(operation: string, input: Record<string, unknown> = {}, options: WorkspaceCallOptions = {}): Promise<WorkspaceCallResult<T>> {
    checkCall("ctx.workspace.call()", options);
    if (this.link.asSystem) {
      throw new RpcError(403, "forbidden", "a workspace operation is done as the caller, never in a system context");
    }
    const r = await this.link.syscall({
      workspaceCall: {
        operation,
        inputJson: stringify(input),
        idempotencyKey: options.idempotencyKey ?? "",
        requestId: this.link.requestId,
      },
    });
    const res = r.workspaceCall;
    if (!res) throw unavailable("the platform answered a workspace operation with something else");
    const status = Number(res.status);
    let body: unknown = undefined;
    try {
      body = res.bodyJson ? JSON.parse(res.bodyJson) : null;
    } catch {
      body = undefined;
    }
    if (status < 200 || status >= 300) {
      const err = (body ?? {}) as { code?: unknown; message?: unknown; details?: unknown };
      const details: Record<string, unknown> =
        err.details && typeof err.details === "object" && !Array.isArray(err.details) ? (err.details as Record<string, unknown>) : {};
      throw new RpcError(
        status,
        typeof err.code === "string" ? err.code : "workspace_error",
        typeof err.message === "string" ? err.message : `${operation} answered ${status}`,
        details,
      );
    }
    if (body === undefined) throw unavailable(`${operation} answered a body that is not JSON`);
    return { status, body: body as T };
  }
}

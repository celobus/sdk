// Access introspection (`ctx.access`): the permission names, what each call sends, how the answer reads, the refusals,
// and a test context's answer; then the conformance plugin's `NoteReaders` over the session against a fake platform.
import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import * as grpc from "@grpc/grpc-js";
import { Caller, Ctx, SyscallError } from "../dist/ctx.js";
import { entity, mask, t, testCtx } from "../dist/index.js";
import { accessListOf } from "../dist/introspect.js";
import { sink } from "../dist/log.js";
import { celldDefinition } from "../dist/serve.js";
import hello, { note } from "./fixtures/hello.mjs";

sink.write = () => {};

const quiet = { debug: () => {}, info: () => {}, warn: () => {}, error: () => {}, with: () => quiet };

/** A context of request 77 whose syscalls `answer` answers (or throws); the calls it saw. */
function context(answer, system = "") {
  hello.describe(); // the entities have their names once the plugin is described
  const seen = [];
  const session = {
    async syscall(call) {
      seen.push(call);
      return { id: "1", error: "", ...answer(call) };
    },
    invalidate() {},
  };
  const request = { id: "77", deadline: new Date(Date.now() + 30_000), signal: new AbortController().signal };
  const ctx = new Ctx(session, new Caller(null, "hello"), request, { id: "hello", version: "0.1.0" }, quiet, "0", system);
  return { ctx, seen };
}

const list = {
  accessList: {
    people: [
      {
        userId: "u1", name: "Sarah Bennett", kind: "AGENT", agent: "crm.assistant",
        reasons: [{ text: "leader_id → employee.oversee → supervisor", kind: "VIA", path: ["leader_id → employee.oversee", "supervisor"] }],
      },
      { userId: "u2", name: "Tom", kind: "SERVICE", agent: "", reasons: [{ text: "role hello.manager", kind: "ROLE", path: [] }] },
      { userId: "u3", name: "Zoe", kind: "PERSON", agent: "", reasons: [{ text: "every member", kind: "EVERYONE", path: [] }] },
    ],
    total: 3,
    truncated: true,
  },
};

test("permissions are named as the platform names them; a mask names its field in snake_case", () => {
  assert.equal(mask("salary"), "mask:salary");
  assert.equal(mask("ownerId"), "mask:owner_id");
  assert.equal(mask("owner_id"), "mask:owner_id");
});

test("an answer maps kinds, agents, paths, the total and a cut list", () => {
  const l = accessListOf(list.accessList);
  assert.equal(l.total, 3);
  assert.equal(l.truncated, true);
  assert.deepEqual(l.people[0], {
    user: "u1", name: "Sarah Bennett", kind: "agent", agent: "crm.assistant",
    reasons: [{ text: "leader_id → employee.oversee → supervisor", kind: "via", path: ["leader_id → employee.oversee", "supervisor"] }],
  });
  assert.equal(l.people[1].kind, "service");
  assert.equal("agent" in l.people[1], false);
  assert.equal(l.people[1].reasons[0].kind, "role");
  assert.equal(l.people[2].kind, "person");
  assert.equal(l.people[2].reasons[0].kind, "everyone");
});

test("who sends the request, the entity, the key as text, the permission, the search and the limit", async () => {
  const { ctx, seen } = context(() => list);
  const who = await ctx.access.who(note, "42", "read");
  assert.equal(who.people.length, 3);
  await ctx.access.who(note, "42", mask("secret"), { search: "ann", limit: 20 });
  assert.deepEqual(seen[0].accessWho, { requestId: "77", entity: "note", id: "42", perm: "read", search: "", limit: 0, asSystem: "" });
  assert.deepEqual(seen[1].accessWho, {
    requestId: "77", entity: "note", id: "42", perm: "mask:secret", search: "ann", limit: 20, asSystem: "",
  });
  // an option it does not know is refused before anything is sent
  await assert.rejects(ctx.access.who(note, "42", "read", { serach: "ann" }), { status: 500 });
  assert.equal(seen.length, 2);
});

test("explain sends the member asked about and the system context's reason, and reads why", async () => {
  const { ctx, seen } = context(
    () => ({ accessExplanation: { allowed: false, reasons: [{ text: "owner", kind: "RELATION", path: [] }] } }),
    "audit",
  );
  const why = await ctx.access.explain(note, "42", "share", "u9");
  assert.deepEqual(why, { allowed: false, reasons: [{ text: "owner", kind: "relation", path: [] }] });
  assert.deepEqual(seen[0].accessWhy, { requestId: "77", entity: "note", id: "42", perm: "share", userId: "u9", asSystem: "audit" });
  // ctx.asSystem(..) carries its reason too
  const { ctx: plain, seen: seen2 } = context(() => list);
  await plain.asSystem("directory").access.who(note, "42", "read");
  assert.equal(seen2[0].accessWho.asSystem, "directory");
});

test("refusals keep the db calls' statuses; a dependency's entity is refused before anything is sent", async () => {
  for (const [error, status, code] of [
    ["not_found: no such note", 404, "not_found"],
    ["invalid: note has no action publish", 400, "invalid"],
    ["capability_missing: authz:bypass does not cover note", 403, "capability_missing"],
  ]) {
    const { ctx } = context(() => {
      throw new SyscallError(error);
    });
    await assert.rejects(ctx.access.who(note, "42", "read"), { status, code });
    await assert.rejects(ctx.access.explain(note, "42", "read", "u1"), { status, code });
  }
  const { ctx: down } = context(() => {
    throw new SyscallError("unavailable: try again");
  });
  await assert.rejects(down.access.who(note, "42", "read"), { status: 503, code: "unavailable" });
  const customer = entity({ plugin: "customers", name: "customer", key: "uuid", columns: { name: t.text() } });
  const { ctx, seen } = context(() => list);
  await assert.rejects(ctx.access.who(customer, "c1", "read"), { status: 400, code: "invalid" });
  await assert.rejects(ctx.access.explain(customer, "c1", "read", "u1"), { status: 400, code: "invalid" });
  assert.equal(seen.length, 0);
});

test("a test context answers unavailable", async () => {
  const ctx = testCtx(hello, { caller: { userId: "u1" } });
  await assert.rejects(ctx.access.who(note, "1", "read"), { status: 503, code: "unavailable" });
  await assert.rejects(ctx.access.explain(note, "1", "update", "u1"), { status: 503, code: "unavailable" });
});

test("NoteReaders asks the platform over the session and answers the readers' names and how many", async () => {
  const socket = join(mkdtempSync(join(tmpdir(), "celobus-")), "plugin.sock");
  rmSync(socket, { force: true });
  const seen = [];
  let session;
  let onSession;
  const opened = new Promise((resolve) => (onSession = resolve));
  let onResponse;
  const answered = new Promise((resolve) => (onResponse = resolve));
  const server = new grpc.Server();
  server.addService(celldDefinition().service, {
    Session(call) {
      session = call;
      call.on("data", (msg) => {
        if (msg.kind === "register") {
          call.write({ registered: { instanceId: "test-1" } });
          onSession();
        } else if (msg.kind === "syscall") {
          seen.push(msg.syscall);
          call.write({ syscallResult: { id: msg.syscall.id, error: "", ...list } });
        } else if (msg.kind === "response") {
          onResponse(msg.response);
        }
      });
      call.on("end", () => call.end());
    },
  });
  await new Promise((resolve, reject) =>
    server.bindAsync(`unix:${socket}`, grpc.ServerCredentials.createInsecure(), (e) => (e ? reject(e) : resolve())),
  );
  const stop = new AbortController();
  const done = hello.serve({ argv: ["node", "main.js"], addr: `unix:${socket}`, signals: false, stop: stop.signal });
  try {
    await opened;
    session.write({
      request: {
        id: "9", method: "POST", path: "/hello.v1.Hello/NoteReaders", query: "",
        headers: [{ name: "content-type", value: "application/json" }],
        body: Buffer.from(JSON.stringify({ id: "42" })),
        principal: { userId: "u1", kind: "PERSON", displayName: "Sarah", roles: [], groups: [], scopes: ["hello:read"] },
      },
    });
    const r = await answered;
    assert.equal(r.status, 200, r.body.toString());
    assert.deepEqual(JSON.parse(r.body.toString()), { names: ["Sarah Bennett", "Tom", "Zoe"], total: 3 });
    const w = seen[0].accessWho;
    assert.deepEqual(
      { requestId: w.requestId, entity: w.entity, id: w.id, perm: w.perm, search: w.search, limit: w.limit, asSystem: w.asSystem },
      { requestId: "9", entity: "note", id: "42", perm: "read", search: "", limit: 0, asSystem: "" },
    );
  } finally {
    stop.abort();
    await done;
    await new Promise((resolve) => server.tryShutdown(() => resolve()));
  }
});

test("an entity that is not in plugin({ entities }) is refused before anything is sent", async () => {
  const stray = entity({ key: "i64", columns: { title: t.text() } });
  const { ctx } = context(() => list);
  await assert.rejects(ctx.access.who(stray, "1", "read"), { status: 500 });
});

// Where an order puts its nulls: last by default, ascending and descending alike, first with `.nullsFirst()`; what
// the SDK sends for a find and a query, and how an index declares the same.
import assert from "node:assert/strict";
import { test } from "node:test";
import { Order, ReadRepository, entity, plugin, point, t } from "../dist/index.js";
import { QOrder, alias, startQuery, sum } from "../dist/query.js";

const task = entity({
  columns: { title: t.text(), dueAt: t.timestamp().optional(), points: t.int().optional(), at: t.geometry().optional() },
});
plugin({ id: "tasks", version: "1.0.0", entities: { task } }).describe();

/** A link whose syscalls `answer` answers; the calls it saw. */
function link(answer = () => ({ dbRows: { rows: [], nextPageToken: "" } })) {
  const seen = [];
  return {
    seen,
    link: { requestId: "7", tx: "0", asSystem: "", syscall: async (call) => (seen.push(call), answer(call)) },
  };
}

test("an entity's order keeps its nulls last unless nullsFirst, and a new order is returned each time", () => {
  const asc = task.f.dueAt.asc();
  assert.ok(asc instanceof Order);
  assert.equal(asc.nullsFirst().field, "due_at");
  assert.equal(asc.nullsFirst().desc, false);
  const first = task.f.dueAt.desc().nullsFirst();
  assert.equal(first.desc, true);
  assert.notEqual(first.nullsLast(), first);
  assert.equal(asc.nulls, "last");
  assert.equal(first.nulls, "first");
  assert.equal(first.nullsLast().nulls, "last");
});

test("a find sends nulls_first for nullsFirst() only", async () => {
  const { link: l, seen } = link();
  const repo = new ReadRepository(l, task, "task");
  await repo
    .find()
    .orderBy(task.f.dueAt.asc().nullsFirst())
    .orderBy(task.f.points.desc())
    .orderBy(task.f.title.asc().nullsFirst().nullsLast())
    .all();
  assert.deepEqual(seen[0].dbFind.order, [
    { field: "due_at", desc: false, nullsFirst: true },
    { field: "points", desc: true },
    { field: "title", desc: false },
  ]);
});

test("a query's orders send nulls_first for nullsFirst() only: columns, entity orders, buckets, aggregates, aliases, geo terms", () => {
  const other = alias(task, "other");
  const p = point(19.26, 42.44);
  const tree = startQuery(link().link, task)
    .select({ month: task.f.dueAt.month(), n: sum(task.f.points) })
    .orderBy(
      task.f.dueAt.asc().nullsFirst(),
      task.f.points.desc(),
      task.f.dueAt.month().desc().nullsFirst(),
      sum(task.f.points).asc().nullsFirst(),
      sum(task.f.points).desc().nullsLast(),
      task.f.at.distance(p).asc().nullsFirst(),
    )
    .tree();
  assert.deepEqual(
    tree.order.map((o) => [o.desc, o.nullsFirst]),
    [
      [false, true],
      [true, undefined],
      [true, true],
      [false, true],
      [true, undefined],
      [false, true],
    ],
  );
  assert.deepEqual(tree.order[0], { term: { column: { source: "task", field: "due_at" } }, desc: false, nullsFirst: true });
  assert.ok(tree.order[5].term.geo.distance);
  const aliased = startQuery(link().link, task)
    .joinOnAs(other, other.f.title.eqCol(task.f.title))
    .select({ d: other.f.dueAt })
    .orderBy(other.f.dueAt.desc().nullsFirst())
    .tree();
  assert.deepEqual(aliased.order, [{ term: { column: { source: "other", field: "due_at" } }, desc: true, nullsFirst: true }]);
});

test("a query order is immutable: nullsFirst and nullsLast return a new order", () => {
  const base = sum(task.f.points).desc();
  const first = base.nullsFirst();
  assert.ok(first instanceof QOrder);
  assert.notEqual(first, base);
  assert.equal(base.wire.nullsFirst, undefined);
  assert.equal(first.wire.nullsFirst, true);
  assert.equal(first.nullsLast().wire.nullsFirst, undefined);
});

test("nulls_first survives the session's encoding", async () => {
  const { celldDefinition } = await import("../dist/serve.js");
  const session = celldDefinition().service.Session;
  const encoded = (call) => session.requestDeserialize(session.requestSerialize({ syscall: { id: "1", ...call } })).syscall;
  const { link: l, seen } = link();
  await new ReadRepository(l, task, "task").find().orderBy(task.f.dueAt.desc().nullsFirst()).orderBy(task.f.title.asc()).all();
  const find = encoded(seen[0]).dbFind;
  assert.equal(find.order[0].nullsFirst, true);
  assert.equal(find.order[1].nullsFirst, false);
  await startQuery(l, task).orderBy(task.f.dueAt.desc().nullsFirst()).select({ d: task.f.dueAt }).all();
  const q = encoded(seen[1]).query.query;
  assert.equal(q.order[0].nullsFirst, true);
});

test("an index column says where its nulls go: nulls first is written, nulls last is the default", () => {
  const e = entity({
    columns: { ownerId: t.text(), dueAt: t.timestamp().optional(), points: t.int().optional() },
    indexes: [["ownerId", "dueAt nulls first", "points desc nulls last"], { columns: ["dueAt desc nulls first", "createdAt asc"], unique: true }],
  });
  const d = plugin({ id: "idx", version: "1.0.0", entities: { e } }).describe();
  assert.deepEqual(d.entities[0].indexes, [
    { columns: [{ name: "owner_id" }, { name: "due_at", nulls_first: true }, { name: "points", desc: true }] },
    { columns: [{ name: "due_at", desc: true, nulls_first: true }, { name: "created_at" }], unique: true },
  ]);
});

test("an index column's words are read in any case, as in SQL: 'createdAt DESC' is descending", () => {
  const e = entity({
    columns: { dueAt: t.timestamp().optional() },
    indexes: [["createdAt DESC", "dueAt Asc NULLS First"], ["dueAt desc NULLS LAST"]],
  });
  const p = plugin({ id: "idx", version: "1.0.0", entities: { e } });
  assert.deepEqual(p.check(), []);
  assert.deepEqual(p.describe().entities[0].indexes, [
    { columns: [{ name: "created_at", desc: true }, { name: "due_at", nulls_first: true }] },
    { columns: [{ name: "due_at", desc: true }] },
  ]);
});

test("an index column with other words is refused with its path", () => {
  const bad = (spec) =>
    plugin({ id: "idx", version: "1.0.0", entities: { e: entity({ columns: { a: t.text() }, indexes: [["a", spec]] }) } })
      .check()
      .map((e) => `${e.code} ${e.path} ${e.message}`);
  for (const spec of ["a descending", "a nulls", "a nulls middle", "a nulls first desc", "a desc nulls first please", "a asc desc", "a DESC NULLS", "a Nulls Middle"]) {
    const errors = bad(spec);
    assert.equal(errors.length, 1, `${spec}: ${errors}`);
    assert.match(errors[0], /^E_IDX_COLUMN entities\.e\.indexes\[0\]\.columns\[1\] /, spec);
    assert.match(errors[0], /asc or desc, then nulls first or nulls last/, spec);
  }
});

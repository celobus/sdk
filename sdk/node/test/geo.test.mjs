// Geometries: the values (`point`, `geometry` from GeoJSON text and WKB, rows), the spatial conditions and terms of a
// lake or analytic query (the conformance query sdk/conformance/query/geo_near.json), spatial joins, and how views,
// models and loads declare them.
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import { test } from "node:test";
import { Caller, Ctx, SyscallError, syscallFailed } from "../dist/ctx.js";
import { decodeMessage, encodeMessage } from "../dist/codec.js";
import { Filter, entity, geometry, lakeTable, layer, plugin, point, role, t, view } from "../dist/index.js";
import { count, startQuery } from "../dist/query.js";

const member = role({ title: "Member", defaultFor: "member" });
const geo = layer({ title: "Geodata" });

const district = lakeTable({
  layer: geo,
  name: "district",
  columns: { osmId: t.bigint(), name: t.text(), level: t.int(), geom: t.geometry() },
  partition: ["level"],
  key: ["level", "osmId"],
  read: [member],
  systemRead: true,
});
const poi = lakeTable({
  layer: geo,
  name: "poi",
  columns: { osmId: t.bigint(), category: t.text(), name: t.text().optional(), geom: t.geometry() },
  key: ["osmId"],
  read: [member],
  systemRead: true,
});
const poiPerDistrict = lakeTable({
  layer: geo,
  name: "poi_per_district",
  columns: { district: t.bigint(), category: t.text(), n: t.bigint() },
  read: [member],
  model: (m) =>
    m
      .from(poi)
      .join(district, poi.f.geom.within(district.f.geom))
      .where(district.f.level.eq(6))
      .groupBy(district.f.osmId, poi.f.category)
      .columns({ district: district.f.osmId, category: poi.f.category, n: count() }),
});
const districtShape = lakeTable({
  layer: geo,
  name: "district_shape",
  columns: { osmId: t.bigint(), name: t.text(), area: t.double(), shape: t.geometry() },
  key: ["osmId"],
  read: [member],
  model: (m) =>
    m.from(district).columns({ osmId: district.f.osmId, name: district.f.name, area: district.f.geom.area(), shape: district.f.geom.simplify(200) }),
});
const place = entity({
  columns: { name: t.text(), location: t.geometry().optional() },
  access: (a) => {
    a.read(member);
  },
});
const zone = entity({
  columns: { name: t.text(), area: t.geometry() },
  access: (a) => {
    a.read(member);
  },
});
const placeZone = view({
  columns: { zone: t.text(), places: t.bigint() },
  query: (q) =>
    q
      .from(place)
      .join(zone, place.f.location.within(zone.f.area))
      .groupBy(zone.f.name)
      .columns({ zone: zone.f.name, places: count() }),
});
const geodemo = plugin({
  id: "geodemo",
  version: "1.0.0",
  roles: { member },
  layers: { geo },
  entities: { place, zone },
  views: { placeZone },
  lakeTables: { district, poi, poiPerDistrict, districtShape },
});

/** A link whose syscalls `answer` answers; the calls it saw. */
function link(answer = () => ({})) {
  const seen = [];
  return { seen, link: { requestId: "7", tx: "0", asSystem: "", syscall: async (call) => (seen.push(call), answer(call)) } };
}

/** The tree as protobuf JSON writes it: default values left out (as query.test.mjs). */
function canonical(v, key = "") {
  if (Array.isArray(v)) return v.length ? v.map((x) => canonical(x)) : undefined;
  if (v && typeof v === "object") {
    const out = {};
    for (const [k, x] of Object.entries(v)) {
      const c = canonical(x, k);
      if (c !== undefined) out[k] = c;
    }
    return out;
  }
  if (v === false || v === 0 || v === "" || (key === "fn" && v === "COUNT") || (key === "join" && v === "ROOT")) return undefined;
  return v;
}

/** The conformance query: the ten nearest pharmacies within 5 km, with their distances. */
function geoNear(q) {
  const here = point(-118.2437, 34.0522);
  return q
    .where(poi.f.category.eq("pharmacy").and(poi.f.geom.dwithin(here, 5000)))
    .select({ osmId: poi.f.osmId, geom: poi.f.geom, metres: poi.f.geom.distance(here) })
    .orderBy(poi.f.geom.distance(here).asc())
    .limit(10);
}

const NEAR = new URL("../../conformance/query/geo_near.json", import.meta.url);

test("the conformance geo query is the shared tree", { skip: !existsSync(NEAR) && "geo_near.json is not there yet" }, async () => {
  const { link: l, seen } = link(() => ({ dbRows: { rows: [], nextPageToken: "" } }));
  const q = geoNear(startQuery(l, poi, "LAKE"));
  const expected = JSON.parse(readFileSync(NEAR, "utf8"));
  assert.deepEqual(canonical(q.tree()), expected);
  await q.all();
  assert.equal(seen[0].query.engine, "LAKE");
  assert.deepEqual(canonical(seen[0].query.query), expected);
});

test("a point is a GeoJSON point, written as compact text with its type first", () => {
  const q = geoNear(startQuery(link().link, poi, "LAKE")).tree();
  const near = q.filter.and.items[1].spatial;
  assert.deepEqual(near.subject, { column: { source: "poi", field: "geom" } });
  assert.equal(near.dwithin.other.literal.geometryGeojson, '{"type":"Point","coordinates":[-118.2437,34.0522]}');
  assert.equal(near.dwithin.metres, 5000);
  assert.deepEqual(q.select[2], { term: { geo: { subject: { column: { source: "poi", field: "geom" } }, distance: near.dwithin.other } } });
  assert.deepEqual(q.order, [{ term: q.select[2].term, desc: false }]);
});

test("rows of geometries come back as GeoJSON, by name and in order of a select item", async () => {
  const shape = { type: "Polygon", coordinates: [[[0, 0], [1, 0], [1, 1], [0, 0]]] };
  const { link: l, seen } = link(() => ({
    dbRows: { rows: [Buffer.from(JSON.stringify(["7", { type: "Point", coordinates: [1, 2] }, 12.5, shape]))], nextPageToken: "" },
  }));
  const rows = await startQuery(l, district, "LAKE")
    .where(district.f.geom.inBox(170, -10, -170, 10))
    .select({ id: district.f.osmId, mid: district.f.geom.centroid(), area: district.f.geom.area(), shape: district.f.geom.simplify(200) })
    .orderBy({ area: "desc" })
    .all();
  assert.deepEqual(rows, [{ id: 7n, mid: { type: "Point", coordinates: [1, 2] }, area: 12.5, shape }]);
  const q = seen[0].query.query;
  assert.deepEqual(q.filter, { spatial: { subject: { column: { source: "district", field: "geom" } }, inBox: { west: 170, south: -10, east: -170, north: 10 } } });
  assert.deepEqual(q.select[1], { term: { geo: { subject: { column: { source: "district", field: "geom" } }, centroid: {} } } });
  assert.deepEqual(q.select[3].term.geo.simplify, 200);
  assert.deepEqual(q.order, [{ term: { geo: { subject: { column: { source: "district", field: "geom" } }, area: {} } }, desc: true }]);
});

test("terms compose, and a spatial join names no equal columns", () => {
  const p = point(-118.24, 34.05);
  const q = startQuery(link().link, poi, "LAKE")
    .leftJoin(district, poi.f.geom.within(district.f.geom))
    .where(district.f.geom.centroid().dwithin(p, 1000).or(district.f.geom.bbox().intersects(poi.f.geom)))
    .select({ id: poi.f.osmId, d: district.f.geom.centroid().distance(p), len: district.f.geom.simplify(10).length() })
    .tree();
  const geom = (source) => ({ column: { source, field: "geom" } });
  assert.deepEqual(q.sources[1], { entity: "district", alias: "district", join: "LEFT", spatialOn: { subject: geom("poi"), within: { term: geom("district") } } });
  assert.deepEqual(q.filter.or.items[1].spatial, { subject: { geo: { subject: geom("district"), bbox: {} } }, intersects: { term: geom("poi") } });
  assert.deepEqual(q.select[1].term.geo.subject, { geo: { subject: geom("district"), centroid: {} } });
  assert.deepEqual(q.select[2].term.geo, { subject: { geo: { subject: geom("district"), simplify: 10 } }, length: {} });
});

test("spatial conditions and terms are a geometry's; the rest is refused when built", () => {
  const p = point(0, 0);
  const any = (x) => /** @type {any} */ (x);
  assert.throws(() => any(poi.f.category).within(p), /category is not a geometry column/);
  assert.throws(() => any(poi.f.osmId).distance(p), /osm_id is not a geometry column/);
  assert.throws(() => poi.f.geom.within(any(poi.f.category)), /category is not a geometry column/);
  assert.throws(() => poi.f.geom.within(any(poi.f.geom.area())), /a number, not a geometry/);
  assert.throws(() => any(poi.f.geom.area()).asc().wire && any(poi.f.geom.centroid()).asc(), /a geometry is not ordered/);
  assert.throws(() => poi.f.geom.dwithin(p, 0), /metres > 0/);
  assert.throws(() => poi.f.geom.simplify(-1), /metres > 0/);
  assert.throws(() => poi.f.geom.within(any({ type: "Feature", geometry: p })), /expected a geometry/);
  // a text's contains stays a filter of the repository
  assert.ok(poi.f.category.contains("ph") instanceof Filter);
  assert.throws(() => any(poi.f.category).contains(p), /a text is given/);
});

test("a filter and a query's condition combine into a condition", () => {
  const c = poi.f.category.eq("pharmacy").and(poi.f.geom.dwithin(point(1, 2), 10));
  assert.equal(c.expr.and.items.length, 2);
  assert.deepEqual(c.expr.and.items[0].compare.left, { column: { source: "poi", field: "category" } });
  // two filters of one entity stay a filter; of two, a condition
  assert.ok(poi.f.category.eq("a").and(poi.f.osmId.eq(1n)) instanceof Filter);
  assert.ok(!(poi.f.category.eq("a").and(district.f.level.eq(6)) instanceof Filter));
});

test("geometries from GeoJSON text and from WKB in either byte order", () => {
  assert.deepEqual(point(-118.5, 34.25), { type: "Point", coordinates: [-118.5, 34.25] });
  assert.throws(() => point(NaN, 0), /finite/);
  assert.deepEqual(geometry('{"type":"LineString","coordinates":[[0,0],[1,1]]}'), { type: "LineString", coordinates: [[0, 0], [1, 1]] });
  assert.throws(() => geometry('{"type":"Feature","geometry":null}'), /Feature is not a geometry/);
  assert.throws(() => geometry("POINT(1 2)"), /not GeoJSON text/);
  const pt = (le, x, y) => {
    const b = Buffer.alloc(21);
    b[0] = le ? 1 : 0;
    le ? b.writeUInt32LE(1, 1) : b.writeUInt32BE(1, 1);
    le ? b.writeDoubleLE(x, 5) : b.writeDoubleBE(x, 5);
    le ? b.writeDoubleLE(y, 13) : b.writeDoubleBE(y, 13);
    return b;
  };
  assert.deepEqual(geometry(pt(true, -118.5, 34.25)), point(-118.5, 34.25));
  assert.deepEqual(geometry(pt(false, -3.5, 7)), point(-3.5, 7));
  // a multipoint of both orders; a polygon; EWKB with an SRID and Z
  const mp = Buffer.concat([Buffer.from([1, 4, 0, 0, 0, 2, 0, 0, 0]), pt(true, 1, 2), pt(false, 3, 4)]);
  assert.deepEqual(geometry(mp), { type: "MultiPoint", coordinates: [[1, 2], [3, 4]] });
  const poly = Buffer.alloc(1 + 4 + 4 + 4 + 4 * 16);
  poly[0] = 1;
  poly.writeUInt32LE(3, 1);
  poly.writeUInt32LE(1, 5);
  poly.writeUInt32LE(4, 9);
  [[0, 0], [1, 0], [1, 1], [0, 0]].forEach(([x, y], i) => (poly.writeDoubleLE(x, 13 + 16 * i), poly.writeDoubleLE(y, 21 + 16 * i)));
  assert.deepEqual(geometry(poly), { type: "Polygon", coordinates: [[[0, 0], [1, 0], [1, 1], [0, 0]]] });
  const ewkb = Buffer.alloc(1 + 4 + 4 + 24);
  ewkb[0] = 1;
  ewkb.writeUInt32LE((0x80000000 | 0x20000000 | 1) >>> 0, 1);
  ewkb.writeUInt32LE(4326, 5);
  ewkb.writeDoubleLE(1, 9);
  ewkb.writeDoubleLE(2, 17);
  ewkb.writeDoubleLE(3, 25);
  assert.deepEqual(geometry(ewkb), { type: "Point", coordinates: [1, 2, 3] });
  assert.throws(() => geometry(new Uint8Array([1, 1, 0])), /ends early/);
  assert.throws(() => geometry(Buffer.concat([pt(true, 1, 2), Buffer.from([0])])), /after the WKB/);
});

test("a geometry is a GeoJSON object in a row, written and read", () => {
  const p = point(1, 2);
  assert.deepEqual(encodeMessage(poi, { osmId: 1n, category: "x", geom: p }), { osmId: "1", category: "x", geom: p });
  assert.throws(() => encodeMessage(poi, { osmId: 1n, category: "x", geom: "POINT(1 2)" }), /geom: expected a GeoJSON geometry object/);
  const errors = {};
  const row = decodeMessage(poi, { osmId: "1", category: "x", geom: p }, "", errors);
  assert.deepEqual([row.geom, errors], [p, {}]);
  // its text is read too; anything else is not a geometry
  assert.deepEqual(decodeMessage(poi, { osmId: "1", category: "x", geom: JSON.stringify(p) }, "", {}).geom, p);
  const bad = {};
  decodeMessage(poi, { osmId: "1", category: "x", geom: { type: "Point" } }, "", bad);
  assert.match(bad.geom, /coordinates of the wrong shape/);
});

test("models and views declare spatial joins and terms; a spatial view is analytic-only", () => {
  const d = geodemo.describe();
  const geom = (source, field = "geom") => ({ column: { source, field } });
  const byTable = Object.fromEntries(d.lake_models.map((m) => [m.table, m]));
  assert.deepEqual(byTable.poi_per_district.sources, [
    { entity: "poi", alias: "poi" },
    { entity: "district", alias: "district", join: "inner", spatial_on: { subject: geom("poi"), within: { term: geom("district") } } },
  ]);
  assert.deepEqual(byTable.district_shape.columns, [
    { name: "osm_id", value: geom("district", "osm_id") },
    { name: "name", value: geom("district", "name") },
    { name: "area", value: { geo: { subject: geom("district"), area: {} } } },
    { name: "shape", value: { geo: { subject: geom("district"), simplify: 200 } } },
  ]);
  const v = d.views.find((x) => x.name === "place_zone");
  assert.equal(v.analytic_only, true);
  assert.deepEqual(v.sources[1].spatial_on, { subject: geom("place", "location"), within: { term: geom("zone", "area") } });
  const type = (message, field) => d.messages.find((m) => m.name === message).fields.find((f) => f.name === field);
  assert.equal(type("Poi", "geom").type, "geometry");
  assert.deepEqual([type("Place", "location").type, type("Place", "location").optional], ["geometry", true]);
});

test("a geometry literal in a declaration is its GeoJSON object", () => {
  const near = view({
    columns: { name: t.text() },
    query: (q) => q.from(zone).where(zone.f.area.intersects(point(1, 2))).columns({ name: zone.f.name }),
  });
  const d = plugin({ id: "lit", version: "1.0.0", roles: { member }, entities: { zone }, views: { near } }).describe();
  const filter = d.views[0].filter;
  assert.deepEqual(filter, { spatial: { subject: { column: { source: "zone", field: "area" } }, intersects: { literal: { geojson: { type: "Point", coordinates: [1, 2] } } } } });
});

test("spatial nodes survive the session's encoding", async () => {
  geodemo.describe();
  const { celldDefinition } = await import("../dist/serve.js");
  const session = celldDefinition().service.Session;
  const encoded = (call) => session.requestDeserialize(session.requestSerialize({ syscall: { id: "1", ...call } })).syscall;
  const seen = [];
  const s = { invalidate() {}, async syscall(call) { seen.push(call); return { dbRows: { rows: [], nextPageToken: "" } }; } };
  const request = { id: "77", deadline: new Date(Date.now() + 30_000), signal: new AbortController().signal };
  const quiet = { debug() {}, info() {}, warn() {}, error() {}, with() { return quiet; } };
  const ctx = new Ctx(s, new Caller(undefined, "geodemo", () => undefined), request, { id: "geodemo", version: "1.0.0" }, quiet);
  await geoNear(ctx.lake().query(poi)).all();
  await ctx.analytics().query(place).join(zone, place.f.location.within(zone.f.area)).select({ n: count(), a: zone.f.area.area() }).all();
  const q = encoded(seen[0]).query.query;
  assert.equal(q.filter.and.items[1].spatial.dwithin.other.literal.geometryGeojson, '{"type":"Point","coordinates":[-118.2437,34.0522]}');
  assert.equal(q.filter.and.items[1].spatial.dwithin.metres, 5000);
  assert.ok(q.select[2].term.geo.distance.literal);
  assert.ok(q.order[0].term.geo.distance);
  const a = encoded(seen[1]).query.query;
  assert.equal(a.sources[1].spatialOn.within.term.column.field, "area");
  assert.ok(a.select[1].term.geo.area);
});

test("an invalid geometry names its row and column; a spatial node on the store is spatial_engine", () => {
  const bad = syscallFailed(new SyscallError("invalid: row 3: geom: ring 0 crosses itself near -118.24 34.05", { currentVersion: "0", column: "geom", row: 3 }));
  assert.deepEqual([bad.status, bad.code, bad.details], [400, "invalid", { column: "geom", row: 3 }]);
  const plain = syscallFailed(new SyscallError("invalid: a bad value", { currentVersion: "0", column: "", row: 0 }));
  assert.deepEqual(plain.details, {});
  const store = syscallFailed(new SyscallError("spatial_engine: a spatial condition runs on the analytic copy or the lake"));
  assert.deepEqual([store.status, store.code], [400, "spatial_engine"]);
});

test("a distance, an area or a length is compared as a double", () => {
  const c = district.f.geom.area().gt(5);
  assert.deepEqual(c.expr, { compare: { left: { geo: { subject: { column: { source: "district", field: "geom" } }, area: {} } }, op: "GT", values: [{ doubleValue: 5 }] } });
  assert.throws(() => /** @type {any} */ (district.f.geom.centroid()).lt(1), /a geometry is not compared/);
});

// Geometries: the value of a `t.geometry()` column. A geometry is a GeoJSON geometry object (RFC 7946: WGS84,
// longitude first), written and read as such in a row:
//
//   import { point, geometry, type Geometry } from '@celobus/sdk';
//   const here = point(-118.2437, 34.0522);                  // { type: 'Point', coordinates: [-118.2437, 34.0522] }
//   const area = geometry('{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}');
//   const fromWkb = geometry(bytes);                      // WKB (or EWKB) bytes, read as GeoJSON
//
// The platform checks every geometry written or named in a query: finite coordinates within ±180 and ±90, closed
// rings of at least 4 positions, no self-intersection, at most 64 MiB as GeoJSON text. An invalid one fails the call
// with 400 `invalid`, naming its row and column. A geometry crossing ±180 is cut there (as RFC 7946 §3.1.9 says) and
// reads back cut.

/** A position: longitude, latitude (and an altitude, kept as written). */
export type Position = number[];

export interface Point {
  type: "Point";
  coordinates: Position;
}
export interface MultiPoint {
  type: "MultiPoint";
  coordinates: Position[];
}
export interface LineString {
  type: "LineString";
  coordinates: Position[];
}
export interface MultiLineString {
  type: "MultiLineString";
  coordinates: Position[][];
}
export interface Polygon {
  type: "Polygon";
  coordinates: Position[][];
}
export interface MultiPolygon {
  type: "MultiPolygon";
  coordinates: Position[][][];
}
export interface GeometryCollection {
  type: "GeometryCollection";
  geometries: Geometry[];
}

/** A GeoJSON geometry object: the value of a `t.geometry()` column. */
export type Geometry = Point | MultiPoint | LineString | MultiLineString | Polygon | MultiPolygon | GeometryCollection;

/** How deep each type's coordinates nest: 0 is a position. */
const DEPTH: Record<string, number> = {
  Point: 0,
  MultiPoint: 1,
  LineString: 1,
  MultiLineString: 2,
  Polygon: 2,
  MultiPolygon: 3,
};

/** A point at a longitude and a latitude (degrees, WGS84). */
export function point(lon: number, lat: number): Point {
  if (!Number.isFinite(lon) || !Number.isFinite(lat)) throw new TypeError(`point(${lon}, ${lat}): the longitude and the latitude are finite numbers`);
  return { type: "Point", coordinates: [lon, lat] };
}

/**
 * A geometry from its GeoJSON text (a geometry object, not a feature) or from its WKB (ISO or EWKB, either byte
 * order; an SRID in EWKB is dropped: the platform reads WGS84 only, and M values are dropped).
 */
export function geometry(source: string | Uint8Array): Geometry {
  if (typeof source === "string") {
    let v: unknown;
    try {
      v = JSON.parse(source);
    } catch (e) {
      throw new TypeError(`geometry: not GeoJSON text (${(e as Error).message})`);
    }
    const problem = geometryProblem(v);
    if (problem) throw new TypeError(`geometry: ${problem}`);
    return v as Geometry;
  }
  if (source instanceof Uint8Array) return new Wkb(source).read();
  throw new TypeError("geometry: GeoJSON text or WKB bytes");
}

/** @internal Why a value is not a GeoJSON geometry object (its shape only: the platform checks the rest). */
export function geometryProblem(v: unknown, path = ""): string | undefined {
  const at = path ? `${path}: ` : "";
  if (v === null || typeof v !== "object" || Array.isArray(v)) return `${at}expected a GeoJSON geometry object`;
  const o = v as Record<string, unknown>;
  if (o.type === "Feature" || o.type === "FeatureCollection") return `${at}a ${o.type} is not a geometry: give its geometry`;
  if (o.type === "GeometryCollection") {
    if (!Array.isArray(o.geometries)) return `${at}a GeometryCollection has geometries`;
    for (let i = 0; i < o.geometries.length; i++) {
      const p = geometryProblem(o.geometries[i], `${path}geometries[${i}]`);
      if (p) return p;
    }
    return undefined;
  }
  const depth = typeof o.type === "string" ? DEPTH[o.type] : undefined;
  if (depth === undefined) return `${at}expected a GeoJSON geometry type (Point, LineString, Polygon, their Multi forms, GeometryCollection)`;
  return coordinatesProblem(o.coordinates, depth) ? `${at}${o.type}: coordinates of the wrong shape` : undefined;
}

function coordinatesProblem(c: unknown, depth: number): boolean {
  if (!Array.isArray(c)) return true;
  if (depth === 0) return c.length < 2 || c.some((n) => typeof n !== "number");
  return c.some((x) => coordinatesProblem(x, depth - 1));
}

/** @internal The geometry's GeoJSON text, its keys in a fixed order (`type`, then `coordinates` or `geometries`). */
export function geojsonText(g: Geometry): string {
  return JSON.stringify(ordered(g));
}

function ordered(g: Geometry): unknown {
  if (g.type === "GeometryCollection") return { type: g.type, geometries: g.geometries.map(ordered) };
  return { type: g.type, coordinates: g.coordinates };
}

/** @internal Whether a value is a geometry (rather than a column or a term). */
export function isGeometry(v: unknown): v is Geometry {
  return geometryProblem(v) === undefined;
}

const WKB_TYPES = ["", "Point", "LineString", "Polygon", "MultiPoint", "MultiLineString", "MultiPolygon", "GeometryCollection"];

/** A WKB reader: ISO (`1000`/`2000`/`3000` added for Z, M, ZM) and EWKB (flags for Z, M and an SRID). */
class Wkb {
  private at = 0;
  private readonly view: DataView;
  constructor(private readonly bytes: Uint8Array) {
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }

  read(): Geometry {
    const g = this.geometry(0);
    if (this.at !== this.bytes.length) throw new TypeError(`geometry: ${this.bytes.length - this.at} bytes after the WKB geometry`);
    return g;
  }

  private need(n: number): void {
    if (this.at + n > this.bytes.length) throw new TypeError("geometry: the WKB ends early");
  }

  private geometry(level: number): Geometry {
    if (level > 32) throw new TypeError("geometry: the WKB nests too deep");
    this.need(5);
    const little = this.view.getUint8(this.at) === 1;
    if (this.view.getUint8(this.at) > 1) throw new TypeError("geometry: not WKB (a byte order of 0 or 1)");
    this.at += 1;
    let code = this.view.getUint32(this.at, little);
    this.at += 4;
    let z = (code & 0x80000000) !== 0;
    let m = (code & 0x40000000) !== 0;
    if (code & 0x20000000) {
      this.need(4);
      this.at += 4; // the SRID
    }
    code &= 0x0fffffff;
    const dims = Math.floor(code / 1000);
    if (dims > 3) throw new TypeError(`geometry: WKB type ${code} is not known`);
    z ||= dims === 1 || dims === 3;
    m ||= dims === 2 || dims === 3;
    const type = WKB_TYPES[code % 1000];
    if (!type) throw new TypeError(`geometry: WKB type ${code} is not known`);
    const pos = (): Position => {
      const n = 2 + (z ? 1 : 0) + (m ? 1 : 0);
      this.need(8 * n);
      const out: Position = [];
      for (let i = 0; i < n; i++) {
        const v = this.view.getFloat64(this.at, little);
        this.at += 8;
        if (i < 2 || (i === 2 && z)) out.push(v);
      }
      return out;
    };
    const count = (): number => {
      this.need(4);
      const n = this.view.getUint32(this.at, little);
      this.at += 4;
      if (n > this.bytes.length) throw new TypeError("geometry: the WKB ends early");
      return n;
    };
    const many = <T>(item: () => T): T[] => {
      const n = count();
      const out: T[] = [];
      for (let i = 0; i < n; i++) out.push(item());
      return out;
    };
    const part = <T extends Geometry>(want: string): T => {
      const g = this.geometry(level + 1);
      if (g.type !== want) throw new TypeError(`geometry: a ${type} holds ${want}s, not a ${g.type}`);
      return g as T;
    };
    switch (type) {
      case "Point": {
        const p = pos();
        // an empty point is NaN, NaN: GeoJSON has none
        if (p.every((v) => Number.isNaN(v))) throw new TypeError("geometry: an empty point has no GeoJSON form");
        return { type, coordinates: p };
      }
      case "LineString":
        return { type, coordinates: many(pos) };
      case "Polygon":
        return { type, coordinates: many(() => many(pos)) };
      case "MultiPoint":
        return { type, coordinates: many(() => part<Point>("Point").coordinates) };
      case "MultiLineString":
        return { type, coordinates: many(() => part<LineString>("LineString").coordinates) };
      case "MultiPolygon":
        return { type, coordinates: many(() => part<Polygon>("Polygon").coordinates) };
      default:
        return { type: "GeometryCollection", geometries: many(() => this.geometry(level + 1)) };
    }
  }
}

//! Geometry: a value of a `geometry` field (`geometry` in the descriptor), WGS84 with the longitude first, as a GeoJSON
//! geometry (RFC 7946). A field of a lake table, an entity (also stored in OLAP) or a view may be a [`Geometry`] (or
//! `Option<Geometry>`); its value is written and read as a GeoJSON geometry object in the row's JSON. The platform
//! checks every geometry it is given (finite coordinates within ±180 and ±90, closed rings, no self-intersection; up
//! to 64 MiB as GeoJSON text): an invalid one fails the write with `invalid`, its row and column in the error.
//!
//! ```
//! use celobus_sdk::geo::{Geometry, point};
//! let here = point(-118.2437, 34.0522);
//! assert_eq!(here.to_geojson(), r#"{"type":"Point","coordinates":[-118.2437,34.0522]}"#);
//! let area = Geometry::from_geojson(r#"{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}"#).unwrap();
//! assert!(matches!(area, Geometry::Polygon { .. }));
//! ```
//!
//! Spatial conditions and terms (`within`, `contains`, `intersects`, `dwithin`, `in_box`, `distance`, `area`,
//! `length`, `centroid`, `bbox`, `simplify`) are the methods of [`crate::query::Spatial`] on a geometry column; they
//! run in the lake (`ctx.lake().query()`, models) and the analytic copy (`ctx.analytics().query()`, analytic views,
//! loads), never on `ctx.query()`.

use serde::de::{self, SeqAccess, Visitor};
use serde::ser::SerializeTuple;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::message::{FieldType, FieldValue, Registry, wrong_type};

/// A position: a longitude and a latitude in degrees (WGS84). Written `[longitude, latitude]`; a third (altitude) or
/// fourth number read is dropped.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Position {
    pub lon: f64,
    pub lat: f64,
}

impl Position {
    pub const fn new(lon: f64, lat: f64) -> Self {
        Self { lon, lat }
    }
}

impl From<[f64; 2]> for Position {
    fn from([lon, lat]: [f64; 2]) -> Self {
        Self { lon, lat }
    }
}

impl From<(f64, f64)> for Position {
    fn from((lon, lat): (f64, f64)) -> Self {
        Self { lon, lat }
    }
}

impl Serialize for Position {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        let mut t = s.serialize_tuple(2)?;
        t.serialize_element(&self.lon)?;
        t.serialize_element(&self.lat)?;
        t.end()
    }
}

impl<'de> Deserialize<'de> for Position {
    fn deserialize<D: Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct V;
        impl<'de> Visitor<'de> for V {
            type Value = Position;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a position [longitude, latitude]")
            }
            fn visit_seq<A: SeqAccess<'de>>(
                self,
                mut seq: A,
            ) -> std::result::Result<Position, A::Error> {
                let lon: f64 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(0, &self))?;
                let lat: f64 = seq
                    .next_element()?
                    .ok_or_else(|| de::Error::invalid_length(1, &self))?;
                let mut extra = 0;
                while seq.next_element::<f64>()?.is_some() {
                    extra += 1;
                    if extra > 2 {
                        return Err(de::Error::invalid_length(5, &self));
                    }
                }
                Ok(Position { lon, lat })
            }
        }
        d.deserialize_seq(V)
    }
}

/// A GeoJSON geometry (RFC 7946 §3.1), WGS84, the longitude first: what a `geometry` field holds. Serialized as the
/// GeoJSON geometry object (`{"type":"Point","coordinates":[-118.2437,34.0522]}`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum Geometry {
    Point {
        coordinates: Position,
    },
    MultiPoint {
        coordinates: Vec<Position>,
    },
    LineString {
        coordinates: Vec<Position>,
    },
    MultiLineString {
        coordinates: Vec<Vec<Position>>,
    },
    /// The outer ring, then its holes; each ring closed (its last position is its first).
    Polygon {
        coordinates: Vec<Vec<Position>>,
    },
    MultiPolygon {
        coordinates: Vec<Vec<Vec<Position>>>,
    },
    GeometryCollection {
        geometries: Vec<Geometry>,
    },
}

/// A point at a longitude and a latitude (degrees, WGS84).
pub fn point(lon: f64, lat: f64) -> Geometry {
    Geometry::Point {
        coordinates: Position { lon, lat },
    }
}

impl Geometry {
    /// A polygon of rings of `[longitude, latitude]` (the outer ring first, then its holes).
    pub fn polygon<P: Into<Position>>(rings: impl IntoIterator<Item = Vec<P>>) -> Self {
        Geometry::Polygon {
            coordinates: rings
                .into_iter()
                .map(|r| r.into_iter().map(Into::into).collect())
                .collect(),
        }
    }

    /// A line through `[longitude, latitude]` positions.
    pub fn line<P: Into<Position>>(points: impl IntoIterator<Item = P>) -> Self {
        Geometry::LineString {
            coordinates: points.into_iter().map(Into::into).collect(),
        }
    }

    /// A GeoJSON geometry's text (a geometry object, not a feature). Its shape is checked here (the geometry types,
    /// coordinates within ±180 and ±90, a line of 2 points or more, rings closed with 4 or more); the platform checks
    /// the rest when the geometry is written or queried.
    pub fn from_geojson(text: &str) -> Result<Self> {
        let v: Value = serde_json::from_str(text)
            .map_err(|e| Error::invalid(format!("not a GeoJSON text: {e}")))?;
        Self::from_value(&v)
    }

    /// A geometry from its WKB (well-known binary; 2D, either byte order): point, line, polygon, their multi-forms, a
    /// collection.
    pub fn from_wkb(bytes: &[u8]) -> Result<Self> {
        celobus_descriptor::geo::check_wkb(bytes)
            .map_err(|e| Error::invalid(format!("not a WKB geometry: {e}")))?;
        let mut r = Wkb { b: bytes, at: 0 };
        let g = r.geometry()?;
        let v = serde_json::to_value(&g)?;
        celobus_descriptor::geo::check_geojson(&v)
            .map_err(|e| Error::invalid(format!("not a geometry: {e}")))?;
        Ok(g)
    }

    /// The GeoJSON geometry's text, compact, `type` first.
    pub fn to_geojson(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    fn from_value(v: &Value) -> Result<Self> {
        celobus_descriptor::geo::check_geojson(v)
            .map_err(|e| Error::invalid(format!("not a GeoJSON geometry: {e}")))?;
        let v = match v {
            Value::String(s) => serde_json::from_str(s)?,
            other => other.clone(),
        };
        Geometry::deserialize(&v)
            .map_err(|e| Error::invalid(format!("not a GeoJSON geometry: {e}")))
    }
}

impl std::str::FromStr for Geometry {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        Self::from_geojson(s)
    }
}

impl std::fmt::Display for Geometry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_geojson())
    }
}

impl FieldValue for Geometry {
    fn field_type(_: &mut Registry) -> FieldType {
        FieldType::scalar("geometry")
    }
    fn encode(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
    /// A GeoJSON geometry object, or its text, read as it is (the platform checked it when it was written).
    fn decode(value: &Value, path: &str) -> Result<Self> {
        let read = match value {
            Value::String(s) => serde_json::from_str::<Geometry>(s).map_err(|e| e.to_string()),
            other => Geometry::deserialize(other).map_err(|e| e.to_string()),
        };
        read.map_err(|e| wrong_type(path, &format!("a GeoJSON geometry ({e})")))
    }
}

/// A WKB reader (already checked by the descriptor's reader: lengths and types are sound).
struct Wkb<'a> {
    b: &'a [u8],
    at: usize,
}

impl Wkb<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N]> {
        let end = self.at + N;
        let out: [u8; N] = self
            .b
            .get(self.at..end)
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| Error::invalid("WKB ends early"))?;
        self.at = end;
        Ok(out)
    }

    fn u32(&mut self, le: bool) -> Result<u32> {
        let x = self.take::<4>()?;
        Ok(if le {
            u32::from_le_bytes(x)
        } else {
            u32::from_be_bytes(x)
        })
    }

    fn f64(&mut self, le: bool) -> Result<f64> {
        let x = self.take::<8>()?;
        Ok(if le {
            f64::from_le_bytes(x)
        } else {
            f64::from_be_bytes(x)
        })
    }

    fn position(&mut self, le: bool) -> Result<Position> {
        Ok(Position {
            lon: self.f64(le)?,
            lat: self.f64(le)?,
        })
    }

    fn positions(&mut self, le: bool) -> Result<Vec<Position>> {
        let n = self.u32(le)?;
        (0..n).map(|_| self.position(le)).collect()
    }

    fn rings(&mut self, le: bool) -> Result<Vec<Vec<Position>>> {
        let n = self.u32(le)?;
        (0..n).map(|_| self.positions(le)).collect()
    }

    fn parts(&mut self, le: bool) -> Result<Vec<Geometry>> {
        let n = self.u32(le)?;
        (0..n).map(|_| self.geometry()).collect()
    }

    fn geometry(&mut self) -> Result<Geometry> {
        let le = self.take::<1>()?[0] == 1;
        let ty = self.u32(le)?;
        Ok(match ty {
            1 => Geometry::Point {
                coordinates: self.position(le)?,
            },
            2 => Geometry::LineString {
                coordinates: self.positions(le)?,
            },
            3 => Geometry::Polygon {
                coordinates: self.rings(le)?,
            },
            4 => Geometry::MultiPoint {
                coordinates: self
                    .parts(le)?
                    .into_iter()
                    .filter_map(|g| match g {
                        Geometry::Point { coordinates } => Some(coordinates),
                        _ => None,
                    })
                    .collect(),
            },
            5 => Geometry::MultiLineString {
                coordinates: self
                    .parts(le)?
                    .into_iter()
                    .filter_map(|g| match g {
                        Geometry::LineString { coordinates } => Some(coordinates),
                        _ => None,
                    })
                    .collect(),
            },
            6 => Geometry::MultiPolygon {
                coordinates: self
                    .parts(le)?
                    .into_iter()
                    .filter_map(|g| match g {
                        Geometry::Polygon { coordinates } => Some(coordinates),
                        _ => None,
                    })
                    .collect(),
            },
            7 => Geometry::GeometryCollection {
                geometries: self.parts(le)?,
            },
            other => {
                return Err(Error::invalid(format!(
                    "WKB type {other} is not a 2D geometry"
                )));
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wkb_point(le: bool, x: f64, y: f64) -> Vec<u8> {
        let mut b = vec![u8::from(le)];
        let put32 =
            |b: &mut Vec<u8>, v: u32| b.extend(if le { v.to_le_bytes() } else { v.to_be_bytes() });
        let put64 =
            |b: &mut Vec<u8>, v: f64| b.extend(if le { v.to_le_bytes() } else { v.to_be_bytes() });
        put32(&mut b, 1);
        put64(&mut b, x);
        put64(&mut b, y);
        b
    }

    #[test]
    fn a_point_is_written_type_first() {
        assert_eq!(
            point(-118.2437, 34.0522).to_geojson(),
            r#"{"type":"Point","coordinates":[-118.2437,34.0522]}"#
        );
    }

    #[test]
    fn geojson_reads_back_and_drops_an_altitude() {
        let g = Geometry::from_geojson(r#"{"coordinates":[1.5,2.5,100],"type":"Point"}"#).unwrap();
        assert_eq!(g, point(1.5, 2.5));
        let poly = Geometry::polygon([vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 0.0]]]);
        assert_eq!(Geometry::from_geojson(&poly.to_geojson()).unwrap(), poly);
        // a geometry field reads the object or its text
        let v = serde_json::json!(poly.to_geojson());
        assert_eq!(Geometry::decode(&v, "geom").unwrap(), poly);
    }

    #[test]
    fn a_wrong_geometry_is_refused() {
        for bad in [
            r#"{"type":"Point","coordinates":[200,0]}"#,
            r#"{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,1]]]}"#,
            r#"{"type":"Feature","geometry":null}"#,
            "[1,2]",
        ] {
            assert!(Geometry::from_geojson(bad).is_err(), "{bad}");
        }
        let e = Geometry::decode(&serde_json::json!(5), "geom").unwrap_err();
        assert_eq!(e.code(), "invalid");
    }

    #[test]
    fn wkb_reads_in_either_byte_order() {
        assert_eq!(
            Geometry::from_wkb(&wkb_point(true, -118.5, 34.25)).unwrap(),
            point(-118.5, 34.25)
        );
        assert_eq!(
            Geometry::from_wkb(&wkb_point(false, -3.5, 7.0)).unwrap(),
            point(-3.5, 7.0)
        );
        // a multipoint of two points
        let mut mp = vec![1u8];
        mp.extend(4u32.to_le_bytes());
        mp.extend(2u32.to_le_bytes());
        mp.extend(wkb_point(true, 1.0, 2.0));
        mp.extend(wkb_point(false, 3.0, 4.0));
        assert_eq!(
            Geometry::from_wkb(&mp).unwrap(),
            Geometry::MultiPoint {
                coordinates: vec![Position::new(1.0, 2.0), Position::new(3.0, 4.0)]
            }
        );
        assert!(Geometry::from_wkb(&[1, 1, 0]).is_err());
        assert!(Geometry::from_wkb(&wkb_point(true, 500.0, 0.0)).is_err());
    }
}

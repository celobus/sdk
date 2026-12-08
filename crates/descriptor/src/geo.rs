//! A basic check of a geometry literal as a descriptor writes it (a view's, a model's or a load's spatial node):
//! a GeoJSON geometry (an object, or its text) or WKB (base64), WGS84 with the longitude first. It checks the shape
//! (the geometry types, finite coordinates within ±180 and ±90, a line of at least 2 points, a ring closed with at
//! least 4); the platform checks a value fully (self-intersections, holes) when the plugin is installed and read.

use serde_json::Value;

/// The geometry types.
pub const TYPES: &[&str] = &[
    "Point",
    "MultiPoint",
    "LineString",
    "MultiLineString",
    "Polygon",
    "MultiPolygon",
    "GeometryCollection",
];

/// The farthest a distance reaches, in metres (half the equator).
pub const MAX_METRES: f64 = 20_037_509.0;

/// How deep a geometry collection nests.
const MAX_NESTING: usize = 8;

/// Why a GeoJSON geometry (an object, or a string holding one) is not one.
pub fn check_geojson(v: &Value) -> Result<(), String> {
    match v {
        Value::String(s) => {
            let v: Value =
                serde_json::from_str(s).map_err(|e| format!("not a GeoJSON text: {e}"))?;
            if v.is_string() {
                return Err("not a GeoJSON geometry".into());
            }
            check_geojson(&v)
        }
        Value::Object(_) => geojson(v, 0),
        _ => Err("a GeoJSON geometry is an object or its text".into()),
    }
}

fn geojson(v: &Value, depth: usize) -> Result<(), String> {
    let o = v
        .as_object()
        .ok_or_else(|| "a geometry is an object".to_string())?;
    let ty = o
        .get("type")
        .and_then(Value::as_str)
        .ok_or_else(|| "a geometry has a type".to_string())?;
    if ty == "GeometryCollection" {
        if depth >= MAX_NESTING {
            return Err(format!(
                "geometry collections nest at most {MAX_NESTING} deep"
            ));
        }
        let parts = o
            .get("geometries")
            .and_then(Value::as_array)
            .ok_or_else(|| "a GeometryCollection has geometries".to_string())?;
        return parts.iter().try_for_each(|g| geojson(g, depth + 1));
    }
    let c = o
        .get("coordinates")
        .ok_or_else(|| format!("a {ty} has coordinates"))?;
    let list = |v: &Value| -> Result<Vec<Value>, String> {
        v.as_array()
            .cloned()
            .ok_or_else(|| format!("{ty}: coordinates nest as arrays"))
    };
    match ty {
        "Point" => position(c),
        "MultiPoint" => list(c)?.iter().try_for_each(position),
        "LineString" => line(&list(c)?),
        "MultiLineString" => list(c)?.iter().try_for_each(|l| line(&list(l)?)),
        "Polygon" => polygon(&list(c)?, &list),
        "MultiPolygon" => list(c)?.iter().try_for_each(|p| polygon(&list(p)?, &list)),
        other => Err(format!(
            "{other:?} is not a geometry type ({})",
            TYPES.join(", ")
        )),
    }
}

fn point_of(v: &Value) -> Result<(f64, f64), String> {
    let a = v
        .as_array()
        .ok_or_else(|| "a position is an array [longitude, latitude]".to_string())?;
    if !(2..=4).contains(&a.len()) {
        return Err("a position is [longitude, latitude]".into());
    }
    let n = |i: usize| {
        a[i].as_f64()
            .ok_or_else(|| "a coordinate is a number".to_string())
    };
    let (x, y) = (n(0)?, n(1)?);
    coordinate(x, y)?;
    Ok((x, y))
}

fn position(v: &Value) -> Result<(), String> {
    point_of(v).map(|_| ())
}

fn coordinate(x: f64, y: f64) -> Result<(), String> {
    if !x.is_finite() || !y.is_finite() {
        return Err("a coordinate is a finite number".into());
    }
    if !(-180.0..=180.0).contains(&x) || !(-90.0..=90.0).contains(&y) {
        return Err(format!(
            "[{x}, {y}] is out of range: the longitude within ±180, then the latitude within ±90"
        ));
    }
    Ok(())
}

fn line(points: &[Value]) -> Result<(), String> {
    if points.len() < 2 {
        return Err("a line has at least 2 points".into());
    }
    points.iter().try_for_each(position)
}

fn ring(points: &[(f64, f64)]) -> Result<(), String> {
    if points.len() < 4 {
        return Err("a ring has at least 4 points".into());
    }
    if points.first() != points.last() {
        return Err("a ring is closed: its last point is its first".into());
    }
    Ok(())
}

fn polygon(
    rings: &[Value],
    list: &dyn Fn(&Value) -> Result<Vec<Value>, String>,
) -> Result<(), String> {
    if rings.is_empty() {
        return Err("a polygon has a ring".into());
    }
    for r in rings {
        let points = list(r)?
            .iter()
            .map(point_of)
            .collect::<Result<Vec<_>, _>>()?;
        ring(&points)?;
    }
    Ok(())
}

/// Why a base64 text of a WKB geometry is not one.
pub fn check_wkb_base64(s: &str) -> Result<(), String> {
    let bytes = base64(s).ok_or_else(|| "not base64".to_string())?;
    check_wkb(&bytes)
}

/// Why WKB bytes are not one 2D geometry (the whole input).
pub fn check_wkb(b: &[u8]) -> Result<(), String> {
    let mut r = Reader { b, at: 0 };
    r.geometry(0)?;
    if r.at != b.len() {
        return Err(format!("{} bytes after the geometry", b.len() - r.at));
    }
    Ok(())
}

struct Reader<'a> {
    b: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Result<&[u8], String> {
        let end = self
            .at
            .checked_add(n)
            .filter(|e| *e <= self.b.len())
            .ok_or_else(|| "WKB ends early".to_string())?;
        let out = &self.b[self.at..end];
        self.at = end;
        Ok(out)
    }

    fn u32(&mut self, le: bool) -> Result<u32, String> {
        let x: [u8; 4] = self.take(4)?.try_into().unwrap_or_default();
        Ok(if le {
            u32::from_le_bytes(x)
        } else {
            u32::from_be_bytes(x)
        })
    }

    fn f64(&mut self, le: bool) -> Result<f64, String> {
        let x: [u8; 8] = self.take(8)?.try_into().unwrap_or_default();
        Ok(if le {
            f64::from_le_bytes(x)
        } else {
            f64::from_be_bytes(x)
        })
    }

    /// A count of items each at least `min` bytes long: never more than the bytes left hold.
    fn count(&mut self, le: bool, min: usize) -> Result<usize, String> {
        let n = self.u32(le)? as usize;
        if n.saturating_mul(min) > self.b.len() - self.at {
            return Err("WKB ends early".into());
        }
        Ok(n)
    }

    fn points(&mut self, le: bool) -> Result<Vec<(f64, f64)>, String> {
        let n = self.count(le, 16)?;
        (0..n)
            .map(|_| {
                let (x, y) = (self.f64(le)?, self.f64(le)?);
                coordinate(x, y)?;
                Ok((x, y))
            })
            .collect()
    }

    fn geometry(&mut self, depth: usize) -> Result<(), String> {
        let le = match self.take(1)?[0] {
            0 => false,
            1 => true,
            _ => return Err("not WKB: the byte order is 0 or 1".into()),
        };
        let ty = self.u32(le)?;
        let parts = |r: &mut Self| -> Result<usize, String> { r.count(le, 9) };
        match ty {
            1 => {
                let (x, y) = (self.f64(le)?, self.f64(le)?);
                // an empty point is NaN, NaN
                if !(x.is_nan() && y.is_nan()) {
                    coordinate(x, y)?;
                }
                Ok(())
            }
            2 => {
                let p = self.points(le)?;
                if p.len() == 1 {
                    return Err("a line has at least 2 points".into());
                }
                Ok(())
            }
            3 => {
                let n = self.count(le, 4)?;
                for _ in 0..n {
                    ring(&self.points(le)?)?;
                }
                Ok(())
            }
            4..=7 => {
                if depth >= MAX_NESTING {
                    return Err(format!("geometries nest at most {MAX_NESTING} deep"));
                }
                let n = parts(self)?;
                for _ in 0..n {
                    let at = self.at;
                    self.geometry(depth + 1)?;
                    // a multi-geometry holds its own kind of part
                    if ty != 7 {
                        let le = self.b[at] == 1;
                        let part = &self.b[at + 1..at + 5];
                        let part: [u8; 4] = part.try_into().unwrap_or_default();
                        let part = if le {
                            u32::from_le_bytes(part)
                        } else {
                            u32::from_be_bytes(part)
                        };
                        if part != ty - 3 {
                            return Err(format!(
                                "a multi-geometry of type {ty} holds a part of type {part}"
                            ));
                        }
                    }
                }
                Ok(())
            }
            other => Err(format!(
                "WKB type {other} is not a 2D geometry (1 to 7: point, line, polygon, their multi-forms, a collection)"
            )),
        }
    }
}

/// Standard base64, padded (as protobuf JSON writes bytes), to bytes.
fn base64(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(4) {
        return None;
    }
    let body = s.trim_end_matches('=');
    if s.len() - body.len() > 2 {
        return None;
    }
    let s = body;
    let mut out = Vec::with_capacity(s.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in s.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    (bits < 6).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn geojson_shapes() {
        assert!(check_geojson(&json!({"type": "Point", "coordinates": [-118.24, 34.05]})).is_ok());
        assert!(check_geojson(&json!("{\"type\":\"Point\",\"coordinates\":[-118.24,34.05]}")).is_ok());
        let square = json!({"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 0]]]});
        assert!(check_geojson(&square).is_ok());
        let open = json!({"type": "Polygon", "coordinates": [[[0, 0], [1, 0], [1, 1], [0, 1]]]});
        assert!(check_geojson(&open).unwrap_err().contains("closed"));
        assert!(check_geojson(&json!({"type": "Point", "coordinates": [200, 0]})).is_err());
        assert!(check_geojson(&json!({"type": "Circle", "coordinates": [0, 0]})).is_err());
        assert!(check_geojson(&json!("not json")).is_err());
        assert!(check_geojson(&json!(42)).is_err());
        let gc = json!({"type": "GeometryCollection", "geometries": [{"type": "Point", "coordinates": [1, 2]}]});
        assert!(check_geojson(&gc).is_ok());
    }

    #[test]
    fn wkb_shapes() {
        // POINT(1 2), little-endian
        let mut p = vec![1u8, 1, 0, 0, 0];
        p.extend(1f64.to_le_bytes());
        p.extend(2f64.to_le_bytes());
        assert!(check_wkb(&p).is_ok());
        let b64 = "AQEAAAAAAAAAAADwPwAAAAAAAABA";
        assert!(check_wkb_base64(b64).is_ok());
        assert!(check_wkb(&p[..p.len() - 1]).is_err());
        let mut far = vec![1u8, 1, 0, 0, 0];
        far.extend(181f64.to_le_bytes());
        far.extend(2f64.to_le_bytes());
        assert!(check_wkb(&far).is_err());
        // MULTIPOINT((1 2))
        let mut mp = vec![1u8, 4, 0, 0, 0, 1, 0, 0, 0];
        mp.extend(&p);
        assert!(check_wkb(&mp).is_ok());
        // a count past the bytes is refused, not allocated
        assert!(check_wkb(&[1, 2, 0, 0, 0, 255, 255, 255, 255]).is_err());
        assert!(check_wkb_base64("not base64!").is_err());
        // padded standard base64 only
        assert_eq!(base64("AQ=="), Some(vec![1]));
        assert_eq!(base64("AQ"), None);
        assert_eq!(base64("A==="), None);
        assert_eq!(base64("AQE-"), None);
    }
}

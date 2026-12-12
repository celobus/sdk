//! Spatial conditions and terms of a query over geometry columns (the methods of [`Spatial`]): on the lake
//! (`ctx.lake().query()`, models) and the analytic copy (`ctx.analytics().query()`, analytic views, loads) only; a
//! query of `ctx.query()` with one is refused with `spatial_engine`. A geometry is WGS84, the longitude first;
//! distances and lengths are in metres, areas in square metres, measured on the ellipsoid.
//!
//! ```ignore
//! use celobus_sdk::geo::point;
//! let here = point(-118.2437, 34.0522);
//! let near = ctx.lake().query::<Poi>()
//!     .filter(Poi::category.eq("pharmacy".into()) & Poi::geom.dwithin(&here, 5000.0))
//!     .select((Poi::osm_id, Poi::geom, Poi::geom.distance(&here)))
//!     .order_by(Poi::geom.distance(&here).asc())
//!     .limit(10)
//!     .all()
//!     .await?;                                    // Vec<(i64, Geometry, f64)>
//! ```
//!
//! A join whose condition is one spatial condition between a geometry of an earlier source and one of the joined
//! source is a spatial join: `join_on::<District>(Poi::geom.within(District::geom))`. A view with a spatial node lives
//! in the analytic copy only (read with `ctx.analytics().query()`).
//!
//! A geometry is never a group key nor a plain order term: group by an id, order by a distance, an area or a length.
//! Spatial methods exist on geometry columns only:
//!
//! ```compile_fail
//! # use celobus_sdk::prelude::*;
//! # use celobus_sdk::geo::{Geometry, point};
//! # #[derive(Entity, Clone, Debug)] pub struct Shop { pub id: Id<Shop>, pub name: String, pub at: Geometry }
//! # fn f() {
//! let _ = Shop::name.dwithin(&point(0.0, 0.0), 100.0);  // a text is no geometry (`Shop::at.dwithin` compiles)
//! # }
//! ```

use std::marker::PhantomData;
use std::ops::{BitAnd, BitOr, Not};

use celobus_proto as pb;
use pb::{
    db_condition::Op, query_expr::Node, query_geo::Fn as GeoFnKind, query_spatial::Test, query_term,
};

use super::select::{Free, Has, Item, select_term, value};
use super::terms::{ACol, ColCmp, Column, Cond, Nullable, Nullity, QOrder, Queryable};
use super::view::ViewValue;
use crate::db::Filter;
use crate::error::Result;
use crate::geo::Geometry;
use crate::message::FieldValue;
use crate::ui::Field;

/// A geometry value type: `Geometry`, `Option<Geometry>`; `Num` is a measure of it (`f64`, or `Option<f64>` when the
/// geometry may be absent).
pub trait GeoValue: FieldValue + Nullable {
    type Num: FieldValue + Nullable;
}

impl GeoValue for Geometry {
    type Num = f64;
}

impl GeoValue for Option<Geometry> {
    type Num = Option<f64>;
}

/// A term's nullity from a source of the query: its entity `E`, found in the query's sources (joined inner or left).
pub struct Src<E>(PhantomData<fn() -> E>);
/// A term's nullity from an alias: `N` (inner or left).
pub struct Fixed<N>(PhantomData<fn() -> N>);

fn geo_term(subject: pb::QueryTerm, f: GeoFnKind) -> pb::QueryTerm {
    pb::QueryTerm {
        kind: Some(query_term::Kind::Geo(Box::new(pb::QueryGeo {
            subject: Some(Box::new(subject)),
            r#fn: Some(f),
        }))),
    }
}

fn column_term(c: pb::QueryColumn) -> pb::QueryTerm {
    pb::QueryTerm {
        kind: Some(query_term::Kind::Column(c)),
    }
}

/// A geometry column (`Poi::geom`, an alias's), or a geometry-valued spatial term (`centroid`, `bbox`, `simplify`):
/// what the spatial methods ([`Spatial`]) apply to.
pub trait GeoExpr {
    /// Where the term's nullity comes from (its source).
    #[doc(hidden)]
    type Key;
    /// `Geometry` or `Option<Geometry>`.
    type V: GeoValue;
    #[doc(hidden)]
    fn geo_wire(&self) -> pb::QueryTerm;
}

impl<E: Queryable, V: GeoValue> GeoExpr for Field<E, V> {
    type Key = Src<E>;
    type V = V;
    fn geo_wire(&self) -> pb::QueryTerm {
        column_term(self.wire())
    }
}

impl<E: Queryable, V: GeoValue, N: Nullity> GeoExpr for ACol<E, V, N> {
    type Key = Fixed<N>;
    type V = V;
    fn geo_wire(&self) -> pb::QueryTerm {
        column_term(self.wire())
    }
}

impl<K, V: GeoValue> GeoExpr for GeoFn<K, V> {
    type Key = K;
    type V = V;
    fn geo_wire(&self) -> pb::QueryTerm {
        self.term.clone()
    }
}

/// What a spatial condition or a distance is taken against: another geometry column or term (of the same or another
/// source), or a geometry value (`&point(..)`, a `Geometry`, sent as its GeoJSON text).
pub trait GeoArg {
    #[doc(hidden)]
    fn geo_operand(&self) -> pb::GeoOperand;
}

impl<T: GeoExpr> GeoArg for T {
    fn geo_operand(&self) -> pb::GeoOperand {
        pb::GeoOperand {
            kind: Some(pb::geo_operand::Kind::Term(Box::new(self.geo_wire()))),
        }
    }
}

impl GeoArg for Geometry {
    fn geo_operand(&self) -> pb::GeoOperand {
        pb::GeoOperand {
            kind: Some(pb::geo_operand::Kind::Literal(pb::DbValue {
                kind: Some(pb::db_value::Kind::GeometryGeojson(self.to_geojson())),
            })),
        }
    }
}

impl GeoArg for &Geometry {
    fn geo_operand(&self) -> pb::GeoOperand {
        (*self).geo_operand()
    }
}

/// The spatial conditions and terms of a geometry column or a geometry-valued term.
pub trait Spatial: GeoExpr + Sized {
    /// The two share any point.
    fn intersects(&self, other: impl GeoArg) -> GeoCond {
        GeoCond::new(self.geo_wire(), Test::Intersects(other.geo_operand()))
    }

    /// It holds the other whole.
    fn contains(&self, other: impl GeoArg) -> GeoCond {
        GeoCond::new(self.geo_wire(), Test::Contains(other.geo_operand()))
    }

    /// It lies whole inside the other.
    fn within(&self, other: impl GeoArg) -> GeoCond {
        GeoCond::new(self.geo_wire(), Test::Within(other.geo_operand()))
    }

    /// It is within `metres` (> 0, at most 20,037,509: half the equator) of the other.
    fn dwithin(&self, other: impl GeoArg, metres: impl Into<f64>) -> GeoCond {
        GeoCond::new(
            self.geo_wire(),
            Test::Dwithin(pb::GeoDistance {
                other: Some(other.geo_operand()),
                metres: metres.into(),
            }),
        )
    }

    /// It meets the box of longitudes `west` to `east` and latitudes `south` to `north` (degrees; `west` > `east` is a
    /// box across ±180): the visible area of a map.
    fn in_box(&self, west: f64, south: f64, east: f64, north: f64) -> GeoCond {
        GeoCond::new(
            self.geo_wire(),
            Test::InBox(pb::GeoBox {
                west,
                south,
                east,
                north,
            }),
        )
    }

    /// The shortest distance to the other, in metres.
    fn distance(&self, other: impl GeoArg) -> GeoFn<Self::Key, <Self::V as GeoValue>::Num> {
        GeoFn::new(geo_term(
            self.geo_wire(),
            GeoFnKind::Distance(Box::new(other.geo_operand())),
        ))
    }

    /// Its area in square metres (0 for a point or a line).
    fn area(&self) -> GeoFn<Self::Key, <Self::V as GeoValue>::Num> {
        GeoFn::new(geo_term(self.geo_wire(), GeoFnKind::Area(pb::GeoUnit {})))
    }

    /// Its length in metres (a line's; a polygon's perimeter).
    fn length(&self) -> GeoFn<Self::Key, <Self::V as GeoValue>::Num> {
        GeoFn::new(geo_term(self.geo_wire(), GeoFnKind::Length(pb::GeoUnit {})))
    }

    /// Its centre of mass, a point.
    fn centroid(&self) -> GeoFn<Self::Key, Self::V> {
        GeoFn::new(geo_term(
            self.geo_wire(),
            GeoFnKind::Centroid(pb::GeoUnit {}),
        ))
    }

    /// Its bounding box, a polygon.
    fn bbox(&self) -> GeoFn<Self::Key, Self::V> {
        GeoFn::new(geo_term(self.geo_wire(), GeoFnKind::Bbox(pb::GeoUnit {})))
    }

    /// It simplified to a tolerance of `metres` (> 0), keeping its topology: for drawing (a map's `regions` layer).
    fn simplify(&self, metres: impl Into<f64>) -> GeoFn<Self::Key, Self::V> {
        GeoFn::new(geo_term(
            self.geo_wire(),
            GeoFnKind::Simplify(metres.into()),
        ))
    }
}

impl<T: GeoExpr> Spatial for T {}

/// A spatial term of value `V`: a measure (`distance`, `area`, `length`: `f64`) or a geometry (`centroid`, `bbox`,
/// `simplify`). Selected, a column of a view, a model or a load; a measure is ordered by and compared; a geometry is
/// the subject or the other of a spatial method.
pub struct GeoFn<K, V> {
    pub(crate) term: pb::QueryTerm,
    _p: PhantomData<fn() -> (K, V)>,
}

impl<K, V> Clone for GeoFn<K, V> {
    fn clone(&self) -> Self {
        Self {
            term: self.term.clone(),
            _p: PhantomData,
        }
    }
}

impl<K, V> GeoFn<K, V> {
    fn new(term: pb::QueryTerm) -> Self {
        Self {
            term,
            _p: PhantomData,
        }
    }
}

/// A measure: `f64`, or `Option<f64>`.
pub trait Measure: FieldValue {}
impl Measure for f64 {}
impl Measure for Option<f64> {}

impl<K, V: Measure> GeoFn<K, V> {
    fn compare(&self, op: Op, v: f64) -> Cond {
        Cond::expr(Node::Compare(pb::QueryCompare {
            left: Some(self.term.clone()),
            op: op as i32,
            values: vec![pb::DbValue {
                kind: Some(pb::db_value::Kind::DoubleValue(v)),
            }],
            right: None,
        }))
    }

    pub fn lt(&self, v: impl Into<f64>) -> Cond {
        self.compare(Op::Lt, v.into())
    }
    pub fn le(&self, v: impl Into<f64>) -> Cond {
        self.compare(Op::Le, v.into())
    }
    pub fn gt(&self, v: impl Into<f64>) -> Cond {
        self.compare(Op::Gt, v.into())
    }
    pub fn ge(&self, v: impl Into<f64>) -> Cond {
        self.compare(Op::Ge, v.into())
    }

    /// Ordered by it, the smallest first (the nearest first, for a distance).
    pub fn asc(&self) -> QOrder {
        QOrder(pb::QueryOrder {
            term: Some(self.term.clone()),
            desc: false,
            nulls_first: false,
        })
    }

    pub fn desc(&self) -> QOrder {
        QOrder(pb::QueryOrder {
            term: Some(self.term.clone()),
            desc: true,
            nulls_first: false,
        })
    }
}

impl<S, I, E: Queryable, V: Nullable> Item<S, I> for GeoFn<Src<E>, V>
where
    S: Has<E, I>,
{
    type Out = <<S as Has<E, I>>::N as Nullity>::Wrap<V>;
    fn item(&self) -> pb::QuerySelect {
        select_term(self.term.clone())
    }
    fn read(v: &serde_json::Value, path: &str) -> Result<Self::Out> {
        value(v, path)
    }
}

impl<S, N: Nullity, V: Nullable> Item<S, Free> for GeoFn<Fixed<N>, V> {
    type Out = N::Wrap<V>;
    fn item(&self) -> pb::QuerySelect {
        select_term(self.term.clone())
    }
    fn read(v: &serde_json::Value, path: &str) -> Result<Self::Out> {
        value(v, path)
    }
}

impl<K, V> ViewValue for GeoFn<K, V> {
    type V = V;
    fn select(&self) -> pb::QuerySelect {
        select_term(self.term.clone())
    }
}

/// A spatial condition: a condition of `filter` and `having` (combined with `&`, `|`, `!`), or the condition of a
/// spatial join (`join_on`, `left_join_on`).
#[derive(Clone, Debug)]
pub struct GeoCond(pub(crate) pb::QuerySpatial);

impl GeoCond {
    fn new(subject: pb::QueryTerm, test: Test) -> Self {
        GeoCond(pb::QuerySpatial {
            subject: Some(subject),
            test: Some(test),
        })
    }
}

impl From<GeoCond> for Cond {
    fn from(c: GeoCond) -> Cond {
        Cond::expr(Node::Spatial(c.0))
    }
}

impl<R: Into<Cond>> BitAnd<R> for GeoCond {
    type Output = Cond;
    fn bitand(self, rhs: R) -> Cond {
        Cond::from(self) & rhs
    }
}

impl<R: Into<Cond>> BitOr<R> for GeoCond {
    type Output = Cond;
    fn bitor(self, rhs: R) -> Cond {
        Cond::from(self) | rhs
    }
}

impl Not for GeoCond {
    type Output = Cond;
    fn not(self) -> Cond {
        !Cond::from(self)
    }
}

impl<E: Queryable> BitAnd<GeoCond> for Filter<E> {
    type Output = Cond;
    fn bitand(self, rhs: GeoCond) -> Cond {
        Cond::from(self) & rhs
    }
}

impl<E: Queryable> BitOr<GeoCond> for Filter<E> {
    type Output = Cond;
    fn bitor(self, rhs: GeoCond) -> Cond {
        Cond::from(self) | rhs
    }
}

/// What a join is made on: two equal columns (`eq_col`), or a spatial condition between a geometry of the joined
/// source and one of an earlier source (a spatial join).
pub trait JoinOn {
    #[doc(hidden)]
    fn join_on(self) -> On;
}

#[doc(hidden)]
pub enum On {
    Columns(ColCmp),
    Spatial(pb::QuerySpatial),
}

impl JoinOn for ColCmp {
    fn join_on(self) -> On {
        On::Columns(self)
    }
}

impl JoinOn for GeoCond {
    fn join_on(self) -> On {
        On::Spatial(self.0)
    }
}

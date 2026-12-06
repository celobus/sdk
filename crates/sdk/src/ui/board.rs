//! Catalog revision 5: the board [`kanban`], the [`gallery`],
//! the drop values of [`moved`] and [`column_field`], and covers on the places a record is drawn (`.cover(..)` on a
//! list, a row view, a record header, a card; `.with_cover(..)` on a table's first column; a map's
//! [`MapLayerB::cover`] with its popup).
//!
//! ```ignore
//! let deals = s.query("deals", Query::call(list_deals).rows(ListDealsReply::deals).paged().follow(DEALS));
//! let move_deal = s.row_action("move_deal", &deals, |a, r| a
//!     .call(move_deal, |c| c.arg(MoveDealRequest::id, r.get(Deal::id))
//!         .arg(MoveDealRequest::stage, moved::column(Deal::stage))
//!         .arg(MoveDealRequest::before, moved::before(Deal::id)))
//!     .on_error(|e| e.toast_error()));
//! kanban(&deals, Deal::id)
//!     .columns(Deal::stage, [
//!         column(Stage::Lead, "Lead").collapsed(),
//!         column(Stage::Proposal, "Proposal").limit(5),
//!         column(Stage::Won, "Won").tone(Tone::Ok).no_add()
//!             .accepts(|r: Row<Deal>| r.get(Deal::signed).eq(true), "Needs a signed quote."),
//!     ])
//!     .card(|c| c.title(Deal::title).money(Deal::amount, Deal::currency).cover(Deal::cover))
//!     .open(&open_deal).moves(&move_deal)
//! ```

use std::marker::PhantomData;

use super::*;
use celobus_descriptor::ui as d;

// ---------------------------------------------------------------------------------------------- drop values

/// Where a card, an image or a file was dropped: values a board's `move` (`column`, `lane`, `before`, `after`,
/// `index`), its `add` and its rules (`column`, `lane`), a gallery's `reorder` (`before`, `after`, `index`) and a file
/// store's `move`, `upload` and `new_folder` (`folder`) read. Each takes the field whose type it has.
pub mod moved {
    use super::*;

    /// The target column's value; `by` is the board's column field (`moved::column(Deal::stage)`).
    pub fn column<R, T>(_by: Field<R, T>) -> Val<T> {
        Val::raw(Value::Move(d::MoveField::Column))
    }

    /// The target lane's value; `by` is the board's lane field.
    pub fn lane<R, T>(_by: Field<R, T>) -> Val<T> {
        Val::raw(Value::Move(d::MoveField::Lane))
    }

    /// The key of the card (or image) it now sits after; empty at the start. `key` is the key field.
    pub fn before<R, T>(_key: Field<R, T>) -> Val<T> {
        Val::raw(Value::Move(d::MoveField::Before))
    }

    /// The key of the card (or image) it now sits before; empty at the end. `key` is the key field.
    pub fn after<R, T>(_key: Field<R, T>) -> Val<T> {
        Val::raw(Value::Move(d::MoveField::After))
    }

    /// Its 0-based place among the loaded cards (or images) where it landed.
    pub fn index() -> Val<i32> {
        Val::raw(Value::Move(d::MoveField::Index))
    }

    /// A file store's target folder (catalog 6): the key of the folder row or crumb the items were dropped on or
    /// Move to picked (`move`), the folder the files go to (`upload`) or the open folder (`new_folder`); empty for
    /// the root. `key` is the store's key field (`moved::folder(Doc::id)`).
    pub fn folder<R, T>(_key: Field<R, T>) -> Val<T> {
        Val::raw(Value::Move(d::MoveField::Folder))
    }
}

/// A field of the target column's row, in a board's rules when its columns come from a query
/// (`column_field(StageRow::needs_quote)`).
pub fn column_field<S, T>(f: Field<S, T>) -> Val<T> {
    Val::raw(Value::Column(f.name.into()))
}

// ---------------------------------------------------------------------------------------------- covers

fn icon_fallback(icon: &str) -> Option<d::CoverFallback> {
    Some(d::CoverFallback {
        icon: Some(icon.into()),
        initials: false,
    })
}

fn initials_fallback() -> Option<d::CoverFallback> {
    Some(d::CoverFallback {
        icon: None,
        initials: true,
    })
}

impl<R> TableB<R> {
    /// The row's image before the value of the column just added, which must be the first: a single `File` row
    /// field (catalog 5).
    pub fn with_cover<T: OneFile>(mut self, f: Field<R, T>) -> Self {
        if let Some(c) = self.t.columns.last_mut() {
            c.cover = Some(f.name.into());
        }
        self
    }

    /// Where the cover has no image: this icon of the kit (absent: `image`).
    pub fn cover_icon(mut self, icon: &str) -> Self {
        if let Some(c) = self.t.columns.iter_mut().find(|c| c.cover.is_some()) {
            c.cover_fallback = icon_fallback(icon);
        }
        self
    }

    /// Where the cover has no image: the initials of the row's title.
    pub fn cover_initials(mut self) -> Self {
        if let Some(c) = self.t.columns.iter_mut().find(|c| c.cover.is_some()) {
            c.cover_fallback = initials_fallback();
        }
        self
    }
}

impl<R> ListB<R> {
    /// The row's image: a single `File` row field (catalog 5).
    pub fn cover<T: OneFile>(mut self, f: Field<R, T>) -> Self {
        self.l.cover = Some(f.name.into());
        self
    }

    /// Where the cover has no image: this icon of the kit (absent: `image`).
    pub fn cover_icon(mut self, icon: &str) -> Self {
        self.l.cover_fallback = icon_fallback(icon);
        self
    }

    /// Where the cover has no image: the initials of the row's title.
    pub fn cover_initials(mut self) -> Self {
        self.l.cover_fallback = initials_fallback();
        self
    }
}

impl<R> RowViewB<R> {
    /// The row's image: a single `File` row field (catalog 5).
    pub fn cover<T: OneFile>(mut self, f: Field<R, T>) -> Self {
        self.0.cover = Some(f.name.into());
        self
    }

    /// Where the cover has no image: this icon of the kit (absent: `image`).
    pub fn cover_icon(mut self, icon: &str) -> Self {
        self.0.cover_fallback = icon_fallback(icon);
        self
    }

    /// Where the cover has no image: the initials of the title.
    pub fn cover_initials(mut self) -> Self {
        self.0.cover_fallback = initials_fallback();
        self
    }
}

impl RecordHeaderB {
    /// The record's image: a value holding a single `File` (`q.field(Property::cover)`; catalog 5).
    pub fn cover<T: OneFile>(mut self, v: Val<T>) -> Self {
        self.0.cover = Some(v.v);
        self
    }

    /// Where the cover has no image: this icon of the kit (absent: `image`).
    pub fn cover_icon(mut self, icon: &str) -> Self {
        self.0.cover_fallback = icon_fallback(icon);
        self
    }

    /// Where the cover has no image: the initials of the title.
    pub fn cover_initials(mut self) -> Self {
        self.0.cover_fallback = initials_fallback();
        self
    }
}

impl<R> MapLayerB<R> {
    /// A single `File` field: the place's image in its popup (a `points` layer; catalog 5).
    pub fn cover<T: OneFile>(self, f: Field<R, T>) -> Self {
        self.field("cover", f)
    }

    /// A popup over a picked place (a `points` layer; catalog 5): its cover, this title, a subtitle and Open.
    pub fn popup<T>(mut self, title: Field<R, T>) -> Self {
        self.l.popup = Some(d::MapPopup {
            title: title.name.into(),
            subtitle: None,
            open: None,
            cover_fallback: None,
        });
        self
    }

    fn popup_mut(&mut self) -> &mut d::MapPopup {
        self.l
            .popup
            .as_mut()
            .expect("declare the popup first: .popup(title)")
    }

    /// The popup's line under its title.
    pub fn popup_subtitle<T>(mut self, f: Field<R, T>) -> Self {
        self.popup_mut().subtitle = Some(f.name.into());
        self
    }

    /// The popup's Open button runs this action with the place's row.
    pub fn popup_open(mut self, a: &ActionRef) -> Self {
        self.popup_mut().open = Some(a.0.clone());
        self
    }

    /// Where the popup's cover has no image: this icon of the kit (absent: `image`).
    pub fn popup_cover_icon(mut self, icon: &str) -> Self {
        self.popup_mut().cover_fallback = icon_fallback(icon);
        self
    }

    /// Where the popup's cover has no image: the initials of its title.
    pub fn popup_cover_initials(mut self) -> Self {
        self.popup_mut().cover_fallback = initials_fallback();
        self
    }
}

// ---------------------------------------------------------------------------------------------- kanban

/// A value a column or a lane holds: an enum's value, a string, a bool, a number.
pub trait GroupValue {
    fn group_value(&self) -> Json;
}

impl<T: FieldValue> GroupValue for T {
    fn group_value(&self) -> Json {
        self.encode()
    }
}

impl GroupValue for &str {
    fn group_value(&self) -> Json {
        Json::String((*self).into())
    }
}

/// A listed column (or lane) of a board: [`column`], [`lane`].
pub struct GroupB(d::Group);

/// A column of a board: a value of its column field and the column's name.
pub fn column(value: impl GroupValue, label: impl Into<Txt>) -> GroupB {
    GroupB(d::Group {
        value: value.group_value(),
        label: txt(label),
        tone: None,
        collapsed: false,
        limit: None,
        add: None,
        accepts: vec![],
    })
}

/// A lane of a board: a value of its lane field and the lane's name (a lane takes `tone` and `collapsed`).
pub fn lane(value: impl GroupValue, label: impl Into<Txt>) -> GroupB {
    column(value, label)
}

impl GroupB {
    /// The head's mark.
    pub fn tone(mut self, tone: Tone) -> Self {
        self.0.tone = Some(tone);
        self
    }

    /// Drawn folded (a narrow rail with its name and count) until the viewer opens it.
    pub fn collapsed(mut self) -> Self {
        self.0.collapsed = true;
        self
    }

    /// A column meant to hold at most `max` cards: past it, the head shows the excess (`6 / 5`).
    pub fn limit(mut self, max: u32) -> Self {
        self.0.limit = Some(d::GroupLimit {
            max,
            mode: d::LimitMode::Warn,
        });
        self
    }

    /// A column that holds at most `max` cards: once full it refuses drops and its `+`.
    pub fn limit_block(mut self, max: u32) -> Self {
        self.0.limit = Some(d::GroupLimit {
            max,
            mode: d::LimitMode::Block,
        });
        self
    }

    /// No `+` in this column, though the board has `add`.
    pub fn no_add(mut self) -> Self {
        self.0.add = Some(false);
        self
    }

    /// A rule a drop into this column must pass: `when` reads the card (`r.get(..)`, as it is now) and
    /// `moved::lane(..)`; `reason` is shown on the column when it fails.
    pub fn accepts<R>(mut self, when: impl FnOnce(Row<R>) -> Cond, reason: impl Into<Txt>) -> Self {
        self.0.accepts.push(d::Accept {
            when: when(Row::new()).0,
            reason: txt(reason),
        });
        self
    }
}

/// Columns (or lanes) read from a query: [`columns_from`], [`lanes_from`].
pub struct GroupsFromB<S>(d::GroupsFrom, PhantomData<fn() -> S>);

/// The columns as the rows of a query (stages the plugin's members define): each row's `value` (of the board's
/// column field) and `label`.
pub fn columns_from<Resp, S, V, L>(
    q: &Q<Resp, S>,
    value: Field<S, V>,
    label: Field<S, L>,
) -> GroupsFromB<S> {
    GroupsFromB(
        d::GroupsFrom {
            query: q.name.clone(),
            value: value.name.into(),
            label: label.name.into(),
            tone: None,
            order: None,
            collapsed: None,
            limit: None,
            limit_mode: None,
            add: None,
        },
        PhantomData,
    )
}

/// The lanes as the rows of a query: each row's `value` (of the board's lane field) and `label`.
pub fn lanes_from<Resp, S, V, L>(
    q: &Q<Resp, S>,
    value: Field<S, V>,
    label: Field<S, L>,
) -> GroupsFromB<S> {
    columns_from(q, value, label)
}

impl<S> GroupsFromB<S> {
    /// A string field holding a tone's name (`ok`, `attention`, `danger`, `neutral`).
    pub fn tone(mut self, f: Field<S, String>) -> Self {
        self.0.tone = Some(f.name.into());
        self
    }

    /// An int field the columns are sorted by (else the rows' order).
    pub fn order<T>(mut self, f: Field<S, T>) -> Self {
        self.0.order = Some(f.name.into());
        self
    }

    /// A bool field: drawn folded.
    pub fn collapsed(mut self, f: Field<S, bool>) -> Self {
        self.0.collapsed = Some(f.name.into());
        self
    }

    /// Columns only: an int field, the most cards the column is meant to hold (0: no limit).
    pub fn limit<T>(mut self, f: Field<S, T>) -> Self {
        self.0.limit = Some(f.name.into());
        self
    }

    /// Columns only: a string field, `warn` (the default) or `block`.
    pub fn limit_mode(mut self, f: Field<S, String>) -> Self {
        self.0.limit_mode = Some(f.name.into());
        self
    }

    /// Columns only: a bool field; the column offers `+` only when it is true.
    #[allow(clippy::should_implement_trait)] // the document's name: `add`
    pub fn add(mut self, f: Field<S, bool>) -> Self {
        self.0.add = Some(f.name.into());
        self
    }
}

/// A board's card: row fields of `R`; the client lays it out.
pub struct KanbanCardB<R>(d::KanbanCard, PhantomData<fn() -> R>);

impl<R> KanbanCardB<R> {
    /// The card's title.
    pub fn title<T>(mut self, f: Field<R, T>) -> Self {
        self.0.title = f.name.into();
        self
    }

    /// The line under the title.
    pub fn subtitle<T>(mut self, f: Field<R, T>) -> Self {
        self.0.subtitle = Some(f.name.into());
        self
    }

    fn push(mut self, f: &str, format: Option<Format>) -> Self {
        self.0.fields.push(d::CardField {
            field: f.into(),
            format,
        });
        self
    }

    /// A field as text (at most 4 fields).
    pub fn field<T>(self, f: Field<R, T>) -> Self {
        self.push(f.name, None)
    }

    /// A field in a format of the kit.
    pub fn field_as<T>(self, f: Field<R, T>, format: Format) -> Self {
        self.push(f.name, Some(format))
    }

    /// A decimal amount in the currency of another field of the row.
    pub fn money<T>(self, f: Field<R, T>, currency: Field<R, String>) -> Self {
        let format = Format::Money {
            currency: Some(currency.name.into()),
            code: None,
        };
        self.push(f.name, Some(format))
    }

    /// A decimal amount in this ISO 4217 currency.
    pub fn money_in<T>(self, f: Field<R, T>, code: &str) -> Self {
        let format = Format::Money {
            currency: None,
            code: Some(code.into()),
        };
        self.push(f.name, Some(format))
    }

    /// An enum field as a status chip with a tone per value (at most 3 badges).
    pub fn status<E: crate::message::Enum>(
        mut self,
        f: Field<R, E>,
        tones: impl IntoIterator<Item = (E, Tone)>,
    ) -> Self {
        self.0.badges.push(d::StatusField {
            field: f.name.into(),
            tones: tones
                .into_iter()
                .map(|(e, t)| (e.as_str().to_string(), t))
                .collect(),
        });
        self
    }

    /// A field as a chip (a list of strings as tags; at most 3 badges).
    pub fn badge<T>(mut self, f: Field<R, T>) -> Self {
        self.0.badges.push(d::StatusField {
            field: f.name.into(),
            tones: BTreeMap::new(),
        });
        self
    }

    /// A member id, drawn as their avatar.
    pub fn member<T>(mut self, f: Field<R, T>) -> Self {
        self.0.member = Some(f.name.into());
        self
    }

    /// A picture URL or initials, drawn as an avatar.
    pub fn avatar<T>(mut self, f: Field<R, T>) -> Self {
        self.0.avatar = Some(f.name.into());
        self
    }

    /// A bool field of the card: whether the member may change it (the plugin answers it per row, e.g. the deal's
    /// owner or a manager). Unless it is true, the card does not move (no drag, Move to) and its menu keeps only
    /// the items whose action calls and opens nothing.
    pub fn editable(mut self, f: Field<R, bool>) -> Self {
        self.0.editable = Some(f.name.into());
        self
    }

    /// The card's image: a single `File` field.
    pub fn cover<T: OneFile>(mut self, f: Field<R, T>) -> Self {
        self.0.cover = Some(f.name.into());
        self
    }

    /// Where the cover has no image: this icon of the kit (absent: `image`).
    pub fn cover_icon(mut self, icon: &str) -> Self {
        self.0.cover_fallback = icon_fallback(icon);
        self
    }

    /// Where the cover has no image: the initials of the card's title.
    pub fn cover_initials(mut self) -> Self {
        self.0.cover_fallback = initials_fallback();
        self
    }
}

/// A board being built over rows of type `R`: [`kanban`].
pub struct KanbanB<R> {
    k: d::Kanban,
    _r: PhantomData<fn() -> R>,
}

/// A board (catalog 5): the rows of a `read_only` query as cards, `key` the field that names a card. Give it its
/// columns (`.columns(..)` or `.columns_from(..)`) and its card (`.card(..)`); `.moves(..)` makes it a board
/// cards are moved on.
pub fn kanban<Resp, R, K>(q: &Q<Resp, R>, key: Field<R, K>) -> KanbanB<R> {
    KanbanB {
        k: d::Kanban {
            query: q.name.clone(),
            key: key.name.into(),
            columns: d::Groups {
                by: String::new(),
                list: vec![],
                from: None,
                fixed: false,
            },
            lanes: None,
            accepts: vec![],
            totals: None,
            page: None,
            card: d::KanbanCard::default(),
            open: None,
            r#move: None,
            add: None,
            menu: vec![],
            empty: None,
            editable: None,
        },
        _r: PhantomData,
    }
}

impl<R> KanbanB<R> {
    /// The columns, listed in order: `by` is the card's field whose value puts it in a column.
    pub fn columns<T>(
        mut self,
        by: Field<R, T>,
        columns: impl IntoIterator<Item = GroupB>,
    ) -> Self {
        self.k.columns = d::Groups {
            by: by.name.into(),
            list: columns.into_iter().map(|g| g.0).collect(),
            from: None,
            fixed: false,
        };
        self
    }

    /// The columns from a query's rows: `by` is the card's field whose value puts it in a column.
    pub fn columns_from<T, S>(mut self, by: Field<R, T>, from: GroupsFromB<S>) -> Self {
        self.k.columns = d::Groups {
            by: by.name.into(),
            list: vec![],
            from: Some(from.0),
            fixed: false,
        };
        self
    }

    fn set_lanes(&mut self, g: d::Groups) {
        let fixed = self.k.lanes.as_ref().is_some_and(|l| l.fixed);
        self.k.lanes = Some(d::Groups { fixed, ..g });
    }

    /// Swimlanes, listed in order: `by` is the card's second field, each value a band across the columns.
    pub fn lanes<T>(mut self, by: Field<R, T>, lanes: impl IntoIterator<Item = GroupB>) -> Self {
        self.set_lanes(d::Groups {
            by: by.name.into(),
            list: lanes.into_iter().map(|g| g.0).collect(),
            from: None,
            fixed: false,
        });
        self
    }

    /// Swimlanes from a query's rows.
    pub fn lanes_from<T, S>(mut self, by: Field<R, T>, from: GroupsFromB<S>) -> Self {
        self.set_lanes(d::Groups {
            by: by.name.into(),
            list: vec![],
            from: Some(from.0),
            fixed: false,
        });
        self
    }

    /// Cards never change lane: a drop moves them between the columns of their own lane (declare the lanes
    /// first).
    pub fn fixed_lanes(mut self) -> Self {
        if let Some(l) = self.k.lanes.as_mut() {
            l.fixed = true;
        }
        self
    }

    /// A rule every target column applies to a drop: `when` reads the card (`r.get(..)`), `moved::column(..)`,
    /// `moved::lane(..)` and, with columns from a query, `column_field(..)`; `reason` is shown where it fails.
    pub fn accepts(mut self, when: impl FnOnce(Row<R>) -> Cond, reason: impl Into<Txt>) -> Self {
        self.k.accepts.push(d::Accept {
            when: when(Row::new()).0,
            reason: txt(reason),
        });
        self
    }

    /// The column heads' numbers from a query with one row per column: its `value` and `count`.
    pub fn totals<Resp, T, V, C>(
        mut self,
        q: &Q<Resp, T>,
        value: Field<T, V>,
        count: Field<T, C>,
    ) -> Self {
        self.k.totals = Some(d::KanbanTotals {
            query: q.name.clone(),
            value: value.name.into(),
            count: count.name.into(),
            sum: None,
            format: None,
        });
        self
    }

    fn totals_with(mut self, sum: &str, format: Option<Format>) -> Self {
        let t = self
            .k
            .totals
            .as_mut()
            .expect("declare the totals first: .totals(q, value, count)");
        t.sum = Some(sum.into());
        t.format = format;
        self
    }

    /// A sum per column in the totals' rows, as a number.
    pub fn totals_sum<T, S>(self, sum: Field<T, S>) -> Self {
        self.totals_with(sum.name, None)
    }

    /// A sum per column in the totals' rows, an amount in this ISO 4217 currency.
    pub fn totals_money_in<T, S>(self, sum: Field<T, S>, code: &str) -> Self {
        let format = Format::Money {
            currency: None,
            code: Some(code.into()),
        };
        self.totals_with(sum.name, Some(format))
    }

    /// A sum per column in the totals' rows, an amount in the currency of another field of those rows.
    pub fn totals_money<T, S>(self, sum: Field<T, S>, currency: Field<T, String>) -> Self {
        let format = Format::Money {
            currency: Some(currency.name.into()),
            code: None,
        };
        self.totals_with(sum.name, Some(format))
    }

    /// Per-column reads of the `paged` query: `arg`, a field of its request, gets the column's value; `size` cards
    /// a page (1 to 100).
    pub fn page_by<Req, T>(mut self, arg: Field<Req, T>, size: u32) -> Self {
        self.k.page = Some(d::KanbanPage {
            arg: arg.name.into(),
            size,
        });
        self
    }

    /// The card: `|c| c.title(Deal::title).subtitle(..).money(..).cover(..)`.
    pub fn card(mut self, f: impl FnOnce(KanbanCardB<R>) -> KanbanCardB<R>) -> Self {
        self.k.card = f(KanbanCardB(d::KanbanCard::default(), PhantomData)).0;
        self
    }

    /// What a click or Enter on a card runs, with the card's row.
    pub fn open(mut self, a: &ActionRef) -> Self {
        self.k.open = Some(a.0.clone());
        self
    }

    /// What a drop runs, with the card's row and [`moved`]'s values; without it the board is read-only. A move
    /// that needs input (a reason, an assignee) is a move by dialog: an action that calls nothing and ends by
    /// opening an overlay with the move values as its params
    /// (`a.open(MOVE_LEAD, |o| o.arg(MoveParams::stage, moved::column(Lead::stage)))`). The card stays where it was
    /// dropped while the overlay is open; a call of the overlay's action that succeeds before it closes makes the
    /// move, and anything else (Cancel, Esc, a refusal) puts the card back.
    pub fn moves(mut self, a: &ActionRef) -> Self {
        self.k.r#move = Some(a.0.clone());
        self
    }

    /// A `+` in each column (and lane) runs this; `moved::column(..)` and `moved::lane(..)` say where.
    #[allow(clippy::should_implement_trait)] // the document's name: `add`
    pub fn add(mut self, a: &ActionRef) -> Self {
        self.k.add = Some(a.0.clone());
        self
    }

    /// The card's `…` menu (Move to is the client's own).
    pub fn menu<I: IntoIterator<Item = d::MenuItem>>(
        mut self,
        f: impl FnOnce(Row<R>) -> I,
    ) -> Self {
        self.k.menu = f(Row::new()).into_iter().collect();
        self
    }

    /// What an empty column says.
    pub fn empty(mut self, t: impl Into<Txt>) -> Self {
        self.k.empty = Some(txt(t));
        self
    }

    /// Whether the member may change the board: a bool value (a field of an answer, `q.field(Deal::can_edit)`;
    /// a param; [`caller_has_role`]). Unless it is true, the board is read-only: no drag, Move to or `+`, and the
    /// card's menu keeps only the items whose action calls and opens nothing. The endpoints still decide; this
    /// spares a member controls they may not use. Per card: [`KanbanCardB::editable`].
    pub fn editable(mut self, v: impl IntoVal<bool>) -> Self {
        self.k.editable = Some(v.into_value());
        self
    }
}

impl<R> From<KanbanB<R>> for N {
    fn from(k: KanbanB<R>) -> N {
        N::of(Kind::Kanban(k.k))
    }
}

// ---------------------------------------------------------------------------------------------- gallery

/// A gallery being built over rows of type `R`: [`gallery`].
pub struct GalleryB<R> {
    g: d::Gallery,
    _r: PhantomData<fn() -> R>,
}

/// A record's images (catalog 5): the rows of a `read_only` query, `key` the field naming an image, `file` its
/// single `File`. The client shows them and its viewer; every write is one of the plugin's actions.
pub fn gallery<Resp, R, K, F: OneFile>(
    q: &Q<Resp, R>,
    key: Field<R, K>,
    file: Field<R, F>,
) -> GalleryB<R> {
    GalleryB {
        g: d::Gallery {
            query: q.name.clone(),
            key: key.name.into(),
            file: file.name.into(),
            caption: None,
            cover: None,
            upload: None,
            reorder: None,
            actions: vec![],
            empty: None,
            help: None,
            editable: None,
        },
        _r: PhantomData,
    }
}

impl<R> GalleryB<R> {
    /// A string field: the image's caption.
    pub fn caption(mut self, f: Field<R, String>) -> Self {
        self.g.caption = Some(f.name.into());
        self
    }

    /// A bool field marking the cover, drawn first as a large tile.
    pub fn cover(mut self, f: Field<R, bool>) -> Self {
        self.g.cover = Some(d::GalleryCover {
            field: f.name.into(),
            action: None,
            label: None,
        });
        self
    }

    fn cover_mut(&mut self) -> &mut d::GalleryCover {
        self.g
            .cover
            .as_mut()
            .expect("declare the cover field first: .cover(field)")
    }

    /// The action the client's Set as cover control runs, with the image's row.
    pub fn cover_action(mut self, a: &ActionRef) -> Self {
        self.cover_mut().action = Some(a.0.clone());
        self
    }

    /// The Set as cover control's label.
    pub fn cover_label(mut self, t: impl Into<Txt>) -> Self {
        self.cover_mut().label = Some(txt(t));
        self
    }

    /// Uploads: each file goes up as it is picked, then `a` runs once with their ids in `files`, a `File` or
    /// `Vec<File>` field of the request of its first call.
    pub fn upload<Req, T>(mut self, a: &ActionRef, files: Field<Req, T>) -> Self {
        self.g.upload = Some(d::GalleryUpload {
            action: a.0.clone(),
            files: files.name.into(),
            label: None,
        });
        self
    }

    /// The upload button's label (declare the upload first).
    pub fn upload_label(mut self, t: impl Into<Txt>) -> Self {
        if let Some(u) = self.g.upload.as_mut() {
            u.label = Some(txt(t));
        }
        self
    }

    /// What a drop in a new place runs, with the image's row and `moved::before(..)`, `after(..)`, `index()`.
    pub fn reorder(mut self, a: &ActionRef) -> Self {
        self.g.reorder = Some(a.0.clone());
        self
    }

    /// The plugin's actions on an image (`menu_item(..)`, at most 8): the tile's menu and the viewer's bar.
    pub fn actions<I: IntoIterator<Item = d::MenuItem>>(
        mut self,
        f: impl FnOnce(Row<R>) -> I,
    ) -> Self {
        self.g.actions = f(Row::new()).into_iter().collect();
        self
    }

    /// What an empty gallery says.
    pub fn empty(mut self, t: impl Into<Txt>) -> Self {
        self.g.empty = Some(txt(t));
        self
    }

    /// A line under the grid.
    pub fn help(mut self, t: impl Into<Txt>) -> Self {
        self.g.help = Some(txt(t));
        self
    }

    /// Whether the member may change the images: a bool value (a field of an answer, a param,
    /// [`caller_has_role`]). Unless it is true, the gallery is read-only: no upload, reorder or Set as cover, and
    /// only the actions that call and open nothing; the viewer and Download stay.
    pub fn editable(mut self, v: impl IntoVal<bool>) -> Self {
        self.g.editable = Some(v.into_value());
        self
    }
}

impl<R> From<GalleryB<R>> for N {
    fn from(g: GalleryB<R>) -> N {
        N::of(Kind::Gallery(g.g))
    }
}

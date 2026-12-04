//! Catalog revision 5: the board (`kanban`), the `gallery`, covers and a map's popup.

use serde_json::{Value, json};

use crate::ui_check::requirements;
use crate::*;

fn f(name: &str, n: u32, ty: &str) -> Value {
    json!({ "name": name, "number": n, "type": ty })
}

fn rep(name: &str, n: u32, ty: &str) -> Value {
    json!({ "name": name, "number": n, "type": ty, "repeated": true })
}

/// A broker's deals by stage and owner, a property's photos, and a map of the properties.
fn broker(ui: Value) -> Value {
    json!({
      "schema": 1, "id": "broker", "version": "1.0.0",
      "roles": [{ "name": "manager" }],
      "enums": [{ "name": "Stage", "values": ["lead", "proposal", "won", "lost"] }],
      "messages": [
        { "name": "Empty" },
        { "name": "Deal", "fields": [f("id", 1, "uuid"), f("title", 2, "string"), f("stage", 3, "enum:Stage"),
                                      f("owner", 4, "string"), f("amount", 5, "decimal"), f("currency", 6, "string"),
                                      f("cover", 7, "file"), f("signed", 8, "bool"), rep("labels", 9, "string"),
                                      rep("photos", 10, "file"), f("price", 11, "double"),
                                      f("can_edit", 12, "bool")] },
        { "name": "ListDealsRequest", "fields": [f("stage", 1, "enum:Stage"), f("page_token", 2, "string"),
                                                  f("page_size", 3, "int32"), f("owner", 4, "string")] },
        { "name": "ListDealsReply", "fields": [rep("deals", 1, "message:Deal"), f("next_page_token", 2, "string")] },
        { "name": "StageRow", "fields": [f("id", 1, "enum:Stage"), f("name", 2, "string"), f("tone", 3, "string"),
                                          f("position", 4, "int32"), f("folded", 5, "bool"), f("wip", 6, "int32"),
                                          f("wip_mode", 7, "string"), f("open", 8, "bool"), f("needs_quote", 9, "bool")] },
        { "name": "StagesReply", "fields": [rep("stages", 1, "message:StageRow")] },
        { "name": "Owner", "fields": [f("id", 1, "string"), f("name", 2, "string")] },
        { "name": "OwnersReply", "fields": [rep("owners", 1, "message:Owner")] },
        { "name": "Total", "fields": [f("stage", 1, "enum:Stage"), f("count", 2, "int64"), f("amount", 3, "decimal")] },
        { "name": "TotalsReply", "fields": [rep("totals", 1, "message:Total")] },
        { "name": "MoveDealRequest", "fields": [f("id", 1, "uuid"), f("stage", 2, "enum:Stage"), f("owner", 3, "string"),
                                                 f("before", 4, "uuid"), f("index", 5, "int32")] },
        { "name": "NewDealRequest", "fields": [f("stage", 1, "enum:Stage"), f("owner", 2, "string")] },
        { "name": "DealKey", "fields": [f("id", 1, "uuid")] },
        { "name": "Photo", "fields": [f("id", 1, "uuid"), f("file", 2, "file"), f("caption", 3, "string"),
                                       f("is_cover", 4, "bool"), rep("files", 5, "file")] },
        { "name": "PhotosReply", "fields": [rep("photos", 1, "message:Photo")] },
        { "name": "AddPhotosRequest", "fields": [rep("files", 1, "file"), f("note", 2, "string")] },
        { "name": "MovePhotoRequest", "fields": [f("id", 1, "uuid"), f("after", 2, "uuid"), f("index", 3, "int32")] },
        { "name": "Property", "fields": [f("id", 1, "uuid"), f("name", 2, "string"), f("cover", 3, "file"),
                                          f("lat", 4, "double"), f("lon", 5, "double"), f("line", 6, "string")] },
        { "name": "PropertiesReply", "fields": [rep("properties", 1, "message:Property"), f("headline", 2, "file"),
                                                 f("can_edit", 3, "bool")] }
      ],
      "endpoints": [
        { "name": "ListDeals", "input": "ListDealsRequest", "output": "ListDealsReply", "read_only": true, "ui": true },
        { "name": "Stages", "input": "Empty", "output": "StagesReply", "read_only": true, "ui": true },
        { "name": "Owners", "input": "Empty", "output": "OwnersReply", "read_only": true, "ui": true },
        { "name": "Totals", "input": "Empty", "output": "TotalsReply", "read_only": true, "ui": true },
        { "name": "MoveDeal", "input": "MoveDealRequest", "output": "Deal", "ui": true, "idempotency": "optional" },
        { "name": "NewDeal", "input": "NewDealRequest", "output": "Deal", "ui": true, "idempotency": "optional" },
        { "name": "Archive", "input": "DealKey", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "Photos", "input": "Empty", "output": "PhotosReply", "read_only": true, "ui": true },
        { "name": "AddPhotos", "input": "AddPhotosRequest", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "MovePhoto", "input": "MovePhotoRequest", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "SetCover", "input": "DealKey", "output": "Empty", "ui": true, "idempotency": "optional" },
        { "name": "Properties", "input": "Empty", "output": "PropertiesReply", "read_only": true, "ui": true }
      ],
      "connections": [{ "name": "maps", "kind": "maps" }],
      "ui": ui
    })
}

/// A board over every option: columns from a query with lanes from another, totals and pages.
fn board() -> Value {
    json!({ "kanban": {
      "query": "deals", "key": "id",
      "columns": { "by": "stage", "from": { "query": "stages", "value": "id", "label": "name", "tone": "tone",
                   "order": "position", "collapsed": "folded", "limit": "wip", "limit_mode": "wip_mode", "add": "open" } },
      "lanes": { "by": "owner", "from": { "query": "owners", "value": "id", "label": "name" } },
      "accepts": [{ "when": { "or": [{ "not": { "eq": [{ "column": "needs_quote" }, { "lit": true }] } },
                                       { "eq": [{ "row": "signed" }, { "lit": true }] }] },
                    "reason": "Needs a signed quote." }],
      "totals": { "query": "totals", "value": "stage", "count": "count", "sum": "amount",
                  "format": { "money": { "code": "USD" } } },
      "page": { "arg": "stage", "size": 20 },
      "card": { "title": "title", "subtitle": "owner",
                "fields": [{ "field": "amount", "format": { "money": { "currency": "currency" } } }],
                "badges": [{ "field": "labels" }], "member": "owner",
                "cover": "cover", "cover_fallback": { "icon": "building-2" } },
      "open": "open_deal", "move": "move_deal", "add": "new_deal",
      "menu": [{ "label": "Archive deal", "action": "archive" }],
      "empty": "No deals here"
    } })
}

/// A board with listed columns, each option of a listed column.
fn listed() -> Value {
    json!({ "kanban": {
      "query": "deals", "key": "id",
      "columns": { "by": "stage", "list": [
        { "value": "lead", "label": "Lead", "collapsed": true },
        { "value": "proposal", "label": "Proposal", "limit": { "max": 5 } },
        { "value": "won", "label": "Won", "tone": "ok", "add": false, "limit": { "max": 3, "mode": "block" },
          "accepts": [{ "when": { "eq": [{ "row": "stage" }, { "lit": "proposal" }] }, "reason": "Only from Proposal." }] },
        { "value": "lost", "label": "Lost", "tone": "danger" }
      ] },
      "lanes": { "by": "owner", "list": [{ "value": "ana", "label": "Ana" }, { "value": "bo", "label": "Bo" }], "fixed": true },
      "card": { "title": "title" },
      "move": "move_stage"
    } })
}

fn gallery() -> Value {
    json!({ "gallery": {
      "query": "photos", "key": "id", "file": "file", "caption": "caption",
      "cover": { "field": "is_cover", "action": "set_cover", "label": "Set as cover" },
      "upload": { "action": "add_photos", "files": "files", "label": "Add photos" },
      "reorder": "move_photo",
      "actions": [{ "label": "Delete", "action": "archive_photo", "icon": "trash-2", "danger": true }],
      "empty": "No photos yet", "help": "The cover shows on the board."
    } })
}

/// The broker's screen with `layout`, keeping the actions the layout names (an unused action is checked without
/// the context a board or a gallery gives it).
fn screen(layout: Value) -> Value {
    let mut ui = all_actions(layout);
    let text = ui["screens"][0]["layout"].to_string();
    ui["screens"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .retain(|a| text.contains(&format!("\"{}\"", a["name"].as_str().unwrap())));
    ui
}

fn all_actions(layout: Value) -> Value {
    json!({
      "catalog": 5,
      "screens": [{
        "id": "deals", "title": "Deals",
        "state": [{ "name": "picked", "type": "string" }],
        "queries": [
          { "name": "deals", "endpoint": "ListDeals", "rows": "deals", "paged": true },
          { "name": "stages", "endpoint": "Stages", "rows": "stages" },
          { "name": "owners", "endpoint": "Owners", "rows": "owners" },
          { "name": "totals", "endpoint": "Totals", "rows": "totals" },
          { "name": "photos", "endpoint": "Photos", "rows": "photos" },
          { "name": "properties", "endpoint": "Properties", "rows": "properties" }
        ],
        "actions": [
          { "name": "open_deal", "steps": [{ "toast": { "text": { "row": "title" } } }] },
          { "name": "move_deal", "steps": [{ "call": { "endpoint": "MoveDeal", "args": [
              { "field": "id", "value": { "row": "id" } }, { "field": "stage", "value": { "move": "column" } },
              { "field": "owner", "value": { "move": "lane" } }, { "field": "before", "value": { "move": "before" } },
              { "field": "index", "value": { "move": "index" } }] } }],
            "on_error": [{ "toast": { "error": true } }] },
          { "name": "move_stage", "steps": [{ "call": { "endpoint": "MoveDeal", "args": [
              { "field": "id", "value": { "row": "id" } }, { "field": "stage", "value": { "move": "column" } }] } }] },
          { "name": "new_deal", "steps": [{ "call": { "endpoint": "NewDeal", "args": [
              { "field": "stage", "value": { "move": "column" } }, { "field": "owner", "value": { "move": "lane" } }] } }] },
          { "name": "archive", "steps": [{ "call": { "endpoint": "Archive", "args": [{ "field": "id", "value": { "row": "id" } }] } }] },
          { "name": "add_photos", "steps": [{ "call": { "endpoint": "AddPhotos" } }] },
          { "name": "move_photo", "steps": [{ "call": { "endpoint": "MovePhoto", "args": [
              { "field": "id", "value": { "row": "id" } }, { "field": "after", "value": { "move": "after" } },
              { "field": "index", "value": { "move": "index" } }] } }] },
          { "name": "set_cover", "steps": [{ "call": { "endpoint": "SetCover", "args": [{ "field": "id", "value": { "row": "id" } }] } }] },
          { "name": "archive_photo", "steps": [{ "confirm": { "title": "Delete this photo?", "danger": true } },
              { "call": { "endpoint": "SetCover", "args": [{ "field": "id", "value": { "row": "id" } }] } }] },
          { "name": "open_place", "steps": [{ "toast": { "text": { "row": "name" } } }] }
        ],
        "layout": layout
      }]
    })
}

fn errors_of(ui: Value) -> Vec<(String, String)> {
    let d: Descriptor = serde_json::from_value(broker(ui)).expect("parses");
    validate(&d)
        .into_iter()
        .map(|e| (e.code.to_string(), e.path))
        .collect()
}

fn errors(layout: Value) -> Vec<(String, String)> {
    errors_of(screen(layout))
}

/// Whether `errs` has `code` at a path ending with `path`.
fn has(errs: &[(String, String)], code: &str, path: &str) -> bool {
    errs.iter().any(|(c, p)| c == code && p.ends_with(path))
}

fn changed(base: Value, change: impl FnOnce(&mut Value)) -> Vec<(String, String)> {
    let mut n = base;
    change(&mut n);
    errors(n)
}

#[test]
fn a_board_validates_round_trips_and_needs_catalog_5() {
    let layout = json!({ "stack": { "children": [board(), listed(), gallery()] } });
    assert_eq!(errors(layout.clone()), vec![]);
    let d: Descriptor = serde_json::from_value(broker(screen(layout.clone()))).unwrap();
    let v = serde_json::to_value(&d).unwrap();
    assert_eq!(
        v["ui"]["screens"][0]["layout"]["stack"]["children"],
        layout["stack"]["children"]
    );
    let r = requirements(d.ui.as_ref().unwrap());
    // interactive: an older client cannot show the screen
    assert_eq!(r["deals"].compat(4), "unsupported");
    assert_eq!(r["deals"].compat(5), "full");
    // a board has no fallback
    let mut fb = board();
    fb["fallback"] = json!({ "text": { "text": "A board" } });
    assert!(has(&errors(fb), "E_UI_FALLBACK", ".fallback"));
    // unknown options do not parse
    let mut bad = board();
    bad["kanban"]["swimlanes"] = json!(true);
    assert!(serde_json::from_value::<Descriptor>(broker(screen(bad))).is_err());
}

#[test]
fn the_grouping_field_and_its_values_are_checked() {
    // a list field cannot group
    let e = changed(board(), |n| n["kanban"]["columns"]["by"] = json!("labels"));
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".columns.by"), "{e:?}");
    // a double cannot group
    let e = changed(board(), |n| n["kanban"]["lanes"]["by"] = json!("price"));
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".lanes.by"), "{e:?}");
    // a value outside the enum, a value twice
    let e = changed(listed(), |n| {
        n["kanban"]["columns"]["list"][0]["value"] = json!("closed");
        n["kanban"]["columns"]["list"][3]["value"] = json!("won");
    });
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".list[0].value"), "{e:?}");
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".list[3].value"), "{e:?}");
    // from: a value of another type, typed parts
    let e = changed(board(), |n| {
        n["kanban"]["columns"]["from"]["value"] = json!("name");
        n["kanban"]["columns"]["from"]["order"] = json!("name");
        n["kanban"]["columns"]["from"]["add"] = json!("wip");
    });
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".from.value"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".from.order"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".from.add"), "{e:?}");
    // a list and a query, or neither
    let e = changed(board(), |n| {
        n["kanban"]["columns"]["list"] = json!([{ "value": "lead", "label": "Lead" }])
    });
    assert!(has(&e, "E_UI_SHAPE", ".kanban.columns"), "{e:?}");
    let e = changed(board(), |n| {
        n["kanban"]["lanes"]["from"] = Value::Null;
    });
    assert!(has(&e, "E_UI_SHAPE", ".kanban.lanes"), "{e:?}");
    // a lane takes no limit, add or rules; columns are not fixed
    let e = changed(listed(), |n| {
        n["kanban"]["lanes"]["list"][0]["limit"] = json!({ "max": 2 });
        n["kanban"]["columns"]["fixed"] = json!(true);
    });
    assert!(has(&e, "E_UI_SHAPE", ".lanes.list[0]"), "{e:?}");
    assert!(has(&e, "E_UI_SHAPE", ".columns.fixed"), "{e:?}");
    let e = changed(board(), |n| {
        n["kanban"]["lanes"]["from"]["limit"] = json!("id");
    });
    assert!(has(&e, "E_UI_SHAPE", ".lanes.from"), "{e:?}");
    // totals and pages of the columns' type
    let e = changed(board(), |n| {
        n["kanban"]["totals"]["value"] = json!("count");
        n["kanban"]["totals"]["count"] = json!("amount");
        n["kanban"]["page"]["arg"] = json!("owner");
    });
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".totals.value"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".totals.count"), "{e:?}");
    assert!(has(&e, "E_UI_KANBAN_GROUP", ".page.arg"), "{e:?}");
}

#[test]
fn move_values_are_read_where_a_drop_gives_them() {
    // the move action passes no target column
    let e = changed(listed(), |n| n["kanban"]["move"] = json!("archive"));
    assert!(has(&e, "E_UI_MOVE_CONTEXT", ".kanban.move"), "{e:?}");
    // lanes a card may change, and a move that does not pass the lane
    let e = changed(listed(), |n| n["kanban"]["lanes"]["fixed"] = json!(false));
    assert!(has(&e, "E_UI_MOVE_CONTEXT", ".kanban.move"), "{e:?}");
    // a move value read by a button
    let mut ui = screen(json!({ "stack": { "children": [listed(),
        { "button": { "label": "New", "action": "new_deal" } }] } }));
    ui["screens"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .retain(|a| a["name"] != "move_deal");
    let e = errors_of(ui);
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[new_deal].steps[0].args[stage]"
        ),
        "{e:?}"
    );
    // move.lane on a board without lanes (the add action reads it)
    let e = changed(listed(), |n| {
        n["kanban"]["lanes"] = Value::Null;
        n["kanban"]["add"] = json!("new_deal");
    });
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[new_deal].steps[0].args[owner]"
        ),
        "{e:?}"
    );
    // the board's move also run by a button: the button gives no drop
    let e = errors(json!({ "stack": { "children": [listed(),
        { "button": { "label": "Move", "action": "move_stage" } }] } }));
    assert!(has(&e, "E_UI_MOVE_CONTEXT", "actions[move_stage]"), "{e:?}");
    // a gallery's reorder has no column
    let mut g = gallery();
    g["gallery"]["reorder"] = json!("move_stage");
    let e = errors(json!({ "stack": { "children": [g] } }));
    assert!(
        has(
            &e,
            "E_UI_MOVE_CONTEXT",
            "actions[move_stage].steps[0].args[stage]"
        ),
        "{e:?}"
    );
    // {column} only in the board's rules of columns from a query
    let e = changed(
        listed(),
        |n| n["kanban"]["accepts"] = json!([{ "when": { "eq": [{ "column": "open" }, { "lit": true }] }, "reason": "Closed." }]),
    );
    assert!(has(&e, "E_UI_MOVE_CONTEXT", ".accepts[0].when"), "{e:?}");
    // a field the target column's row does not have
    let e = changed(board(), |n| {
        n["kanban"]["accepts"][0]["when"] = json!({ "eq": [{ "column": "nope" }, { "lit": true }] })
    });
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".accepts[0].when"), "{e:?}");
    // a move value of the wrong type for its argument
    let mut ui = screen(json!({ "stack": { "children": [listed()] } }));
    let args = &mut ui["screens"][0]["actions"][0]["steps"][0]["call"]["args"];
    args.as_array_mut()
        .unwrap()
        .push(json!({ "field": "before", "value": { "move": "index" } }));
    let e = errors_of(ui);
    assert!(
        has(
            &e,
            "E_UI_ARG_TYPE",
            "actions[move_stage].steps[0].args[before]"
        ),
        "{e:?}"
    );
}

#[test]
fn a_cards_parts_and_limits_are_checked() {
    let e = changed(board(), |n| {
        n["kanban"]["card"]["avatar"] = json!("owner");
        n["kanban"]["card"]["cover"] = json!("photos");
        n["kanban"]["card"]["fields"] = json!([{ "field": "title" }, { "field": "owner" }, { "field": "amount" },
                                                 { "field": "stage" }, { "field": "nope" }]);
        n["kanban"]["card"]["badges"] = json!([{ "field": "stage" }, { "field": "stage" }, { "field": "stage" }, { "field": "stage" }]);
        n["kanban"]["page"]["size"] = json!(101);
    });
    assert!(has(&e, "E_UI_SHAPE", ".card.avatar"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".card.cover"), "{e:?}");
    assert!(has(&e, "E_UI_LIMIT", ".card.fields"), "{e:?}");
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".card.fields[4]"), "{e:?}");
    assert!(has(&e, "E_UI_LIMIT", ".card.badges"), "{e:?}");
    assert!(has(&e, "E_UI_LIMIT", ".page.size"), "{e:?}");
    // a limit of nothing, too many columns
    let e = changed(listed(), |n| {
        n["kanban"]["columns"]["list"][1]["limit"]["max"] = json!(0);
    });
    assert!(has(&e, "E_UI_LIMIT", ".list[1].limit.max"), "{e:?}");
    let many: Vec<Value> = (0..25)
        .map(|i| json!({ "value": format!("v{i}"), "label": "Column" }))
        .collect();
    let mut big = listed();
    big["kanban"]["columns"] = json!({ "by": "owner", "list": many });
    big["kanban"]["lanes"] = Value::Null;
    assert!(has(&errors(big), "E_UI_LIMIT", ".columns.list"));
    // pages read a paged query
    let mut ui = screen(json!({ "stack": { "children": [board()] } }));
    ui["screens"][0]["queries"][0]["paged"] = json!(false);
    assert!(has(&errors_of(ui), "E_UI_SHAPE", ".kanban.page"));
    // a cover's fallback is one of icon and initials
    let e = changed(board(), |n| {
        n["kanban"]["card"]["cover_fallback"] = json!({ "icon": "image", "initials": true })
    });
    assert!(has(&e, "E_UI_SHAPE", ".card.cover_fallback"), "{e:?}");
}

#[test]
fn a_gallery_shows_one_file_a_row_and_uploads_into_a_file_field() {
    let e = changed(gallery(), |n| {
        n["gallery"]["file"] = json!("files");
        n["gallery"]["caption"] = json!("is_cover");
        n["gallery"]["cover"]["field"] = json!("caption");
    });
    assert!(has(&e, "E_UI_GALLERY_FILE", ".gallery.file"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".gallery.caption"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".gallery.cover.field"), "{e:?}");
    let e = changed(gallery(), |n| {
        n["gallery"]["upload"]["files"] = json!("note")
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".upload.files"), "{e:?}");
    let e = changed(gallery(), |n| {
        n["gallery"]["upload"]["action"] = json!("open_deal")
    });
    assert!(has(&e, "E_UI_SHAPE", ".upload.action"), "{e:?}");
    let e = changed(gallery(), |n| {
        n["gallery"]["upload"]["action"] = json!("nope")
    });
    assert!(has(&e, "E_UI_ACTION_UNKNOWN", ".upload.action"), "{e:?}");
    let e = changed(gallery(), |n| {
        n["gallery"]["actions"] = json!(
            (0..9)
                .map(|_| json!({ "label": "Delete", "action": "archive_photo" }))
                .collect::<Vec<_>>()
        )
    });
    assert!(has(&e, "E_UI_LIMIT", ".gallery.actions"), "{e:?}");
}

#[test]
fn covers_and_a_maps_popup_are_checked_and_need_catalog_5() {
    let table = json!({ "table": { "query": "properties", "columns": [
        { "field": "name", "title": "Property", "cover": "cover", "cover_fallback": { "initials": true } },
        { "field": "line", "title": "Line" }],
        "compact": { "title": { "row": "name" }, "cover": "cover" } } });
    let list = json!({ "list": { "query": "properties", "title": "name", "cover": "cover",
                                  "cover_fallback": { "icon": "building-2" } } });
    let header = json!({ "record_header": { "title": "Property",
        "cover": { "data": { "query": "properties", "field": "headline" } }, "cover_fallback": { "icon": "image" } } });
    let map = json!({ "viz": { "family": "geo", "kind": "map", "title": "Places", "connection": "maps",
        "layers": [{ "type": "points", "query": "properties",
                     "fields": { "lat": "lat", "lon": "lon", "id": "id", "cover": "cover" },
                     "popup": { "title": "name", "subtitle": "line", "open": "open_place",
                                "cover_fallback": { "icon": "building-2" } } }] } });
    for n in [&table, &list, &header, &map] {
        assert_eq!(errors(n.clone()), vec![], "{n}");
        let d: Descriptor = serde_json::from_value(broker(screen(n.clone()))).unwrap();
        let r = requirements(d.ui.as_ref().unwrap());
        assert_eq!(r["deals"].compat(5), "full", "{n}");
        assert_ne!(r["deals"].compat(4), "full", "{n}");
    }
    // a table's cover is on its first column
    let e = changed(table.clone(), |n| {
        n["table"]["columns"][1]["cover"] = json!("cover");
    });
    assert!(has(&e, "E_UI_SHAPE", ".columns[line].cover"), "{e:?}");
    // a cover is a single file; a fallback stands beside a cover
    let e = changed(list.clone(), |n| {
        n["list"]["cover"] = Value::Null;
    });
    assert!(has(&e, "E_UI_SHAPE", ".list.cover_fallback"), "{e:?}");
    let e = changed(header.clone(), |n| {
        n["record_header"]["cover"] =
            json!({ "data": { "query": "properties", "field": "headline" } });
        n["record_header"]["cover"]["data"]["field"] = json!("properties");
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".record_header.cover"), "{e:?}");
    // the map's cover role is a file; a popup is a points layer's, of its query's fields
    let e = changed(map.clone(), |n| {
        n["viz"]["layers"][0]["fields"]["cover"] = json!("name");
        n["viz"]["layers"][0]["popup"]["title"] = json!("nope");
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".fields.cover"), "{e:?}");
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".popup.title"), "{e:?}");
    let e = changed(map, |n| {
        n["viz"]["layers"][0]["type"] = json!("marks");
        n["viz"]["layers"][0]["fields"] = json!({ "lat": "lat", "lon": "lon" });
    });
    assert!(has(&e, "E_UI_SHAPE", ".layers[0].popup"), "{e:?}");
}

#[test]
fn editable_is_a_bool_of_the_board_the_card_and_the_gallery() {
    let editable = json!({ "data": { "query": "properties", "field": "can_edit" } });
    let mut b = board();
    b["kanban"]["editable"] = editable.clone();
    b["kanban"]["card"]["editable"] = json!("can_edit");
    let mut g = gallery();
    g["gallery"]["editable"] = json!({ "role": ["manager", "workspace.admin"] });
    let layout = json!({ "stack": { "children": [b.clone(), g] } });
    assert_eq!(errors(layout.clone()), vec![]);
    let d: Descriptor = serde_json::from_value(broker(screen(layout.clone()))).unwrap();
    assert_eq!(
        serde_json::to_value(&d).unwrap()["ui"]["screens"][0]["layout"]["stack"]["children"],
        layout["stack"]["children"]
    );
    // not a bool: a field, a literal, a card's field, a value of another type
    let e = changed(b.clone(), |n| {
        n["kanban"]["editable"] = json!({ "data": { "query": "properties", "field": "headline" } });
        n["kanban"]["card"]["editable"] = json!("title");
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".kanban.editable"), "{e:?}");
    assert!(has(&e, "E_UI_ARG_TYPE", ".card.editable"), "{e:?}");
    let e = changed(gallery(), |n| {
        n["gallery"]["editable"] = json!({ "lit": "yes" })
    });
    assert!(has(&e, "E_UI_ARG_TYPE", ".gallery.editable"), "{e:?}");
    let e = changed(b.clone(), |n| {
        n["kanban"]["card"]["editable"] = json!("nope")
    });
    assert!(has(&e, "E_UI_FIELD_UNKNOWN", ".card.editable"), "{e:?}");
    // the board's editable is the board's: no row there
    let e = changed(b, |n| {
        n["kanban"]["editable"] = json!({ "row": "can_edit" })
    });
    assert!(
        e.iter().any(|(_, p)| p.ends_with(".kanban.editable")),
        "{e:?}"
    );
}

#[test]
fn a_role_value_names_the_plugins_roles_or_base_roles() {
    let holds = |roles: Value| json!({ "eq": [{ "role": roles }, { "lit": true }] });
    // in a menu item's condition and a board's rule
    let ok = changed(board(), |n| {
        n["kanban"]["menu"][0]["visible"] = holds(json!(["manager"]));
        n["kanban"]["accepts"][0]["when"] = holds(json!(["workspace.admin", "manager"]));
    });
    assert_eq!(ok, vec![]);
    let e = changed(board(), |n| {
        n["kanban"]["menu"][0]["visible"] = holds(json!(["owner"]));
        n["kanban"]["accepts"][0]["when"] = holds(json!(["workspace.boss", "manager", "manager"]));
    });
    assert!(has(&e, "E_UI_ROLE", ".menu[0].role[0]"), "{e:?}");
    assert!(has(&e, "E_UI_ROLE", ".when.role[0]"), "{e:?}");
    assert!(has(&e, "E_UI_ROLE", ".when.role[2]"), "{e:?}");
    let e = changed(board(), |n| n["kanban"]["editable"] = json!({ "role": [] }));
    assert!(has(&e, "E_UI_ROLE", ".kanban.editable"), "{e:?}");
    // a role is a bool: it holds where true does
    let c: crate::ui::Cond = serde_json::from_value(holds(json!(["manager"]))).unwrap();
    let held = |v: &crate::ui::Value| match v {
        crate::ui::Value::Role(r) => Some(json!(r.iter().any(|x| x == "manager"))),
        crate::ui::Value::Lit(l) => Some(l.clone()),
        _ => None,
    };
    assert!(crate::ui::holds(&c, &held));
}

#[test]
fn a_move_by_dialog_opens_an_overlay_with_the_move_and_ends_there() {
    let mut ui = screen(json!({ "stack": { "children": [listed()] } }));
    let s = &mut ui["screens"][0];
    s["actions"]
        .as_array_mut()
        .unwrap()
        .retain(|a| a["name"] != "move_stage");
    s["actions"].as_array_mut().unwrap().push(json!({ "name": "move_why", "steps": [
        { "open": { "overlay": "why", "args": [
            { "field": "id", "value": { "row": "id" } }, { "field": "stage", "value": { "move": "column" } }] } }] }));
    s["layout"]["stack"]["children"][0]["kanban"]["move"] = json!("move_why");
    s["overlays"] = json!([{ "id": "why", "kind": "dialog", "title": "Why?",
        "params": [{ "name": "id", "type": "uuid" }, { "name": "stage", "type": "enum:Stage" }],
        "actions": [{ "name": "save", "steps": [
            { "call": { "endpoint": "MoveDeal", "args": [
                { "field": "id", "value": { "param": "id" } }, { "field": "stage", "value": { "param": "stage" } }] } },
            { "close": {} }] }],
        "layout": { "button": { "label": "Move", "action": "save" } } }]);
    assert_eq!(errors_of(ui.clone()), vec![]);
    // the move value must reach the overlay
    let mut no_column = ui.clone();
    no_column["screens"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["steps"][0]["open"]["args"]
        .as_array_mut()
        .unwrap()
        .pop();
    let e = errors_of(no_column);
    assert!(has(&e, "E_UI_MOVE_CONTEXT", ".kanban.move"), "{e:?}");
    // a move by dialog ends with the open
    let mut after = ui.clone();
    after["screens"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["steps"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "toast": { "text": "Moved" } }));
    let e = errors_of(after);
    assert!(has(&e, "E_UI_MOVE_DIALOG", ".kanban.move"), "{e:?}");
    // a move that calls, then opens something, is an ordinary move
    let mut ordinary = ui;
    let steps = ordinary["screens"][0]["actions"]
        .as_array_mut()
        .unwrap()
        .last_mut()
        .unwrap()["steps"]
        .as_array_mut()
        .unwrap();
    steps.insert(0, json!({ "call": { "endpoint": "MoveDeal", "args": [
        { "field": "id", "value": { "row": "id" } }, { "field": "stage", "value": { "move": "column" } }] } }));
    steps.push(json!({ "toast": { "text": "Moved" } }));
    assert_eq!(errors_of(ordinary), vec![]);
}

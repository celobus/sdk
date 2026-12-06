// A screen's and a dialog's param, and a state, that hold an entity id (`t.ref(document)`) are written as
// `ref:<plugin>.<entity>`, the plugin named as in a message's field.
import assert from "node:assert/strict";
import { test } from "node:test";
import { entity, plugin, t, ui } from "../dist/index.js";
import * as platform from "../dist/platform.js";

const document = entity({ name: "document", columns: { name: t.text() } });
const DOCUMENT = ui.screenKey("document", t.message("DocumentParams", { id: t.ref(document) }));
const RENAME = ui.overlayKey(
  "rename",
  t.message("RenameParams", { id: t.ref(document), owner: t.ref(platform.user).optional() }),
);

test("an entity id param names its plugin", () => {
  const d = plugin({
    id: "atlas",
    version: "1.0.0",
    entities: { document },
    ui: ui.define({
      screens: [
        ui.screen(DOCUMENT, (s) => {
          s.state("picked", t.ref(document));
          s.overlay(
            ui.dialog(RENAME, (o) => {
              o.state("target", t.ref(document));
              return ui.divider();
            }),
          );
          return ui.divider();
        }),
      ],
    }),
  }).describe();
  const screen = d.ui.screens[0];
  assert.equal(screen.params[0].type, "ref:atlas.document");
  assert.equal(screen.state[0].type, "ref:atlas.document");
  const dialog = screen.overlays[0];
  assert.equal(dialog.params[0].type, "ref:atlas.document");
  assert.equal(dialog.params[1].type, "ref:platform.user");
  assert.equal(dialog.state[0].type, "ref:atlas.document");
});

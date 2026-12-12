// The conformance plugin of sdk/conformance/hello/ts/src/index.ts, in JavaScript against the build, with the
// version written out (the tests do not run from the plugin's package).
import { endpoint, entity, plugin, role, t, text, ui } from "../../dist/index.js";
import * as platform from "../../dist/platform.js";

export const clerk = role({ title: "Clerk" });
export const manager = role({ title: "Manager", strict: true });
export const mood = t.enum("Mood", ["happy", "sad"]);
export const helloRequest = t.message("HelloRequest", { name: t.text(), mood: mood.optional() });
export const helloReply = t.message("HelloReply", { text: t.text(), count: t.bigint() });
export const note = entity({
  key: "i64",
  version: true,
  label: "title",
  columns: { title: t.text().index().searchable(), body: t.text().optional().searchable("english"), ownerId: t.ref(platform.user), secret: t.text().optional() },
  indexes: [["ownerId", "createdAt desc"], { columns: ["ownerId", "title"], unique: true }],
  access: (a) => {
    const owner = a.relation("owner", a.column("ownerId"));
    const greeted = a.relation("greeted", a.rows(greeting, "noteId", "greeterId").when({ name: a.ne("") }));
    a.read(owner, greeted, manager);
    a.create(owner);
    a.update(owner);
    a.permit("share", owner, manager);
    a.delete(owner, manager);
    a.mask("secret", [manager]);
  },
});
export const greeting = entity({
  key: "i64",
  appendOnly: true,
  columns: { name: t.text().index(), email: t.text().optional().encrypted(),
    noteId: t.ref(() => note, { nav: "note", inverse: "greetings", onDelete: "cascade" }).optional(),
    greeterId: t.ref(platform.user, { onDelete: "keep" }).optional() },
  indexes: [["noteId nulls first", "createdAt desc"]],
  access: (a) => {
    a.read(clerk, manager);
    a.create(clerk, manager);
  },
});
export const getNoteRequest = t.message("GetNoteRequest", { id: t.ref(() => note) });
export const saveNoteRequest = t.message("SaveNoteRequest", {
  id: t.ref(() => note).optional(),
  title: t.text(),
  body: t.text().optional(),
  ownerId: t.ref(platform.user),
});
export const deleteNoteRequest = t.message("DeleteNoteRequest", { id: t.ref(() => note) });
export const listNotesRequest = t.message("ListNotesRequest", { limit: t.int() });
export const listNotesReply = t.message("ListNotesReply", { titles: t.array(t.text()) });
export const countAllNotesRequest = t.message("CountAllNotesRequest", { ownerId: t.ref(platform.user).optional() });
export const noteCount = t.message("NoteCount", { count: t.bigint() });
export const notesByOwnerRequest = t.message("NotesByOwnerRequest", { minNotes: t.bigint() });
export const noteTally = t.message("NoteTally", { ownerId: t.ref(platform.user), notes: t.bigint() });
export const notesByOwnerReply = t.message("NotesByOwnerReply", { owners: t.array(noteTally) });
export const noteReadersRequest = t.message("NoteReadersRequest", { id: t.ref(() => note) });
export const noteReadersReply = t.message("NoteReadersReply", { names: t.array(t.text()), total: t.int() });

export const hello = endpoint({
  description: "Greets.",
  input: helloRequest,
  output: helloReply,
  roles: [clerk, manager],
  async handler(ctx, { name, mood }) {
    const count = await ctx.transaction(async (tx) => {
      const greetings = tx.db(greeting);
      await greetings.create({ name });
      return greetings.count(greeting.f.name.eq(name));
    });
    return { text: mood === "sad" ? `Cheer up, ${name}.` : `Hello, ${name}!`, count: BigInt(count) };
  },
});

export const getNote = endpoint({
  description: "Reads a note.",
  input: getNoteRequest,
  output: note,
  readOnly: true,
  async handler(ctx, { id }) {
    return ctx.db(note).get(id);
  },
});

export const saveNote = endpoint({
  description: "Creates or changes a note.",
  input: saveNoteRequest,
  output: note,
  async handler(ctx, req) {
    return ctx.transaction(async (tx) => {
      const notes = tx.db(note);
      const saved = req.id
        ? await notes.update(req.id, { title: req.title, body: req.body ?? null })
        : await notes.create({ title: req.title, body: req.body, ownerId: req.ownerId });
      const mine = note.f.ownerId.eq(req.ownerId).and(note.f.title.eq(req.title));
      if (!(await notes.find(mine).orderBy(note.f.createdAt.desc()).first())) throw new Error("the saved note is not there");
      return saved;
    });
  },
});

export const deleteNote = endpoint({
  description: "Deletes a note.",
  input: deleteNoteRequest,
  output: note,
  async handler(ctx, { id }) {
    const notes = ctx.db(note);
    const row = await notes.get(id);
    await notes.delete(id).expectVersion(row.version);
    return row;
  },
});

export const listNotes = endpoint({
  description: "Lists the notes the caller may read.",
  input: listNotesRequest,
  output: listNotesReply,
  readOnly: true,
  async handler(ctx, { limit }) {
    const page = await ctx.db(note).find().orderBy(note.f.createdAt.desc()).limit(limit > 0 ? limit : 100).page();
    return { titles: page.rows.map((n) => n.title) };
  },
});

export const countAllNotes = endpoint({
  description: "Counts every note, as the system.",
  input: countAllNotesRequest,
  output: noteCount,
  roles: [manager],
  readOnly: true,
  async handler(ctx, { ownerId }) {
    const notes = ctx.asSystem("count every note").db(note);
    const count = ownerId ? await notes.count(note.f.ownerId.eq(ownerId)) : await notes.count();
    return { count: BigInt(count) };
  },
});

export const notesByOwner = endpoint({
  description: "Counts the notes of each owner the caller may read, with SQL.",
  input: notesByOwnerRequest,
  output: notesByOwnerReply,
  readOnly: true,
  async handler(ctx, req) {
    const rows = await ctx.sql(
      "select owner_id, count(*) as notes from hello_note group by owner_id having count(*) >= $1 order by owner_id",
      req.minNotes,
    );
    return { owners: rows.map((r) => ({ ownerId: r.owner_id, notes: BigInt(r.notes) })) };
  },
});

export const noteReaders = endpoint({
  description: "Lists who reads a note.",
  input: noteReadersRequest,
  output: noteReadersReply,
  readOnly: true,
  async handler(ctx, { id }) {
    const who = await ctx.access.who(note, id, "read");
    return { names: who.people.map((p) => p.name), total: who.total };
  },
});

export const countTextRequest = t.message("CountTextRequest", { count: t.bigint() });
export const countTextReply = t.message("CountTextReply", { text: t.text() });

// a text only a handler builds: in ui.texts.en by itself
export const notesCount = text("notes.count", "{count, plural, one {# note} other {# notes}}");

export const countText = endpoint({
  description: "Says a count in the workspace's language.",
  input: countTextRequest,
  output: countTextReply,
  readOnly: true,
  async handler(ctx, { count }) {
    return { text: ctx.text(notesCount, { count }) };
  },
});

export default plugin({
  id: "hello",
  version: "0.1.0",
  title: "Hello",
  description: "The SDK conformance plugin.",
  roles: { clerk, manager },
  capabilities: {
    "push:send": "Greets people.",
    "authz:bypass": { reason: "Counts every note.", on: [{ entity: note, ops: ["read"] }] },
  },
  dependencies: [{ plugin: "greeter", calls: ["Greet"] }],
  entities: { note, greeting },
  endpoints: { hello, getNote, saveNote, deleteNote, listNotes, countAllNotes, notesByOwner, noteReaders, countText },
  // the Spanish of locales/es.yaml, given in code (the tests do not run from the plugin's package)
  ui: ui.define({ texts: { es: { "notes.count": "{count, plural, one {# nota} other {# notas}}" } } }),
});

// The SDK conformance plugin `jobsdemo`, TypeScript: background jobs as one small plugin, the same as the Rust and C#
// versions. A task is created and its processing enqueued in one transaction (a request that asks to fail rolls both
// back); a daily report is enqueued once per day (a singleton) and refreshed with one pending run per day (a coalesce
// key); a heartbeat runs every minute and logs a few lines; a
// flaky job fails its first attempt and succeeds on the second; a doomed job fails for good; a slow job works in steps
// of a second and stops when it is aborted (its timeout is 10 s); an admin starts those three (Run now). Files: a document keeps the files it was given (a
// field with a size limit and accepted types), its first file is imported by a job that reads it line by line, and an
// export answers a file it writes. Each model and the load say how they refresh: automatically after a quiet minute
// (`task_hours`), automatically by default (`issue_week`, the geodata's), automatically every 15 minutes over an entity
// (`budget_copy`), manual by default over a view (`long_estimate_copy`), manual (`open_by_day`), and the load
// automatically with its own quiet period and longest lag. `SettleWrites` settles the request's writes and answers
// their token; `WaitVisible` waits until the token's writes are visible to analytic reads (a reader's request, never
// the job that writes). `--describe` must print sdk/conformance/jobs/descriptor.json.
import { setTimeout as sleep } from 'node:timers/promises';
import { Decimal, Filter, LoadTicket, RefreshPolicy, VisibilityToken, daysAgo, endpoint, entity, historyOf, invalid, job, lakeTable, layer, permanent, plugin, point, role, t, unavailable, view, type Geometry } from '@celobus/sdk';
import { count, sum, type Query } from '@celobus/sdk/query';
import type { LoadTicketStatus, OnDuplicate } from '@celobus/sdk';

export const member = role({ title: 'Member', defaultFor: 'member' });

export const raw = layer({ title: 'As it arrived' });
export const mart = layer({ title: 'For reports' });
export const audit = layer({ title: 'History of records' });

// Its history keeps the changes of its status
export const task = entity({
  columns: {
    title: t.text(),
    status: t.text().history(), // new, then processed
  },
  access: (a) => {
    a.read(member);
    a.create(member);
    a.update(member);
  },
  history: { layer: audit, read: [member, member], systemRead: true, export: true },
});

// A stage of the work: the title of a task's status (`new`, `processed`)
export const stage = entity({
  columns: { name: t.text(), title: t.text() },
  access: (a) => {
    a.read(member);
  },
});

// An estimate of some work, in hours (a decimal)
export const estimate = entity({
  columns: { title: t.text(), hours: t.decimal() },
  access: (a) => {
    a.read(member);
  },
});

// The hours planned for some work: its history keeps every column but the list, the encrypted and the masked one
export const budget = entity({
  columns: {
    title: t.text(),
    hours: t.decimal().optional(),
    tags: t.array(t.text()),
    secret: t.text().optional().encrypted(),
    notes: t.text().optional(),
  },
  access: (a) => {
    a.read(member);
    a.mask('notes', [member]);
  },
  history: { layer: audit, all: true, read: [member] },
});

// A document and the files it was given
export const document = entity({
  columns: { title: t.text(), files: t.array(t.file()) },
  access: (a) => {
    a.read(member);
    a.create(member);
  },
});

// --- views ----------------------------------------------------------------------------------------

/** A task's day, its title and its stage's title (the stage joined on its name, a plain column). */
export const recentTask = view({
  description: 'The titled tasks of the last 30 days, a row each, with the title of their stage.',
  columns: { day: t.date(), title: t.text(), stage: t.text().optional() },
  query: (q) =>
    q
      .from(task)
      .leftJoinOn(stage, stage.f.name.eqCol(task.f.status))
      .where(task.f.createdAt.geCol(daysAgo(30)), task.f.title.ne(''))
      .columns({ day: task.f.createdAt.day(), title: task.f.title, stage: stage.f.title }),
});

/** The recent tasks counted by week and stage: a view of a view, grouped. */
export const tasksByWeek = view({
  description: 'The recent tasks by week and stage, where a stage had more than one.',
  columns: { week: t.date(), stage: t.text().optional(), tasks: t.bigint() },
  query: (q) =>
    q
      .from(recentTask)
      .groupBy(recentTask.f.day.week(), recentTask.f.stage)
      .having(count().gt(1))
      .columns({ week: recentTask.f.day.week(), stage: recentTask.f.stage, tasks: count() }),
});

/** The estimates over 12.50 hours: a decimal column compared with a decimal (a string in the declaration). */
export const longEstimate = view({
  description: 'The estimates of more than 12.50 hours.',
  columns: { title: t.text(), hours: t.decimal() },
  query: (q) =>
    q
      .from(estimate)
      .where(estimate.f.hours.gt(Decimal.from('12.50')))
      .columns({ title: estimate.f.title, hours: estimate.f.hours }),
});

// --- jobs -----------------------------------------------------------------------------------------

export const processTask = job({
  description: 'Marks a task processed',
  payload: { task: t.ref(() => task) },
  roles: [member],
  async handler(ctx, p) {
    const row = await ctx.db(task).get(p.task);
    ctx.log.info(`processing task ${row.title}`);
    await ctx.db(task).update(p.task, { status: 'processed' });
  },
});

/** Reads the file line by line, never whole. */
export const importFile = job({
  description: 'Imports a file line by line',
  payload: { file: t.file({ accept: ['text/csv'] }) },
  roles: [member],
  async handler(ctx, p) {
    let n = 0;
    for await (const line of (await ctx.files.open(p.file)).lines()) if (line !== '') n += 1;
    ctx.log.info(`imported ${n} lines of ${p.file.name}`);
  },
});

export const dailyReport = job({
  description: "Writes the day's report",
  payload: { day: t.text() },
  roles: [member],
  as: 'system',
  async handler(ctx, p) {
    ctx.log.info(`report for ${p.day} (run ${ctx.job.runId})`);
  },
});

export const heartbeat = job({
  description: 'Logs a heartbeat every minute',
  payload: {},
  cron: '* * * * *',
  as: 'system',
  retry: { retries: 0, delay: 0, backoff: 'fixed' },
  async handler(ctx) {
    ctx.log.info(`heartbeat at ${ctx.job.scheduledAt.toISOString()}`);
    ctx.log.info(`attempt ${ctx.job.attempt} of ${ctx.job.maxAttempts}`);
    ctx.log.warn('nothing to do');
  },
});

export const flaky = job({
  description: 'Fails its first attempt',
  payload: {},
  roles: ['workspace.admin'],
  retry: { retries: 2, delay: '5s', backoff: 'fixed' },
  async handler(ctx) {
    if (ctx.job.attempt === 1) {
      ctx.log.warn('first attempt: failing');
      throw unavailable('the first attempt always fails');
    }
    ctx.log.info(`attempt ${ctx.job.attempt}: done`);
  },
});

export const doomed = job({
  description: 'Fails for good',
  payload: {},
  roles: ['workspace.admin'],
  retry: { retries: 3, delay: '10s', backoff: 'exponential' },
  async handler(ctx) {
    ctx.log.error('giving up');
    throw permanent('this job always fails for good');
  },
});

export const slow = job({
  description: 'Works in steps until it is stopped',
  payload: { seconds: t.int() }, // 0: 30, past the timeout
  roles: ['workspace.admin'],
  timeout: '10s',
  concurrency: 2,
  async handler(ctx, p) {
    const seconds = p.seconds > 0 ? p.seconds : 30;
    for (let step = 1; step <= seconds; step++) {
      // an abort stops the handler here
      await sleep(1000, undefined, { signal: ctx.signal });
      ctx.log.info(`step ${step} of ${seconds}`);
    }
  },
});

// --- the Data Lakehouse ----------------------------------------------------------------------------------
// Two layers, a table of tasks as an outside tracker sends them (partitioned by the day of the load; its message is
// named apart from the table), a table of the tasks of a day by stage (partitioned and keyed, read by members and by
// the plugin's system context, exported), and another plugin's exported table it reads. `LoadTasks` writes them in
// each mode with a key rule (the default, or the last row of a key kept), `TaskDays` reads one back grouped, and the
// job `task_batch` appends with the run's default keys (a refusal the platform classes permanent ends its run as
// permanent). What each SDK sends for them is sdk/conformance/jobs/lake.json.

export const taskLoad = lakeTable({
  layer: raw,
  message: 'TaskLoadRow',
  description: 'Tasks as an outside tracker sends them, a load a day.',
  columns: {
    loadedOn: t.date(),
    title: t.text(),
    hours: t.text(), // as the tracker wrote it
  },
  partition: ['loadedOn'],
  systemRead: true,
});

export const taskDay = lakeTable({
  layer: mart,
  description: 'The tasks of a day by stage.',
  columns: { day: t.date(), stage: t.text(), tasks: t.bigint(), hours: t.decimal(), note: t.text().optional() },
  partition: ['day'],
  key: ['day', 'stage'],
  read: [member, member],
  systemRead: true,
  export: true,
  exportToModels: true,
});

/** The tracker's issues by day, a table the plugin `tracker` exports. */
export const trackerIssueDay = lakeTable({ plugin: 'tracker', name: 'issue_day', columns: { day: t.date(), issues: t.bigint() } });

/** The tasks of a day by stage with tasks, kept in the analytic copy only: loaded from `task_day`. */
export const stageDay = entity({
  description: 'The tasks of a day by stage with tasks, kept in the analytic copy only: loaded from `task_day`.',
  storage: 'olap',
  olapKey: ['day', 'stage'],
  columns: { day: t.date(), stage: t.text(), tasks: t.bigint(), hours: t.decimal().optional() },
  access: (a) => {
    a.read(member);
  },
  load: (l) =>
    l
      .from(taskDay)
      .where(taskDay.f.tasks.gt(0n))
      .refresh(RefreshPolicy.auto().quiet('2m').maxLag('30m'))
      .columns({ day: taskDay.f.day, stage: taskDay.f.stage, tasks: taskDay.f.tasks, hours: taskDay.f.hours }),
});

/** The tracker's issues, whose history the plugin `tracker` exports. */
export const trackerIssue = entity({ plugin: 'tracker', name: 'issue', columns: { title: t.text() } });

/** The loads' tasks with a title, their hours parsed. */
export const taskHours = lakeTable({
  layer: mart,
  description: 'The hours of the loaded tasks, as numbers: computed from `task_load`.',
  columns: { day: t.date(), title: t.text(), hours: t.decimal() },
  partition: ['day'],
  read: [member],
  model: (m) =>
    m
      .from(taskLoad)
      .where(taskLoad.f.title.ne(''))
      .refresh(RefreshPolicy.auto().quiet('1m'))
      .columns({ day: taskLoad.f.loadedOn, title: taskLoad.f.title, hours: taskLoad.f.hours.parse('decimal') }),
});

/** The tracker's issues summed by week. */
export const issueWeek = lakeTable({
  layer: mart,
  description: "The tracker's issues by week: computed from its exported `issue_day`.",
  columns: { week: t.date(), issues: t.bigint() },
  partition: ['week'],
  model: (m) =>
    m
      .from(trackerIssueDay)
      .groupBy(trackerIssueDay.f.day.week())
      .columns({ week: trackerIssueDay.f.day.week(), issues: sum(trackerIssueDay.f.issues) }),
});

/** The budgets, their masked notes as they are. */
export const budgetCopy = lakeTable({
  layer: mart,
  description: 'The budgets with their notes: computed from the entity, its masked column as it is.',
  columns: { id: t.ref(budget), title: t.text(), notes: t.text().optional() },
  model: (m) =>
    m
      .from(budget)
      .unmasked()
      .refresh(RefreshPolicy.auto().maxLag('15m'))
      .columns({ id: budget.f.id, title: budget.f.title, notes: budget.f.notes }),
});

/** The rows of the view `long_estimate`. */
export const longEstimateCopy = lakeTable({
  layer: mart,
  description: 'The long estimates: computed from the analytic view.',
  columns: { title: t.text(), hours: t.decimal() },
  model: (m) => m.from(longEstimate).columns({ title: longEstimate.f.title, hours: longEstimate.f.hours }),
});

/** The tasks not processed at the end of each day, counted by status. */
const taskHistory = historyOf(task);
export const openByDay = lakeTable({
  layer: mart,
  description: 'The tasks not processed at the end of each day, by status: computed from the history of tasks.',
  columns: { day: t.date(), status: t.text().optional(), tasks: t.bigint() },
  partition: ['day'],
  read: [member],
  model: (m) =>
    m
      .fromHistory(task)
      .eachDay()
      .where(task.f.status.ne('processed'))
      .groupBy(taskHistory.f.day, task.f.status)
      .refresh(RefreshPolicy.manual())
      .columns({ day: taskHistory.f.day, status: task.f.status, tasks: count() }),
});

/** The day every conformance row is of. */
const DAY = '2026-11-20';

/** `n` rows of `task_load`: `t<i>` followed by `width` x's, 1.5 hours. */
function* loads(n: number, width: number) {
  const pad = 'x'.repeat(Math.max(0, width));
  for (let i = 0; i < n; i++) yield { loadedOn: DAY, title: `t${i}${pad}`, hours: '1.5' };
}

/** `n` rows of `task_day`: stage `s<i>`, `i` tasks, 2.25 hours, no note. */
function* days(n: number) {
  for (let i = 0; i < n; i++) yield { day: DAY, stage: `s${i}`, tasks: BigInt(i), hours: Decimal.from('2.25') };
}

/** Writes `rows` generated rows in one write: `replace` and `append` into `task_load`, `merge` into `task_day`. */
export const loadTasks = endpoint({
  description: 'Writes generated rows to the lake.',
  input: t.message('LoadTasksRequest', {
    mode: t.text(), // replace, append or merge
    rows: t.int(),
    width: t.int(), // the x's after each title
    key: t.text(), // append: the write key (none: refused outside a job's run)
    onDuplicate: t.text(), // `last`: keep the last row of a key the write gives twice; else refuse it (the default)
  }),
  output: t.message('LoadTasksReply', { rows: t.bigint(), skipped: t.bool() }),
  roles: [member],
  async handler(ctx, req) {
    const lake = ctx.lake();
    const onDuplicate: OnDuplicate = req.onDuplicate === 'last' ? 'last' : 'reject';
    let written;
    switch (req.mode) {
      case 'replace':
        written = await lake.table(taskLoad).replace(taskLoad.f.loadedOn.eq(DAY), loads(req.rows, req.width), { onDuplicate });
        break;
      case 'append':
        written = await lake.table(taskLoad).append(loads(req.rows, req.width), { key: req.key, onDuplicate });
        break;
      case 'merge':
        written = await lake.table(taskDay).merge(days(req.rows), { onDuplicate });
        break;
      default:
        throw invalid(`${req.mode} is not replace, append or merge`);
    }
    return { rows: BigInt(written.rows), skipped: written.skipped };
  },
});

/** The conformance lake query: the tasks and hours of November 2026 with tasks, by month and stage. */
export function taskDays(q: Query<typeof taskDay>) {
  return q
    .where(taskDay.f.day.between('2026-11-01', '2026-11-30'), taskDay.f.tasks.gt(0n))
    .groupBy(taskDay.f.day.month(), taskDay.f.stage)
    .select({ month: taskDay.f.day.month(), stage: taskDay.f.stage, tasks: sum(taskDay.f.tasks), hours: sum(taskDay.f.hours) })
    .orderBy(taskDay.f.stage.asc())
    .limit(50);
}

export const readTaskDays = endpoint({
  description: 'Reads the tasks of the month back from the lake.',
  input: t.message('TaskDaysRequest', {}),
  output: t.message('TaskDaysReply', {
    groups: t.int(), // the groups the lake answered
  }),
  roles: [member],
  async handler(ctx) {
    return { groups: (await taskDays(ctx.lake().query(taskDay)).all()).length };
  },
});

/** Refreshes one of the computed tables, whole or the conformance day's partition. */
export const refreshTables = endpoint({
  description: 'Refreshes a table computed by a model.',
  input: t.message('RefreshTablesRequest', {
    table: t.text(), // task_hours, issue_week, budget_copy, long_estimate_copy or open_by_day
    day: t.bool(), // only the conformance day's partition
    every: t.bool(), // task_hours: a refresh of partitions naming none (refused)
  }),
  output: t.message('RefreshTablesReply', {
    rows: t.bigint(),
    asOf: t.bigint(), // when the data read is from, unix milliseconds (0: a model over lake tables)
    stalePartitions: t.bigint(), // the partitions still holding an earlier declaration's rows
    // the refresh run that runs it, and whether it is only asked for (an automatic model)
    run: t.text(),
    queued: t.bool(),
  }),
  roles: [member],
  async handler(ctx, req) {
    const lake = ctx.lake();
    let done;
    switch (req.table) {
      case 'task_hours':
        done = await lake.refresh(taskHours, req.every ? { partition: Filter.all() } : req.day ? { partition: taskHours.f.day.eq(DAY) } : {});
        break;
      case 'issue_week':
        done = await lake.refresh(issueWeek, req.day ? { partition: issueWeek.f.week.eq(DAY) } : {});
        break;
      case 'budget_copy':
        done = await lake.refresh(budgetCopy);
        break;
      case 'long_estimate_copy':
        done = await lake.refresh(longEstimateCopy);
        break;
      case 'open_by_day':
        done = await lake.refresh(openByDay, req.day ? { partition: openByDay.f.day.eq(DAY) } : {});
        break;
      case 'poi_per_district':
        done = await lake.refresh(poiPerDistrict);
        break;
      default:
        throw invalid(`${req.table} has no model`);
    }
    return {
      rows: BigInt(done.rows),
      asOf: BigInt(done.asOf?.getTime() ?? 0),
      stalePartitions: BigInt(done.stalePartitions),
      run: done.run,
      queued: done.queued,
    };
  },
});

/**
 * The conformance history read: the changes of tasks whose status is not empty, by when they were made (or, per day,
 * by day), at most 20.
 */
export const taskTrail = endpoint({
  description: 'Reads the history of tasks.',
  input: t.message('TaskTrailRequest', {
    eachDay: t.bool(), // one row per day instead of one per change
  }),
  output: t.message('TaskTrailReply', {
    rows: t.int(),
    // the first row's change, its author's kind and plugin, its day ("" for none) and status ("" for none)
    change: t.text(),
    changedByKind: t.text(),
    changedByPlugin: t.text(),
    day: t.text(),
    status: t.text(),
    // when the first row's version was made and ended, unix milliseconds (0: none)
    validFrom: t.bigint(),
    validTo: t.bigint(),
  }),
  roles: [member],
  async handler(ctx, req) {
    const q = ctx.lake().history(task);
    const rows = await (req.eachDay ? q.eachDay() : q)
      .where(task.f.status.ne(''))
      .orderBy(req.eachDay ? taskHistory.f.day.asc() : taskHistory.f.validFrom.asc())
      .limit(20)
      .all();
    const first = rows[0];
    if (!first) {
      return { rows: 0, change: '', changedByKind: '', changedByPlugin: '', day: '', status: '', validFrom: 0n, validTo: 0n };
    }
    return {
      rows: rows.length,
      change: first.change,
      changedByKind: first.changedByKind,
      changedByPlugin: first.changedByPlugin ?? '',
      day: first.day ?? '',
      status: first.status ?? '',
      validFrom: BigInt(first.validFrom.getTime()),
      validTo: BigInt(first.validTo?.getTime() ?? 0),
    };
  },
});

const ticketReply = (t: LoadTicketStatus) => ({
  ticket: t.id,
  state: t.state,
  generation: BigInt(t.generation),
  entities: t.entities,
  rows: BigInt(t.loads[0]?.rows ?? 0),
  code: t.code,
  run: t.run,
});

/** Asks for a snapshot that loads `stage_day`, asks how its ticket stands, or waits for its end. */
export const loadStageDays = endpoint({
  description: 'Asks for the load of the days by stage, or follows its ticket.',
  input: t.message('LoadStageDaysRequest', {
    step: t.text(), // request, status, wait, or request_wait (asks, then waits: a ticket of automatic loads is followed by its run)
    ticket: t.text(), // status and wait: the ticket asked about
  }),
  output: t.message('LoadStageDaysReply', {
    ticket: t.text(),
    state: t.text(), // pending, building, done or failed
    generation: t.bigint(),
    // the entities it loads, and the rows of its first load (0 before)
    entities: t.array(t.text()),
    rows: t.bigint(),
    code: t.text(), // a failed ticket's first failure
    run: t.text(), // the refresh run its automatic loads run in
  }),
  roles: [member],
  async handler(ctx, req) {
    switch (req.step) {
      case 'request':
        return ticketReply((await ctx.analytics().snapshot().load(stageDay).request()).last);
      case 'status':
        return ticketReply(await LoadTicket.of(ctx, req.ticket).status());
      case 'wait':
        return ticketReply(await LoadTicket.of(ctx, req.ticket).wait());
      case 'request_wait':
        return ticketReply(await (await ctx.analytics().snapshot().load(stageDay).request()).wait());
      default:
        throw invalid(`${req.step} is not request, status, wait or request_wait`);
    }
  },
});

/** Reads the loaded days of `stage_day` from the analytic copy. */
export const readStageDays = endpoint({
  description: 'Reads the loaded days by stage.',
  input: t.message('StageDaysRequest', {}),
  output: t.message('StageDaysReply', {
    rows: t.int(), // the rows the analytic copy answered
  }),
  roles: [member],
  async handler(ctx) {
    const rows = await ctx
      .analytics()
      .query(stageDay)
      .where(stageDay.f.tasks.gt(0n))
      .select({ day: stageDay.f.day, stage: stageDay.f.stage, tasks: stageDay.f.tasks, hours: stageDay.f.hours })
      .orderBy(stageDay.f.day.asc())
      .all();
    return { rows: rows.length };
  },
});

/** The request is done writing: its token. */
export const settleWrites = endpoint({
  description: "Settles the request's lake writes and answers their token.",
  input: t.message('SettleWritesRequest', {}),
  output: t.message('SettleWritesReply', {
    token: t.text(), // what the request wrote, as text: a reader waits on it
  }),
  roles: [member],
  async handler(ctx) {
    return { token: (await ctx.lake().settle()).toString() };
  },
});

/** Lake SQL as the caller, or in the plugin's system context: the statement's rows. */
export const askLake = endpoint({
  description: 'Runs a statement over the lake as its caller.',
  input: t.message('AskLakeRequest', {
    sql: t.text(), // one statement that reads, `$1` the day `since`
    since: t.text(),
    system: t.bool(), // in the plugin's system context
  }),
  output: t.message('AskLakeReply', {
    rows: t.int(),
    cut: t.bool(),
    columns: t.text(), // each column as `name TYPE`, joined by `, `
    sku: t.text(), // the first row's sku and total (a decimal's text; "" for none)
    total: t.text(),
  }),
  roles: [member],
  async handler(ctx, req) {
    const on = req.system ? ctx.asSystem('The nightly report') : ctx;
    const out = await on.lake().sql<{ sku: string; total: string }>(req.sql, req.since);
    const first = out.rows[0];
    return {
      rows: out.rows.length,
      cut: out.cut,
      columns: out.columns.map((c) => `${c.name} ${c.type}`).join(', '),
      sku: first?.sku ?? '',
      total: first?.total ?? '',
    };
  },
});

/** Waits until what the token names is visible to the plugin's analytic reads. */
export const waitVisible = endpoint({
  description: "Waits until a token's writes are visible to analytic reads.",
  input: t.message('WaitVisibleRequest', {
    token: t.text(),
    deadlineMs: t.bigint(), // at most this long (0: until the request's deadline)
  }),
  output: t.message('WaitVisibleReply', {
    run: t.text(), // the refresh run that built the last of it
  }),
  roles: [member],
  async handler(ctx, req) {
    const token = VisibilityToken.parse(req.token);
    const visible = await ctx.analytics().waitVisible(token, req.deadlineMs > 0n ? { deadline: Number(req.deadlineMs) } : {});
    return { run: visible.run };
  },
});

/**
 * Appends a batch three times: with the run's default key, with a key of its own, and from the system context with
 * the next default key (`<run>#1`, `batch-<run>`, `<run>#3`): an attempt run again appends nothing twice.
 */
export const taskBatch = job({
  description: 'Appends a batch of tasks to the lake',
  payload: { rows: t.int() },
  roles: ['workspace.admin'],
  async handler(ctx, p) {
    const table = ctx.lake().table(taskLoad);
    await table.append(loads(p.rows, 0));
    await table.append(loads(p.rows, 0), { key: `batch-${ctx.job.runId}` });
    await ctx.asSystem("the batch's last part").lake().table(taskLoad).append(loads(p.rows, 0));
  },
});

// --- endpoints ------------------------------------------------------------------------------------

/** Creates a task and enqueues its processing in one transaction: both exist only if it commits. */
export const createTask = endpoint({
  description: 'Creates a task and enqueues its processing.',
  input: t.message('CreateTaskRequest', {
    title: t.text(),
    fail: t.bool(), // true: the request fails after the enqueue, and the task and its run roll back together
  }),
  output: t.message('CreateTaskReply', { task: t.ref(() => task), runId: t.text() }),
  roles: [member],
  handler: (ctx, req) =>
    ctx.transaction(async (tx) => {
      const created = await tx.db(task).create({ title: req.title, status: 'new' });
      const run = await tx.jobs.enqueue(processTask, { task: created.id });
      if (req.fail) throw invalid('asked to fail: the task and its run are rolled back');
      return { task: created.id, runId: run.runId };
    }),
});

/** Enqueues the day's report once: a second request for the same day answers the first run. */
export const enqueueReport = endpoint({
  description: "Enqueues the day's report once.",
  input: t.message('EnqueueReportRequest', { day: t.text() }), // 2026-11-20
  output: t.message('EnqueueReportReply', {
    runId: t.text(),
    existing: t.bool(), // the day's report was enqueued before
  }),
  roles: [member],
  async handler(ctx, req) {
    const run = await ctx.jobs.enqueue(dailyReport, { day: req.day }, { singleton: `report:${req.day}` });
    return { runId: run.runId, existing: run.existing };
  },
});

/**
 * Refreshes the day's report: a burst of requests joins the day's one pending run, which runs once more after the
 * running one, with the newest request.
 */
export const refreshReport = endpoint({
  description: "Refreshes the day's report, once more after a running one.",
  input: t.message('RefreshReportRequest', { day: t.text() }), // 2026-11-20
  output: t.message('RefreshReportReply', {
    runId: t.text(),
    replaced: t.bool(), // the day's pending report took this request
  }),
  roles: [member],
  async handler(ctx, req) {
    const run = await ctx.jobs.enqueue(dailyReport, { day: req.day }, { coalesce: `report:${req.day}` });
    return { runId: run.runId, replaced: run.replaced };
  },
});

export const cancelRun = endpoint({
  description: 'Cancels a run.',
  input: t.message('CancelRunRequest', { runId: t.text() }),
  output: t.message('CancelRunReply', {
    cancelled: t.bool(), // false: the run had already ended
  }),
  roles: [member],
  async handler(ctx, req) {
    return { cancelled: await ctx.jobs.cancel(req.runId) };
  },
});

/** Keeps a document with its files and enqueues the import of its first file. */
export const addDocument = endpoint({
  description: 'Keeps a document with its files.',
  input: t.message('AddDocumentRequest', {
    title: t.text(),
    files: t.array(t.file({ maxSize: '1 GiB', accept: ['text/csv', 'image/*'] })),
  }),
  output: t.message('AddDocumentReply', {
    document: t.ref(() => document),
    runId: t.text(), // the import of its first file; empty: it has none
  }),
  roles: [member],
  async handler(ctx, req) {
    const doc = await ctx.db(document).create({ title: req.title, files: req.files });
    const first = req.files[0];
    const runId = first ? (await ctx.jobs.enqueue(importFile, { file: first })).runId : '';
    return { document: doc.id, runId };
  },
});

/** Writes the day's export and answers it: the caller downloads it. */
export const exportTasks = endpoint({
  description: "Exports the day's tasks as a file.",
  input: t.message('ExportTasksRequest', { day: t.text() }), // 2026-11-20
  output: t.message('ExportTasksReply', { file: t.file() }),
  roles: [member],
  async handler(ctx, req) {
    const w = await ctx.files.create(`tasks-${req.day}.csv`, 'text/csv');
    await w.write('day,title\n');
    await w.write(`${req.day},exported\n`);
    return { file: await w.finish() };
  },
});

// --- geodata -------------------------------------------------------------------------------------
// A layer `geo` with districts (boundaries, partitioned by their administrative level) and points of interest, two
// models (the points of interest per district and category, a spatial join; each district's area and simplified
// shape), two entities with a geometry (places and zones) and an analytic view of the places per zone (a spatial join:
// it lives in the analytic copy only). `LoadDistricts` writes districts with their boundaries as GeoJSON,
// `NearPharmacies` reads the ten pharmacies nearest a point within 5 km (sdk/conformance/query/geo_near.json).

export const geo = layer({ title: 'Geodata' });

/** Administrative boundaries, by level. */
export const district = lakeTable({
  layer: geo,
  name: 'district',
  description: 'Administrative boundaries, by level.',
  columns: { osmId: t.bigint(), name: t.text(), level: t.int(), geom: t.geometry() },
  partition: ['level'],
  key: ['level', 'osmId'],
  read: [member],
  systemRead: true,
});

/** Points of interest. */
export const poi = lakeTable({
  layer: geo,
  name: 'poi',
  description: 'Points of interest.',
  columns: { osmId: t.bigint(), category: t.text(), name: t.text().optional(), geom: t.geometry() },
  key: ['osmId'],
  read: [member],
  systemRead: true,
});

/** The points of interest per district of level 6 and category: computed by a spatial join. */
export const poiPerDistrict = lakeTable({
  layer: geo,
  name: 'poi_per_district',
  description: 'The points of interest per district of level 6 and category: computed by a spatial join.',
  columns: { district: t.bigint(), category: t.text(), n: t.bigint() },
  model: (m) =>
    m
      .from(poi)
      .join(district, poi.f.geom.within(district.f.geom))
      .where(district.f.level.eq(6))
      .groupBy(district.f.osmId, poi.f.category)
      .columns({ district: district.f.osmId, category: poi.f.category, n: count() }),
});

/** Each district's area and its shape simplified for a map. */
export const districtShape = lakeTable({
  layer: geo,
  name: 'district_shape',
  description: "Each district's area and its shape simplified for a map.",
  columns: { osmId: t.bigint(), name: t.text(), area: t.double(), shape: t.geometry() },
  key: ['osmId'],
  model: (m) =>
    m.from(district).columns({ osmId: district.f.osmId, name: district.f.name, area: district.f.geom.area(), shape: district.f.geom.simplify(200) }),
});

/** A place, where it is known. */
export const place = entity({
  description: 'A place, where it is known.',
  columns: { name: t.text(), location: t.geometry().optional() },
});

/** A zone of service. */
export const zone = entity({
  description: 'A zone of service.',
  // its area indexed: which zones a point is in is answered from the index
  columns: { name: t.text(), area: t.geometry().index() },
});

/** The places in each zone. */
export const placeZone = view({
  description: 'The places in each zone.',
  columns: { zone: t.text(), places: t.bigint() },
  query: (q) =>
    q
      .from(place)
      .join(zone, place.f.location.within(zone.f.area))
      .groupBy(zone.f.name)
      .columns({ zone: zone.f.name, places: count() }),
});

/** The conformance geo query: the ten pharmacies nearest a point in downtown Los Angeles within 5 km, with their distance. */
export function geoNear(q: Query<typeof poi>) {
  const here = point(-118.2437, 34.0522);
  return q
    .where(poi.f.category.eq('pharmacy').and(poi.f.geom.dwithin(here, 5000)))
    .select({ osmId: poi.f.osmId, geom: poi.f.geom, metres: poi.f.geom.distance(here) })
    .orderBy(poi.f.geom.distance(here).asc())
    .limit(10);
}

/** `n` districts of level 6: `d<i>`, a square of 0.01° from -118.265° + 0.01°·i east, 34.045° north. */
function* districts(n: number) {
  for (let i = 0; i < n; i++) {
    const w = -118.265 + 0.01 * i;
    const [e, s, north] = [w + 0.01, 34.045, 34.055];
    const geom: Geometry = { type: 'Polygon', coordinates: [[[w, s], [e, s], [e, north], [w, north], [w, s]]] };
    yield { osmId: 1000n + BigInt(i), name: `d${i}`, level: 6, geom };
  }
}

/** Merges `rows` districts with their boundaries. */
export const loadDistricts = endpoint({
  description: 'Writes districts with their boundaries to the lake.',
  input: t.message('LoadDistrictsRequest', { rows: t.int() }),
  output: t.message('LoadDistrictsReply', { rows: t.bigint() }),
  roles: [member],
  async handler(ctx, req) {
    const written = await ctx.lake().table(district).merge(districts(req.rows));
    return { rows: BigInt(written.rows) };
  },
});

/** The ten pharmacies nearest the point, within 5 km. */
export const nearPharmacies = endpoint({
  description: 'Reads the pharmacies nearest a point.',
  input: t.message('NearPharmaciesRequest', {}),
  output: t.message('NearPharmaciesReply', {
    rows: t.int(),
    // the nearest one's id, its distance in metres and its longitude (0: none)
    nearest: t.bigint(),
    metres: t.double(),
    lon: t.double(),
  }),
  roles: [member],
  async handler(ctx) {
    const rows = await geoNear(ctx.lake().query(poi)).all();
    const first = rows[0];
    if (!first) return { rows: 0, nearest: 0n, metres: 0, lon: 0 };
    const lon = first.geom.type === 'Point' ? first.geom.coordinates[0]! : 0;
    return { rows: rows.length, nearest: first.osmId, metres: first.metres, lon };
  },
});

export default plugin({
  id: 'jobsdemo',
  title: 'Jobs demo',
  description: 'The SDK conformance plugin of background jobs.',
  roles: { member },
  // the api connection of its dependency `tracker` its code may read (`ctx.connection('tracker.api')`)
  usesConnections: ['tracker.api'],
  capabilities: {
    'authz:bypass': {
      reason: "The lake's models copy the estimates and the budgets",
      on: [
        { entity: estimate, ops: ['read'] },
        { entity: budget, ops: ['read'] },
      ],
    },
    'lake:sql': "Answers members' questions about the lake in SQL",
  },
  entities: { task, stage, estimate, budget, document, stageDay, place, zone },
  views: { recentTask, tasksByWeek, longEstimate, placeZone },
  endpoints: { createTask, enqueueReport, refreshReport, cancelRun, addDocument, exportTasks, loadTasks, taskDays: readTaskDays, refreshTables, taskTrail, loadStageDays, stageDays: readStageDays, settleWrites, waitVisible, askLake, loadDistricts, nearPharmacies },
  jobs: { processTask, importFile, dailyReport, heartbeat, flaky, doomed, slow, taskBatch },
  layers: { raw, mart, audit, geo },
  lakeTables: { taskLoad, taskDay, taskHours, issueWeek, budgetCopy, longEstimateCopy, openByDay, district, poi, poiPerDistrict, districtShape },
  lakeDependencies: [trackerIssueDay],
  historyDependencies: [trackerIssue],
});

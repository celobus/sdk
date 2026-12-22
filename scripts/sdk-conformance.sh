#!/usr/bin/env bash
# SDK conformance: the plugins `hello`, `shop` (a UI, its table sorted by a column; catalog revision 7: `visible` by the viewer's roles on a
# screen, a navigation entry and a command; agents with callers, modes, scopes and call scopes, and one with
# no scopes; a scheduled job that starts its agent for a member; a public endpoint and a public raw endpoint with GET and POST;
# `agents:call` naming two agents of other plugins), `notify` (notifications;
# api connections: each OAuth grant with scopes and an audience, a base URL, one without OAuth, their roles),
# `jobsdemo` (background jobs with and without roles, a singleton and a coalesced enqueue, analytic views and the Data Lakehouse, a dependency's api connection
# in uses_connections; geodata: a layer `geo` with the lake tables `district` and `poi` of geometry columns, the models
# `poi_per_district` (a spatial join) and `district_shape` (area and simplify), the entities `place` and `zone` with
# geometry fields (`zone.area` with a spatial index) and the analytic-only view `place_zone` over a spatial join; lake
# SQL as the caller and in the system context, with the capability `lake:sql`; in sdk/conformance/jobs),
# `prefs` (settings, in sdk/conformance/settings; with `--form` it lays its settings form out by hand, with catalog
# texts (a UI of texts only), and checks each change, and must equal descriptor-form.json there) and
# `atlas` (catalog revision 4: time travel with every read, control, grain and option, compare on charts and maps,
# every map layer type, a maps connection; a sessions screen: a sidebar split, a rich list, a state with a phone
# default, a composer's recipients, an assistant in delegated mode with scopes and call scopes that a new session
# starts and a message is sent to, the head's rights from the run's speaker, `agents:call` over every agent (`*`) for
# the sessions screen's other plugins' agents; an entity with a scope on an update, a
# guard's rule and a mask; an endpoint calling the dependency `crm`, whose write the assistant's scopes leave out;
# catalog revision 5: a listings screen with two kanban boards (columns and lanes from queries and listed, rules,
# totals, pages, a card; editable by the viewer's roles and per card, a move by dialog), a gallery with every slot,
# editable as its record says, covers on a record header, a table, a list and a map's popup; catalog revision 6: a
# documents screen with a file store of every option over an entity of documents, and a flat, compact store of a
# client's attachments)
# are declared the same way in every SDK (sdk/conformance/<plugin>/<lang>/);
# each is built, run with --describe, and its output, canonicalized (object keys sorted by `jq -S .`, arrays as
# printed), must equal sdk/conformance/<plugin>/descriptor.json. Each SDK's unit tests then build the conformance query
# (sdk/conformance/query/revenue.json) and must send that tree, from the analytic engine (`engine = ANALYTIC`) too, and
# the conformance queries over jobsdemo's views on the analytic engine: `recent_task` with a time bucket and a relative
# day (sdk/conformance/query/weekly.json), `long_estimate` with a decimal column compared with a fractional value, sent
# as its text (sdk/conformance/query/estimates.json; the view itself compares one in its declaration), and the spatial
# lake query over jobsdemo's `poi` (sdk/conformance/query/geo_near.json: pharmacies within 5 km of a point, with their
# distance in metres, nearest first, the point sent as its GeoJSON text). The lake leg: a
# fake platform (sdk/conformance/jobs/rust/tests/lake.rs) runs each SDK's jobsdemo as a process, sends it the requests
# and job runs of sdk/conformance/jobs/lake.json and checks every lake write chunk (table, mode, filter, key, write,
# last, rows), the answers, the lake query (engine LAKE, the tree of sdk/conformance/query/lake.json), the refreshes of
# the models (table, partition filter, the refusals' statuses), the history reads (whole and per day), a write of
# districts with GeoJSON boundaries and the spatial lake query of sdk/conformance/query/geo_near.json (the nearest
# pharmacies, read back as ids, GeoJSON points and metres), lake SQL (the statement, its parameter, the system
# context's reason; the columns and rows read back as records, cut; a refusal's status); it needs
# cargo for every language. jobsdemo's descriptor holds a model of each kind of source, two histories and an entity
# stored in OLAP with its load; the leg also requests the load, follows its ticket (a status, a wait) and maps every
# refusal and failure code of loads.
# The texts leg: a fake platform (sdk/conformance/hello/rust/tests/texts.rs) runs each SDK's hello, sends it the
# requests of sdk/conformance/hello/texts.json with the workspace's language and checks the text its handler built with
# ctx.text (English in code, Spanish in locales/es.yaml); each SDK's unit tests then draw the shared vectors
# (sdk/conformance/texts/vectors.json, the texts as the screens draw them) and must give every text they list.
#   ./scripts/sdk-conformance.sh [--strict] [rust] [ts] [csharp]
# Default: all three languages; a language whose toolchain is missing is skipped with a note. With --strict (or
# CONFORMANCE_REQUIRE_ALL=1), as in CI, a missing toolchain or conformance plugin fails the run instead.
set -euo pipefail
cd "$(dirname "$0")/.."
STRICT=${CONFORMANCE_REQUIRE_ALL:-0}
[[ "$STRICT" == 1 || "$STRICT" == true ]] && STRICT=1 || STRICT=0
args=()
for a in "$@"; do
  case "$a" in
    --strict) STRICT=1 ;;
    *) args+=("$a") ;;
  esac
done
set -- ${args[@]+"${args[@]}"}
FIXTURE=sdk/conformance/hello/descriptor.json
SHOP=sdk/conformance/shop/descriptor.json
NOTIFY=sdk/conformance/notify/descriptor.json
JOBS=sdk/conformance/jobs/descriptor.json
SETTINGS=sdk/conformance/settings/descriptor.json
SETTINGS_FORM=sdk/conformance/settings/descriptor-form.json
ATLAS=sdk/conformance/atlas/descriptor.json
LANGS=("$@")
[[ ${#LANGS[@]} -eq 0 ]] && LANGS=(rust ts csharp)
command -v jq >/dev/null || { echo "jq is required" >&2; exit 1; }
fail=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

skip() { # why: a skip, or a failure in strict mode
  if [[ $STRICT == 1 ]]; then echo "FAIL $1 (strict)"; fail=1; else echo "skip $1"; fi
}

compare() { # lang, command... (FIXTURE: the expected descriptor)
  local lang=$1; shift
  if ! "$@" --describe >"$tmp/$lang.raw" 2>"$tmp/$lang.err"; then
    echo "FAIL $lang: --describe exited non-zero"; cat "$tmp/$lang.err"; fail=1; return
  fi
  if ! jq -S . "$tmp/$lang.raw" >"$tmp/$lang.json"; then
    echo "FAIL $lang: --describe did not print JSON"; fail=1; return
  fi
  if diff -u "$FIXTURE" "$tmp/$lang.json"; then
    echo "ok   $lang"
  else
    echo "FAIL $lang: the descriptor differs from $FIXTURE (diff above)"; fail=1
  fi
}

query() { # name, pattern its output must show (the tests ran), command...: the SDK's test of the conformance query
  local name=$1 ran=$2; shift 2
  if "$@" >"$tmp/$name.out" 2>&1 && grep -Eq "$ran" "$tmp/$name.out"; then
    echo "ok   $name"
  else
    echo "FAIL $name: the query or its engine differs from its file in sdk/conformance/query (or no test ran)"
    cat "$tmp/$name.out"; fail=1
  fi
}

lake() { # name, the plugin's command: the lake leg against that SDK's jobsdemo
  local name=$1; shift
  if ! command -v cargo >/dev/null; then skip "$name: the lake leg's fake platform needs cargo"; return; fi
  query "$name" '1 passed' env CONFORMANCE_PLUGIN="$*" cargo test -q -p celobus-conformance-jobs --test lake
}

texts() { # name, the plugin's command: the texts leg against that SDK's hello
  local name=$1; shift
  if ! command -v cargo >/dev/null; then skip "$name: the texts leg's fake platform needs cargo"; return; fi
  query "$name" '1 passed' env CONFORMANCE_PLUGIN="$*" cargo test -q -p celobus-conformance-hello --test texts
}

for lang in "${LANGS[@]}"; do
  case "$lang" in
    rust)
      cargo build -q -p celobus-conformance-hello -p celobus-conformance-shop -p celobus-conformance-notify -p celobus-conformance-jobs \
        -p celobus-conformance-settings -p celobus-conformance-atlas
      compare rust target/debug/hello
      FIXTURE=$SHOP compare rust-shop target/debug/shop
      FIXTURE=$NOTIFY compare rust-notify target/debug/notify
      FIXTURE=$JOBS compare rust-jobs target/debug/jobsdemo
      FIXTURE=$SETTINGS compare rust-settings target/debug/prefs
      FIXTURE=$SETTINGS_FORM compare rust-settings-form target/debug/prefs --form
      FIXTURE=$ATLAS compare rust-atlas target/debug/atlas
      query rust-query '1 passed' cargo test -q -p celobus-sdk --lib the_conformance_query_is_the_shared_tree
      query rust-analytic '1 passed' cargo test -q -p celobus-sdk --lib an_analytic_read_names_its_engine
      query rust-view-query '1 passed' cargo test -q -p celobus-conformance-jobs the_conformance_view_query_is_the_shared_tree
      query rust-decimal-query '1 passed' cargo test -q -p celobus-conformance-jobs the_conformance_decimal_query_is_the_shared_tree
      query rust-lake-query '1 passed' cargo test -q -p celobus-conformance-jobs the_conformance_lake_query_is_the_shared_tree
      query rust-geo-query '1 passed' cargo test -q -p celobus-conformance-jobs the_conformance_geo_query_is_the_shared_tree
      lake rust-lake "$PWD/target/debug/jobsdemo"
      texts rust-texts "$PWD/target/debug/hello"
      query rust-text-vectors '1 passed' cargo test -q -p celobus-sdk --lib ctx_text_matches_the_shared_vectors
      ;;
    ts)
      if command -v npm >/dev/null; then
        (cd sdk/node && npm ci --silent && npm run --silent build) >/dev/null
        (cd sdk/conformance/hello/ts && npm ci --silent && npm run --silent build) >/dev/null
        compare ts node sdk/conformance/hello/ts/dist/main.js
        if [[ -d sdk/conformance/shop/ts ]]; then
          (cd sdk/conformance/shop/ts && npm ci --silent && npm run --silent build) >/dev/null
          FIXTURE=$SHOP compare ts-shop node sdk/conformance/shop/ts/dist/main.js
        else
          skip "ts-shop: sdk/conformance/shop/ts is missing"
        fi
        (cd sdk/conformance/notify/ts && npm ci --silent && npm run --silent build) >/dev/null
        FIXTURE=$NOTIFY compare ts-notify node sdk/conformance/notify/ts/dist/main.js
        (cd sdk/conformance/jobs/ts && npm ci --silent && npm run --silent build) >/dev/null
        FIXTURE=$JOBS compare ts-jobs node sdk/conformance/jobs/ts/dist/main.js
        (cd sdk/conformance/settings/ts && npm ci --silent && npm run --silent build) >/dev/null
        FIXTURE=$SETTINGS compare ts-settings node sdk/conformance/settings/ts/dist/main.js
        FIXTURE=$SETTINGS_FORM compare ts-settings-form node sdk/conformance/settings/ts/dist/main.js --form
        (cd sdk/conformance/atlas/ts && npm ci --silent && npm run --silent build) >/dev/null
        FIXTURE=$ATLAS compare ts-atlas node sdk/conformance/atlas/ts/dist/main.js
        query ts-query 'pass 1$' node --test --test-name-pattern "the conformance query is the shared tree" sdk/node/test/query.test.mjs
        query ts-analytic 'pass 1$' node --test --test-name-pattern "the conformance query reads the analytic engine" sdk/node/test/query.test.mjs
        query ts-view-query 'pass 1$' node --test --test-name-pattern "the conformance view query is the shared tree" sdk/node/test/views.test.mjs
        query ts-decimal-query 'pass 1$' node --test --test-name-pattern "the conformance decimal query is the shared tree" sdk/node/test/views.test.mjs
        query ts-geo-query 'pass 1$' node --test --test-name-pattern "the conformance geo query is the shared tree" sdk/node/test/geo.test.mjs
        lake ts-lake node "$PWD/sdk/conformance/jobs/ts/dist/main.js"
        texts ts-texts node "$PWD/sdk/conformance/hello/ts/dist/main.js"
        query ts-text-vectors 'pass 1$' node --test --test-name-pattern "ctx.text matches the shared vectors" sdk/node/test/texts.test.mjs
      else
        skip "ts: node and npm are not installed"
      fi
      ;;
    csharp)
      if command -v dotnet >/dev/null; then
        dotnet build -c Release --nologo -v q sdk/conformance/hello/csharp >/dev/null
        compare csharp dotnet sdk/conformance/hello/csharp/bin/Release/net10.0/Hello.dll
        if [[ -d sdk/conformance/shop/csharp ]]; then
          dotnet build -c Release --nologo -v q sdk/conformance/shop/csharp >/dev/null
          FIXTURE=$SHOP compare csharp-shop dotnet sdk/conformance/shop/csharp/bin/Release/net10.0/Shop.dll
        else
          skip "csharp-shop: sdk/conformance/shop/csharp is missing"
        fi
        dotnet build -c Release --nologo -v q sdk/conformance/notify/csharp >/dev/null
        FIXTURE=$NOTIFY compare csharp-notify dotnet sdk/conformance/notify/csharp/bin/Release/net10.0/Notify.dll
        dotnet build -c Release --nologo -v q sdk/conformance/jobs/csharp >/dev/null
        FIXTURE=$JOBS compare csharp-jobs dotnet sdk/conformance/jobs/csharp/bin/Release/net10.0/Jobsdemo.dll
        dotnet build -c Release --nologo -v q sdk/conformance/settings/csharp >/dev/null
        FIXTURE=$SETTINGS compare csharp-settings dotnet sdk/conformance/settings/csharp/bin/Release/net10.0/Prefs.dll
        FIXTURE=$SETTINGS_FORM compare csharp-settings-form dotnet sdk/conformance/settings/csharp/bin/Release/net10.0/Prefs.dll --form
        dotnet build -c Release --nologo -v q sdk/conformance/atlas/csharp >/dev/null
        FIXTURE=$ATLAS compare csharp-atlas dotnet sdk/conformance/atlas/csharp/bin/Release/net10.0/Atlas.dll
        query csharp-query 'Passed: +1,' dotnet test --nologo -v q sdk/dotnet/Celobus.Sdk.Tests \
          --filter 'FullyQualifiedName~QueryLinqTests.TheConformanceQueryIsTheSharedTree&FullyQualifiedName!~Analytic'
        query csharp-analytic 'Passed: +1,' dotnet test --nologo -v q sdk/dotnet/Celobus.Sdk.Tests \
          --filter FullyQualifiedName~QueryLinqTests.TheConformanceQueryIsTheSharedTreeOnTheAnalyticEngine
        query csharp-view-query 'Passed: +1,' dotnet test --nologo -v q sdk/dotnet/Celobus.Sdk.Tests \
          --filter FullyQualifiedName~ViewTests.TheConformanceViewQueryIsTheSharedTreeOnTheAnalyticEngine
        query csharp-decimal-query 'Passed: +1,' dotnet test --nologo -v q sdk/dotnet/Celobus.Sdk.Tests \
          --filter FullyQualifiedName~ViewTests.TheConformanceDecimalQueryIsTheSharedTreeOnTheAnalyticEngine
        query csharp-geo-query 'Passed: +1,' dotnet test --nologo -v q sdk/dotnet/Celobus.Sdk.Tests \
          --filter FullyQualifiedName~GeoTests.TheNearestPharmaciesAreTheSharedTree
        lake csharp-lake dotnet "$PWD/sdk/conformance/jobs/csharp/bin/Release/net10.0/Jobsdemo.dll"
        texts csharp-texts dotnet "$PWD/sdk/conformance/hello/csharp/bin/Release/net10.0/Hello.dll"
        query csharp-text-vectors 'Passed: +1,' dotnet test --nologo -v q sdk/dotnet/Celobus.Sdk.Tests \
          --filter FullyQualifiedName~TextTests.CtxTextMatchesTheSharedVectors
      else
        skip "csharp: dotnet is not installed"
      fi
      ;;
    *) echo "unknown language $lang (rust, ts, csharp)" >&2; exit 1 ;;
  esac
done
exit $fail

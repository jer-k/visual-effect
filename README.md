# Visual Effect

Visual Effect is a native macOS explorer for local Effect v4 TypeScript projects.
Start with a symptom, an API route or a service name. Follow the graph to the
code that could explain it, inspect the evidence and jump to the source.

The app uses Rune for its native UI and TypeScript for local static analysis.
It shows possible paths through your code. Confirm the path that actually ran
with a reproduction, logs or a runtime trace.

## Run from the checkout

Install the dependencies of the project you want to explore. Visual Effect
uses Node 22 or newer, the Rust toolchain pinned in this repository and Node
on PATH. The development binary loads the analyzer from this checkout.

```sh
npm install
cargo run -- examples/investigation
```

Run without a folder to see recent projects or choose **Explore example**.
Choose **Open folder** or press **⌘O** to switch projects. For a monorepo,
open the root to include the client, contracts and server. The app remembers
up to eight directories in macOS Application Support.

## Investigate an unavailable forecast

The investigation example has a deliberately confusing symptom. A failed
station read or a timeout can both produce a successful HTTP response.

1. Search for **Weather is unavailable** with **⌘F**. Choose `showForecast`.
   The inspector shows the matching literal and its location.
2. Choose **Trace from here**, then search for `make.reading`. The intended
   path crosses the client, `GET /api/forecast`, its handler, the `Forecast`
   service and a provider. **Reverse** flips the direction. Click a step
   to inspect that symbol or its line number to open the source.
3. Look at `make.current`. Its error type is `never`. **Steps** shows where
   `catchTag` and `timeoutOrElse` can turn failure into a null reading.
   Follow the helper to the branch that returns `unavailable`.
4. Select `demo` and choose **Limit providers to this layer**. Inspect
   `Station` in **Composition**. Repeat with `live` to compare the named
   provider choices. Clear the limit to see all candidates.
5. Select `Station` and choose **Impact**. The sidebar lists transitive
   consumers. Choose **Tree** and **Consumers** for an expandable view.
   The example also defines an MCP tool called `forecast_current`.
6. Open **Checks**. The separate wiring example intentionally includes a
   provider cycle, a service without a local layer and a reused service key.

For a larger investigation, see [Following weather through Fridgedoor](docs/fridgedoor.md).

## Investigate across the project

Choose a view above the graph. In **Features**, **Errors** and **Data flow**,
search also looks inside the evidence. Select a summary tile to filter the
list, then select it again to restore every section. Counts refer to matching
entries. Select a row to inspect the symbol, its line number to open that
exact location, or **Show in graph** to continue exploring.

- **Features** brings screens, command and query services, API clients,
  contracts, server code, SQL tables, tools and test files together. A query
  key such as `tasks/ListTaskOccurrences` can associate a service with a
  feature across folders. SQL inspection recognizes literal table names and
  some local SQL identifier bindings. Related tests are filename matches,
  with no guarantee that a particular branch is covered.
- **Errors** starts with an error type or symptom. Try `Weather is unavailable`
  in the example. `StationOffline` can escape from `samples` but is caught
  inside `make.current`. **UI & API** suggests the route and client where
  the fallback may surface. Generic catches, mapping and client matches are
  leads to inspect. Only typed propagation comes directly from the error type.
- **Data flow** starts from a POST, PUT, PATCH or DELETE endpoint. Trace a
  write through candidate methods and same-file helpers to SQL, notifications,
  command invalidations, queries and components. In Fridgedoor, search
  `WriteCompletion`, then check **Server** for the notification and
  **Refresh** for the board and dashboard. A gap means the analyzer could
  not identify a connection. Some writes deliberately have no subscribers.
- **Git** compares a local base ref with the working tree, or two revisions
  such as `main` and a fetched PR branch. Look for added requirements,
  changed contracts, typed errors, new wiring warnings and direct consumers
  in other areas. Ref snapshots read ordinary source and config blobs into
  temporary directories. The comparison never switches branches or installs
  packages. Both sides use the currently installed external dependencies.
  Renamed files can appear as removal and addition. The inspector always
  opens a matching symbol in the current checkout.

## Follow a live Effect request

Open the investigation example and choose **Runtime → Load example**.
The recorded demo contains a successful request and one where two station
attempts fail before the caller recovers. The demo exercises real Effect spans
in a small, separate program. It does not start an HTTP server. Use the
arrows to change requests, **Replay** to walk through spans in start order,
**Step** to advance manually, and **Latest** to follow new traces. Durations
and relative start offsets come from the trace. Replay advances at a fixed
pace. Select a span and switch to **Graph** for the overlay.

To generate fresh requests, run this from the Visual Effect checkout.

```sh
node runtime/demo.mjs /tmp/visual-effect-demo.jsonl
```

Choose **Follow file…** and select that file. Run the command again to append
another pair. **Stop** disconnects the reader. Switching projects disconnects
it too. The reader polls the last 2 MB every 350 ms for changes, retaining up
to 100 traces and 512 spans per trace. Older or very large requests can be
partial. The writer appends until you stop it or rotate the file.

To instrument your own local Node app, copy [the tracer](runtime/tracer.mjs)
beside your entry point so it resolves the project's Effect v4 installation.
Wrap the effect that runs a request or job.

```js
import { Effect } from "effect"
import { visualTracer } from "./tracer.mjs"

const tracer = visualTracer("./.visual-effect.jsonl", console.warn)
const traced = program.pipe(Effect.withSpan("showForecast"), Effect.withTracer(tracer))
await Effect.runPromise(traced)
```

This is an opt-in development tracer. It replaces the tracer for that effect
and writes synchronously on sampled span starts and ends. No network listener
is needed. The file contains span names, trace and parent IDs, timing, status
and optional mapping and retry metadata. Use static names, keep the file out
of version control and avoid putting personal data in names. The tracer
omits arguments, return values, error payloads and other attributes.

The overlay matches a unique symbol name, a literal `Effect.withSpan` or
`Effect.fn` name, or an exact graph ID. Ambiguous names remain unmatched.
Use `Effect.annotateCurrentSpan("visual.effect.id", id)` for an explicit
mapping and `Effect.annotateCurrentSpan("visual.effect.retries", count)`
for an observed retry count. [The demo](runtime/demo.mjs) shows how to
record one span per attempt. A generic retry loop without instrumentation
does not expose individual attempts to the tracer.

## Choose a view

| Question | Where to look |
| --- | --- |
| Which parts of this project talk to one another? | **Domains** groups symbols by feature directory or module. Open a domain, then **Browse this domain** to list its members. |
| What uses this symbol, and what does it use? | **Links** shows incoming and outgoing relationships. **Evidence** gives their source and direction. |
| What do I still have to supply? | **Dependencies** reads the inferred environment. For services it combines the requirements of candidate providers. |
| Which recipe actually names this layer? | **Composition** shows references between named layers and candidate providers for services. |
| How deep does this dependency go? | **Tree** expands in either direction. Repeated references and cycles have different labels. |
| What might break if I change this? | **Impact** follows incoming links. Select a consumer and choose **Show path** to see why it appears. |
| Where do errors disappear? | Search error tags, then inspect **Steps** and **Failure handling** for catches, mapping, retries and timeouts. |
| What changed while I edited? | **Changes** compares with the first snapshot of this session. Select an edited symbol for added and removed links. **Compare from now** resets the baseline. |

Use **⌘F** to search and **Return** to open the first result. You can combine
a domain, kind, file or symbol, such as `weather make.get`. A matching
literal or error tag can take you to the exact line in **Overview**.
Select a trace hop to inspect it without losing the route. **End trace**
opens the inspected symbol in the graph or tree.

**Impact** orders consumers by hop count. When a layer supplies several
services, walking backwards from a dependency through every output can
implicate unrelated consumers. The default search stops at that boundary.
**Include shared outputs** follows those paths too. A kind filter narrows
either list to endpoints, components or other consumers.

Click graph cards to navigate. **⌘[** goes back. Pan by scrolling, reset zoom
with the percentage control and page large neighborhoods independently on
each side. **⌘R** restarts analysis. **Open in editor** uses `code --goto`.
Set `VISUAL_EFFECT_EDITOR` to another executable that accepts the same flag.
If the executable is missing, macOS opens the file without a line number.

**Save report** or **⌘S** writes Markdown with a Mermaid diagram, type
summaries, findings and source locations. It exports a pinned path when
available and otherwise the selected symbol's direct links. Review names,
types and file locations before sharing.

## How to read the evidence

- **Type** comes from the compiler. The analyzer reads the output, error and
  environment of Effect, Stream and Layer values and their factories. A
  generic parameter stays in the signature until it resolves to a concrete
  type. It does not create a missing-service finding on its own. A
  service points toward its candidate providers in the explorer. The raw
  JSON stores a layer's `provides` edge in the opposite direction.
- **Source** records a declaration, reference, binding or syntax pattern.
  A named reference can occur inside a conditional branch or an unused helper.
  Source steps are ordered by position. Up to 100 clues are retained per
  declaration, and snippets are shortened.
- **Inferred** covers client, handler and tool matches by group and operation,
  and catches matched by tag. Ambiguous HTTP contracts are left unlinked.
  Tool detection recognizes the `area("group")` convention in tools folders.
- **Grouped** counts links crossing domain boundaries. Domain names use
  directory conventions, so similarly named areas can merge. Domain edges
  live in their own graph and cannot create shortcuts in a symbol trace.

A trace is a shortest directed path through indexed relationships. It can
include an inferred match. A provider limit narrows service-to-layer choices
to an entry layer and its transitive named layer references. A conditional
factory can still name several alternatives. Cycles, unresolved requirements
and missing handlers are leads for investigation. A runtime adapter, inline
provisioning or a separate project may supply the missing piece.

## Indexing and privacy

The local Node worker discovers `tsconfig.json` files, skips generated folders
and common test paths, and uses TypeScript 7's snapshot API. It reads source
and compiler metadata without executing project modules. Coverage depends
on the installed dependencies, project configuration, resolvable declarations
and the first call signature. Dynamic paths, custom wrappers, generated
clients and anonymous layers can leave gaps.

Source edits refresh the snapshot. Configuration and directory changes trigger
rediscovery. Switching projects closes the previous worker and clears the
comparison baseline. The app stores recent paths locally. Search snippets
remain in memory. The standalone JSON output includes source excerpts and
may contain sensitive project data.

## Verification

```sh
npm test
cargo build
cargo test
npm run test:ui
```

The analyzer tests include a live edit in a temporary copy of the weather
fixture. The Rune suite drives the built debug app, checks rendered text,
controls and window chrome, and saves screenshots in `target/snaps/smoke/`.
To build and test with less parallelism, set `CARGO_BUILD_JOBS=1`,
`CARGO_PROFILE_DEV_DEBUG=0` and `GOMAXPROCS=2` before running the commands.

Capture a native window without launching a watcher or updating recent
folders. For repeated captures, pass a previously saved analyzer response
using `VISUAL_EFFECT_SNAPSHOT`. Keep the response private and outside Git.

```sh
target/debug/visual-effect examples/investigation --snap target/graph.png --theme dark --size 1440x900 --chrome
```

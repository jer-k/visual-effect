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

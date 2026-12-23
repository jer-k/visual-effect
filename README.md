# Visual Effect

Visual Effect is a native macOS explorer for local Effect v4 TypeScript projects.
Start with a symptom, an API route or a service name. Follow the graph to the
code that could explain it, inspect the evidence and jump to the source.

The Rune app and the TypeScript analyzer are under development. The new
investigation workflow still needs its first build and runtime verification.

## Run from the checkout

Install the dependencies of the project you want to explore. Visual Effect
uses Node 22 or newer, the Rust toolchain pinned in this repository and Node
on PATH. The development binary loads the analyzer from this checkout.

```sh
npm install
cargo run -- examples/investigation
```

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
| What might break if I change this? | **Impact** follows incoming links. Use a kind filter to isolate components, endpoints or other consumers. |
| Where do errors disappear? | Search error tags, then inspect **Steps** and **Failure handling** for catches, mapping, retries and timeouts. |
| What changed while I edited? | **Changes** compares with the first snapshot of this session. Select an edited symbol for added and removed links. **Compare from now** resets the baseline. |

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

## Verification commands for the next pass

```sh
npm test
npm run inspect -- examples/investigation
cargo test
cargo run -- examples/weather
cargo run -- ../fridgedoor
```

The smaller weather fixture exercises imported layer aliases, alternative
providers and a typed failure. The investigation fixture covers cross-file
routes, recovery, streams, tools and wiring checks.

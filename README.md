# Visual Effect

A local macOS explorer for Effect v4 projects. Select a service, layer or effect
to see its immediate neighbors, inferred type and declaration. The project
being inspected needs its dependencies installed. The analyzer reads TypeScript
source and type information without importing the application's modules.

## Development

Use Node 22 or newer and the Rust toolchain pinned in this checkout. The
development binary runs the analyzer from this checkout and expects Node on
PATH. Run from the Visual Effect directory.

```sh
npm install
cargo run -- examples/weather
```

To explore a different project, pass a directory as the first argument, use
**Open folder** (⌘O), or choose a recent project. The app remembers up to eight
paths in the macOS Application Support directory. No project opens automatically
on a normal launch.

- **⌘F** searches names and paths. Filters limit the sidebar.
- Click a connected card to focus it. **⌘[** goes back.
- Scroll in either direction to pan. The percentage resets zoom. Large sets
  of neighbors page independently on each side.
- **⌘R** restarts analysis of the active project.
- **Open in editor** uses `code --goto`. Set `VISUAL_EFFECT_EDITOR` to another
  executable accepting that flag. When the command is missing, macOS opens
  the file in its text editor without a line number.

## Reading the graph

In the weather example, select **Weather**. Dependencies shows its consumer
`read` and the `Forecast` requirement of its provider. Composition shows
the available layers. Select **live** to follow its references to
`Weather.layer` and the imported `demo` layer. Switch back to Dependencies
to see that `live` has no remaining requirements.

The analyzer uses the pinned TypeScript 7 snapshot API. It discovers
`tsconfig.json` files below the chosen folder, skips generated directories
and test sources, and checks top-level declarations and class members.
It reads the generic arguments of Effect and Layer types. The inspector
shows the resulting type summaries. A service combines requirements across
candidate providers. Named layer references come from source expressions,
including conditional branches. They do not establish which provider ran.
Anonymous inline layers, overloads beyond the first signature, dynamic
factories and unresolved types can yield incomplete graphs.

The Node worker watches the active directory tree. Source edits update the
compiler snapshot and rebuild the graph. Configuration and directory changes
trigger rediscovery. Switching projects closes the old worker. Only recent
paths persist. The app does not require an account or remote service.

## Checks for later development

```sh
npm test
npm run inspect -- examples/weather
cargo test
cargo run -- ../fridgedoor
```

The standalone inspection command prints a JSON response. The example
exercises an aliased import, alternative providers and a typed failure.
The Rust test checks the dependency and composition views of the same graph.

// Run against the built binary so the native smoke suite never starts a Cargo build.
import assert from "node:assert/strict"
import { execFileSync, spawnSync } from "node:child_process"
import { cpSync, symlinkSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { join } from "node:path"

const scratch = mkdtempSync(join(tmpdir(), "visual-effect-"))
const binary = "target/debug/visual-effect"
const fixture = "examples/investigation"
const destination = "target/snaps/smoke"
const snapshot = join(scratch, "snapshot.json")
const enter = { type: "key", name: "Enter" }
const input = text => ({ type: "type", text, every: 0.001 })
const search = text => ["search", input(text), enter]
const trace = [...search("Weather is unavailable"), "trace", input("make.reading"), enter]

function capture(name, actions, expected, { size = "1280x800", theme = "light", project = fixture, welcome = false } = {}) {
  const script = join(scratch, "script.json")
  const tree = join(scratch, "tree.json")
  const events = [...actions, { type: "move", x: 300, y: 20 }].map((action, i) => ({
    t: 0.15 + i * 0.25,
    ...(typeof action === "string" ? { type: "tap", key: action, hold: 0.05 } : action),
  }))
  writeFileSync(script, JSON.stringify({ events }))
  const env = { ...process.env, VISUAL_EFFECT_SNAPSHOT: snapshot }
  if (welcome) delete env.VISUAL_EFFECT_SNAPSHOT
  const run = spawnSync(binary, [
    ...(welcome ? [] : [project]), "--script", script, "--theme", theme, "--size", size,
    "--at", String(events.at(-1).t + 0.35), "--scale", "1", "--fps", "10", "--chrome",
    "--snap", join(destination, name + ".png"), "--tree", tree,
  ], { env, encoding: "utf8", timeout: 45000 })
  if (run.error) throw run.error
  assert.equal(run.status, 0, name + "\n" + run.stderr)
  assert.match(run.stderr, /\b0 overlapping elements\b/, name)
  const result = JSON.parse(readFileSync(tree, "utf8"))
  assert.deepEqual(result.warnings, [], name)
  for (const { text, rect } of result.elements) {
    if (text) assert.ok(rect[0] + rect[2] <= result.viewport[0] + 1, name + " overflows at " + text)
  }
  const content = result.elements.flatMap(el => [el.key, el.text]).filter(Boolean).join("\n")
  for (const match of expected) assert.match(content, match, name + " missing " + match)
  console.log("✓", name, size, theme)
  return result.elements
}

try {
  mkdirSync(destination, { recursive: true })
  const data = execFileSync(process.execPath, ["analyzer/main.mjs", fixture])
  writeFileSync(snapshot, data)
  const { graph } = JSON.parse(data)
  const forecast = graph.nodes.findIndex(node => node.name === "Forecast")
  const compact = { size: "1040x580", theme: "dark" }
  capture("features", ["view-features"], [/Feature map/, /HTTP contracts/, /Handlers/])
  capture("feature-inspector", ["view-features", "item-0-0", "view-graph"], [/node-2-group:.*ForecastGroup\/current/], compact)
  capture("errors", ["view-errors"], [/Construction sites/, /Typed propagation/, /Catches & transformations/, /StationOffline/], { theme: "dark" })
  capture("error-ui", ["view-errors", "overview-3"], [/Possible user-visible paths/, /Weather is unavailable/], compact)
  capture("find-write", ["view-flow", ...search("requestRefresh")], [/POST \/api\/forecast/, /Search results/])
  capture("find-symptom", ["view-errors", ...search("Weather is unavailable")], [/StationOffline/, /Search results/])
  capture("flow-gaps", ["view-flow", "overview-3"], [/Check manually/, /No explicit command invalidation found/], compact)
  capture("flow", ["view-flow"], [/POST \/api\/forecast/, /HTTP write/, /Possible implementation/, /Notification sites/])
  capture("runtime", ["view-runtime", "load-demo"], [/6 spans/, /2 failed/, /1 retry/, /span-5/], { theme: "dark" })
  capture("overlay", ["view-runtime", "load-demo", "span-1", "view-graph"], [/ms/, /node-2-group:.*ForecastGroup\/current/, /Overlay/], compact)
  capture("step", ["view-runtime", "load-demo", "previous-trace", "replay", "step-span"], [/5 spans/, /0 failed/, /ForecastGroup\/current-Details/], compact)
  const repo = join(scratch, "repo")
  cpSync(fixture, repo, { recursive: true })
  symlinkSync(join(process.cwd(), "node_modules"), join(repo,"node_modules"), "dir")
  const git = (...args) => execFileSync("git", args, { cwd: repo })
  git("init","-q")
  git("add","src","tsconfig.json")
  git("-c","user.email=test@example.com","-c","user.name=Test","-c","commit.gpgsign=false","commit","-qm","example")
  const service = join(repo,"src/forecast/service.ts")
  writeFileSync(service,readFileSync(service,"utf8").replace("Layer.provide(working)", "Layer.provide(disconnected)"))
  capture("git-diff", ["view-git", "compare"], [/Working tree/, /Changed/, /references disconnected/], { project: repo })
  capture("welcome", [], [/Explore an Effect project/], { ...compact, welcome: true })
  capture("open-example", ["example"], [/GET \/api\/forecast/, /node-2-group:/], { welcome: true })
  capture("trace", trace, [/6 hops/, /2 inferred/, /hop-5/, /#make\.reading-Details/], { size: "1440x900" })
  capture("inspect-hop", [...trace, "hop-node-" + forecast, "tab-Evidence"],
    [/hop-5/, /inspector-service:.*#Forecast-Links/, /provided by/], { theme: "dark" })
  capture("recovery", search("make.current"), [/Failure handling/, /timeoutOrElse/, /catchTag/])
  capture("steps", [...search("make.reading"), "tab-Steps"], [/Condition/, /step-0/], compact)
  capture("cycle", ["checks", "service:src/wiring.ts#Left"], [/Possible cycle/, /#Left-Details/], compact)
  const scoped = capture("providers", [...search("demo"), "entry", "clear", ...search("Station"), "Composition"],
    [/One candidate provider/, /node-1-layer:.*#disconnected/, /all-providers/])
  assert.ok(!scoped.some(el => el.key?.startsWith("node-1-") && el.key.endsWith("#working")))
  capture("impact", [...search("Station"), "impact", ...search("showForecast"), "why"],
    [/hop-0/, /From  showForecast/, /#Station-Details/], { theme: "dark" })
  capture("tree", [...search("Station"), "tree", "up"], [/branches/, /Consumers/, /expand-0/])
  capture("domains", ["domains", "domain:forecast", "browse-domain"], [/In forecast/, /#Forecast/])
  capture("no-path", [...search("Station"), "trace", input("Left"), enter], [/No directed path found/])
  capture("no-results", search("no-such-symbol"), [/Try a route fragment/], compact)
  capture("navigate", ["node-0-effect:src/web/card.ts#showForecast", "back", "tab-Evidence"],
    [/inspector-group:.*-Links/, /possible client/, /forecast_current/], compact)
  capture("changes", ["changes", "new-baseline"], [/0 edited/, /Edits appear here/], compact)
} finally {
  rmSync(scratch, { recursive: true, force: true })
}

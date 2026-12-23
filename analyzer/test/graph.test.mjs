import assert from "node:assert/strict"
import { execFileSync, spawn } from "node:child_process"
import { appendFileSync, cpSync, mkdtempSync, rmSync } from "node:fs"
import { once } from "node:events"
import { join } from "node:path"
import { createInterface } from "node:readline"
import { fileURLToPath } from "node:url"
import test from "node:test"
import { localFile } from "../graph.mjs"

test("paths outside the workspace are not editor destinations", () => {
  assert.equal(localFile("/work/app", "/work/app/src/main.ts"), "src/main.ts")
  assert.equal(localFile("/work/app", "/work/app-other/main.ts"), undefined)
})

test("the analyzer separates wiring, outstanding requirements and typed errors", () => {
  const script = fileURLToPath(new URL("../main.mjs", import.meta.url))
  const root = fileURLToPath(new URL("../../examples/weather/", import.meta.url))
  const { graph } = JSON.parse(execFileSync(process.execPath, [script, root], { encoding: "utf8" }))
  assert.equal(graph.files, 2)
  const find = name => {
    const matches = graph.nodes.filter(n => n.name === name)
    assert.equal(matches.length, 1, name)
    return matches[0]
  }
  const links = (from, kind) => graph.edges
    .filter(edge => edge.from === find(from).id && edge.kind === kind)
    .map(edge => graph.nodes.find(n => n.id === edge.to).name).sort()

  assert.equal(find("Weather").at.file, "app.ts")
  assert.equal(find("Forecast").at.file, "provider.ts")
  assert.deepEqual(links("Weather.layer", "requires"), ["Forecast"])
  assert.deepEqual(links("Weather.layer", "provides"), ["Weather"])
  assert.deepEqual(links("live", "references"), ["Weather.layer", "demo"])
  assert.deepEqual(links("disconnected", "references"), ["Weather.layer", "offline"])
  assert.deepEqual(links("live", "requires"), [])
  assert.deepEqual(links("read", "requires"), ["Weather"])
  assert.equal(find("read").error, '"Offline"')
  assert.equal(find("read").output, "number")
})

test("a visible symptom leads through the contract to the recovery code", () => {
  const script = fileURLToPath(new URL("../main.mjs", import.meta.url))
  const root = fileURLToPath(new URL("../../examples/investigation/", import.meta.url))
  const { graph } = JSON.parse(execFileSync(process.execPath, [script, root], { encoding: "utf8" }))
  const find = name => {
    const nodes = graph.nodes.filter(n => n.name === name && n.kind !== "domain")
    assert.equal(nodes.length, 1, name)
    return nodes[0]
  }
  const edge = (from, kind, to) => {
    const match = graph.edges.find(e => e.from === find(from).id && e.to === find(to).id && e.kind === kind)
    assert.ok(match, [from, kind, to].join(" "))
    assert.ok(match.at.line >= 1)
  }
  assert.ok(find("showForecast").steps.some(s => s.text.includes("Weather is unavailable")))
  edge("showForecast", "possible client", "GET /api/forecast")
  edge("forecast_current", "possible tool", "GET /api/forecast")
  edge("GET /api/forecast", "uses schema", "Reading")
  edge("GET /api/forecast", "handled by", "forecast.current")
  edge("forecast.current", "registered in", "handlers")
  edge("forecast.current", "uses binding", "Forecast")
  edge("Forecast.layer", "provides", "Forecast")
  edge("Forecast.layer", "uses", "make")
  edge("make", "defines", "make.current")
  edge("make.current", "uses", "make.reading")
  edge("make.current", "catches tag", "StationOffline")
  assert.ok(find("make.reading").steps.some(s => s.label === "Condition" && s.text.includes("null")))
  assert.ok(find("make.current").steps.some(s => s.label === "Resilience" && s.text.includes("timeoutOrElse")))
  assert.equal(find("make.current").error, "never")
  assert.equal(find("samples").kind, "stream")
  edge("samples", "fails with", "StationOffline")
  assert.ok(find("Left").issues.some(s => s.includes("cycle")))
  assert.ok(find("Missing").issues.some(s => s.includes("no indexed layer")))
  assert.ok(find("Reused").issues.some(s => s.includes("key")))
  assert.equal(find("Forecast").issues.length, 0)
  assert.equal(find("GET /api/forecast").issues.length, 0)
  assert.ok(graph.edges.some(e => e.from === "domain:web" && e.to === "domain:forecast"))
  const ids = new Set(graph.nodes.map(n => n.id))
  for (const e of graph.edges) {
    assert.ok(ids.has(e.from) && ids.has(e.to))
    assert.equal(e.from.startsWith("domain:"), e.to.startsWith("domain:"))
  }
})

test("live edits reindex concrete requirements without inventing generic services", { timeout: 30_000 }, async t => {
  const root = mkdtempSync(fileURLToPath(new URL("../../.watch-test-", import.meta.url)))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  cpSync(new URL("../../examples/weather/", import.meta.url), root, { recursive: true })
  const worker = spawn(process.execPath, [fileURLToPath(new URL("../main.mjs", import.meta.url)), "--worker"],
    { stdio: ["pipe", "pipe", "inherit"], signal: t.signal })
  const closed = once(worker, "close")
  const lines = createInterface({ input: worker.stdout })
  const messages = lines[Symbol.asyncIterator]()
  const next = async () => {
    const { done, value } = await messages.next()
    assert.equal(done, false, "worker stopped before sending a snapshot")
    const response = JSON.parse(value)
    assert.equal(response.generation, 7)
    assert.equal(response.error, undefined)
    assert.equal(response.warning, undefined)
    return response.graph
  }
  try {
    worker.stdin.write(JSON.stringify({ root, generation: 7 }) + "\n")
    const initial = await next()
    assert.equal(initial.nodes.some(n => n.name === "withWeather"), false)
    appendFileSync(join(root, "app.ts"), [
      "",
      "export const withWeather = <A, E, R>(task: Effect.Effect<A, E, R>): Effect.Effect<A, E, R | Weather> => task",
      "",
    ].join("\n"))
    const updated = await next()
    const fn = updated.nodes.find(n => n.name === "withWeather")
    assert.match(fn.input, /\bR\b/)
    assert.equal(fn.error, "E")
    const links = updated.edges.filter(e => e.from === fn.id && ["requires", "fails with"].includes(e.kind))
    assert.deepEqual(links.map(e => updated.nodes.find(n => n.id === e.to).name), ["Weather"])
    assert.equal(updated.nodes.some(n => ["E", "R"].includes(n.name)), false)
  } finally {
    worker.stdin.end()
    lines.close()
    assert.deepEqual(await closed, [0, null])
  }
})

import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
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

import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { cpSync, mkdirSync, symlinkSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import test from "node:test"
import { insights } from "../insights.mjs"
import { compare } from "../compare.mjs"

const run = (...args) => JSON.parse(execFileSync(process.execPath, args, { encoding: "utf8" }))
const items = (list, title) => list.find(s => s.title === title)?.items ?? []

test("a recovered error still has a visible outcome and the write has an explicit gap", () => {
  const { graph } = run("analyzer/main.mjs", "examples/investigation")
  const failure = graph.failures["error:src/forecast/service.ts#StationOffline"]
  assert.equal(items(failure, "Construction sites")[0].title, "disconnected")
  assert.equal(items(failure, "Typed propagation")[0].title, "samples")
  assert.match(items(failure, "Catches & transformations")[0].note, /catchTag/)
  assert.match(items(failure, "Possible user-visible paths").find(i => i.title === "showForecast").note, /Weather is unavailable/)
  const flow = graph.flows["group:src/forecast/domain.ts#ForecastGroup/refresh"]
  assert.equal(items(flow,"Notification sites")[0].title, "make.refresh")
  assert.ok(items(flow, "Check manually").some(i => i.title.includes("invalidation")))
  assert.equal(Object.keys(graph.flows).length, 1)
  assert.equal(items(graph.features.forecast,"MCP tools")[0].title,"forecast_current")
  assert.equal(items(graph.features.forecast,"HTTP contracts").length,2)
  assert.ok(graph.nodes.find(n => n.name === "make.refresh").clues.some(c => c.label === "Span"))
})

test("match command, write helpers, notification, query, provided component and inner subscription", () => {
  const nodes = new Map()
  const edges = []
  const at = { file: "src/tasks/store.ts", line: 10, column: 3 }
  function add(name, kind, clues = [], ui) {
    nodes.set(name, { name, kind, id: name, ui, domain:"tasks", at, steps: [],
      clues: clues.map(([label,text]) => ({ label, text, at })) })
  }
  add("PUT /tasks", "endpoint")
  add("tasks.complete", "handler", [["Delegate","complete"]])
  add("save", "effect")
  add("Save.layer","layer")
  add("Save", "service", [["Invalidate","Read"]], "Commands")
  add("make.complete","effect")
  add("make.write","effect")
  add("make.apply","effect",[["Signal","notify"],["Write","tasks_table"]])
  add("Read","service", [], "Queries")
  add("Board","component")
  add("BoardNoDeps","component",[["Subscribe","Stream.unwrap(HouseholdChanges)"]])
  for (const [from,kind,to] of [
    ["save","possible client","PUT /tasks"],["PUT /tasks","handled by","tasks.complete"],
    ["Save.layer","uses","save"],["Save.layer","provides","Save"],
    ["make.complete","uses","make.write"],["make.write","uses","make.apply"],["make.apply","uses","make.write"],
    ["Board","uses","Read"],["Board","renders","BoardNoDeps"],
  ]) edges.push({ from, kind, to, at })
  const { features, flows } = insights(nodes, edges, ["test/tasks/mutation.test.ts","test/calendar.test.ts"])
  const flow = flows["PUT /tasks"]
  assert.equal(items(flow,"Check manually").length,0)
  assert.equal(items(flow,"Possible implementation")[1].title,"make.write")
  assert.equal(items(flow,"Possible remote refresh")[0].title,"BoardNoDeps")
  assert.equal(items(features.tasks,"Database tables")[0].title,"tasks_table")
  assert.deepEqual(items(features.tasks,"Related tests").map(i=>i.title),["mutation.test.ts"])
})

test("Git comparison reads historical and working dependencies without touching the checkout", t => {
  const root = mkdtempSync(join(process.cwd(), "git-insights-"))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  cpSync("examples/weather", root, { recursive: true })
  writeFileSync(join(root, "package.json"), JSON.stringify({name:"example",type:"module"}))
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8" })
  git("init", "-q")
  const commit = () => {
    git("add", ".")
    git("-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")
  }
  commit()
  const path = join(root, "app.ts")
  const edit = readFileSync(path, "utf8").replace("Layer.provide(sample)", "Layer.provide(offline)")
  writeFileSync(path, edit)
  const diff = (...refs) => run("analyzer/compare.mjs",root,...refs)
  const working = diff("HEAD")
  assert.match(items(working.sections, "Changed").find(i => i.title === "live").note, /references offline/)
  assert.equal(readFileSync(path,"utf8"),edit)
  assert.equal(git("status", "--porcelain")," M app.ts\n")
  commit()
  assert.deepEqual(diff("HEAD^","HEAD").sections,working.sections)
  assert.deepEqual(diff("HEAD").sections,[])
})

test("historical workspace links resolve to the same revision", t => {
  const root = mkdtempSync(join(process.cwd(), "git-workspace-"))
  t.after(() => rmSync(root, { recursive: true, force: true }))
  cpSync("examples/weather", root, { recursive: true })
  const pkg = join(root, "packages", "forecast")
  mkdirSync(pkg, { recursive: true })
  cpSync(join(root, "provider.ts"), join(pkg, "provider.ts"))
  rmSync(join(root, "provider.ts"))
  cpSync(join(root, "tsconfig.json"), join(pkg, "tsconfig.json"))
  writeFileSync(join(pkg, "package.json"), JSON.stringify({name:"@test/forecast",type:"module",exports:"./provider.ts"}))
  writeFileSync(join(root,"package.json"), JSON.stringify({name:"example",type:"module"}))
  const path = join(root,"app.ts")
  writeFileSync(path,readFileSync(path,"utf8").replace("./provider.ts","@test/forecast"))
  const git = (...args) => execFileSync("git", args, { cwd: root })
  git("init", "-q")
  git("add", ".")
  git("-c", "user.name=Test", "-c", "user.email=test@example.com", "-c", "commit.gpgsign=false", "commit", "-qm", "fixture")
  mkdirSync(join(root, "node_modules","@test"), {recursive:true})
  symlinkSync(pkg,join(root,"node_modules","@test","forecast"),"dir")
  symlinkSync(join(process.cwd(),"node_modules","effect"),join(root,"node_modules","effect"),"dir")
  assert.deepEqual(run("analyzer/compare.mjs",root,"HEAD").sections,[])
})

test("Git surfaces contract, environment, error and cycle changes with affected consumers", () => {
  const service = { id:"s",kind:"service",name:"S",domain:"a",at:{file:"s.ts"},issues:[],steps:[] }
  const client = {...service,id:"c",name:"C",domain:"b"}
  const graph = s => ({nodes:[s, client],edges:[{ from:"c",to:"s",kind:"uses" }]})
  const { sections } = compare(graph(service),graph({...service,issues:["Possible cycle"],input:"Store",output:"User",error:"Missing"}))
  assert.equal(items(sections,"New wiring warnings")[0].note,"Possible cycle")
  assert.match(items(sections,"Changed")[0].note,/Store.*Missing.*User/s)
  assert.equal(items(sections,"Direct consumers in other features")[0].title,"C")
})

test("the opt-in tracer records nested failures and retries without serializing inputs", t => {
  const root = mkdtempSync(join(process.cwd(), "trace-insights-"))
  t.after(() => rmSync(root, { recursive: true, force:true }))
  const file = join(root, "demo.jsonl")
  execFileSync(process.execPath, ["runtime/demo.mjs",file])
  const data = readFileSync(file,"utf8")
  assert.doesNotMatch(data,/StationOffline/)
  const records = data.trim().split("\n").map(line => JSON.parse(line))
  assert.equal(new Set(records.map(r => r.trace)).size,2)
  assert.equal(records.filter(r => r.status === "failed").length,2)
  assert.ok(records.some(r => r.parent && r.retries === 1 && r.status === "ok" && r.duration > 0))
  assert.ok(records.every(r => records.some(start => start.id === r.id && start.status === "running")))
})

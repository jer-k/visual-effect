import * as ts from "typescript/unstable/ast"
import { callName, compact, location, visit } from "./source.mjs"

export function clues(root, node, aliases, owner) {
  const add = (label, text) => {
    const at = location(root, node)
    if (at && text) (owner.clues ??= []).push({ label, text, at })
  }
  if (ts.isTaggedTemplateExpression(node) && /sql/i.test(compact(node.tag))) {
    const sql = node.template.getText(node.getSourceFile())
    for (const [,op,name] of sql.matchAll(/\b(from|join|insert\s+into|replace\s+into|update|delete\s+from)\s+\$\{sql\((\w+Table)\)\}/gi)) {
      add(/^(from|join)$/i.test(op) ? "Read" : "Write", name)
    }
    for (const [,op,name] of sql.matchAll(/\b(from|join|insert\s+into|replace\s+into|update|delete\s+from)\s+\$\{(\w+)\}/gi)) {
      const declaration = node.getSourceFile().text.match(new RegExp("\\bconst\\s+" + name + "\\s*=\\s*sql\\((\\w+)\\)"))
      if (declaration && /Table$/i.test(declaration[1])) add(/^(from|join)$/i.test(op) ? "Read" : "Write", declaration[1])
    }
    for (const [,op,table] of sql.matchAll(/\b(from|join|insert\s+into|replace\s+into|update|delete\s+from)\s+["\x60[]?([a-z_]\w*)/gi)) {
      if (!/^(select|set|values)$/i.test(table) && !new RegExp("\\b" + table + "\\s+as\\s*\\(", "i").test(sql)) add(/^(from|join)$/i.test(op) ? "Read" : "Write", table)
    }
  }
  if (ts.isYieldExpression(node) && node.expression && /^(?:\w+\.)?(notify|publish|emit)(?:\(|$)/.test(compact(node.expression))) add("Signal", compact(node))
  if (owner.kind === "handler" && ts.isPropertyAccessExpression(node) && ts.isIdentifier(node.expression))
    add("Delegate", node.name.text)
  if (ts.isNewExpression(node)) add("Construct", compact(node.expression))
  if (ts.isPropertyAssignment(node)) {
    if (node.name.text === "invalidates") {
      visit(node.initializer, child => {
        if (ts.isIdentifier(child) && /^[A-Z]/.test(child.text)) add("Invalidate", child.text)
      })
    }
    if (node.name.text === "query" && ts.isIdentifier(node.initializer)) add("Observe", node.initializer.text)
    if (/^(Received|Changed)/.test(node.name.text)) add("Refresh", compact(node))
  }
  if (!ts.isCallExpression(node)) return
  const name = callName(node, aliases)
  const callee = compact(node.expression, 100)
  if (/^(?:PubSub\.publish|Queue\.offer|SubscriptionRef\.set)/.test(name) ||
    /\.(notify|publish|emit)$/.test(callee) || /\.tap\([^)]*\(\)\s*=>\s*notify\b/.test(compact(node))) add("Signal", compact(node))
  if (/^(Subscription\.make|Stream\.unwrap|PubSub\.subscribe|Stream\.fromSubscription)$/.test(name))
    add("Subscribe", compact(node))
  if (/\.invalidate$/.test(callee)) add("Invalidate", callee.split(".")[0])
  if (name === "Effect.withSpan" || name === "Effect.fn") {
    const arg = node.arguments[0]
    if (arg && ts.isStringLiteral(arg)) add("Span", arg.text)
  }
}

function item(n, note, at = n.at, title = n.name) {
  return { id: n.id, title, note, at }
}
function section(title, items) {
  return { title, items: [...new Map(items.map(i => [[i.id, i.title, i.note, i.at?.line].join("\n"), i])).values()] }
}
const signals = (n, label) => n.clues?.filter(c => c.label === label) ?? []
const fileLine = n => n.at ? n.at.file + ":" + n.at.line : "External type"
const group = n => n.ui && n.detail?.includes("/") && !n.detail.startsWith("@") ? n.detail.split("/")[0] : n.domain
const mutation = n => n.kind === "endpoint" && /^(POST|PUT|PATCH|DELETE) /.test(n.name)

export function insights(nodes, edges, tests) {
  const local = [...nodes.values()].filter(n => n.at)
  const incoming = new Map()
  const outgoing = new Map()
  function push(map, k, v) {
    if (!map.has(k)) map.set(k, [])
    map.get(k).push(v)
  }
  for (const edge of edges) {
    push(incoming, edge.to, edge)
    push(outgoing, edge.from, edge)
  }
  const into = n => incoming.get(n.id) ?? []
  const out = n => outgoing.get(n.id) ?? []
  const grouped = new Map()
  for (const n of local) {
    n.feature = nodes.has("domain:" + group(n)) ? group(n) : n.domain
    push(grouped, n.feature, n)
  }
  const features = Object.create(null)
  const flows = {}
  const failures = {}
  for (const [domain, members] of grouped) {
    const tables = new Map()
    const category = n => n.ui ?? ({
      component: "Screens & components", endpoint: "HTTP contracts", handler: "Handlers",
      service: "Services", layer: "Layers", tool: "MCP tools", schema: "Schemas", error: "Errors",
      stream: "Streams", effect: "Effects", helper: "Helpers", group: "API groups",
    })[n.kind]
    const parts = new Map()
    for (const n of members) {
      push(parts, category(n), item(n, n.detail ?? fileLine(n)))
      if (n.kind === "endpoint") for (const edge of into(n)) {
        if (edge.kind === "possible client") {
          const client = nodes.get(edge.from)
          push(parts, "API clients", item(client, "Calls " + n.name + " · " + fileLine(client), edge.at))
        }
      }
      for (const c of n.clues ?? []) {
        if (["Read", "Write"].includes(c.label)) tables.set(c.text, item(n, n.name + " · " + fileLine(c), c.at, c.text))
      }
    }
    parts.set("Database tables", [...tables.values()])
    parts.set("Related tests", tests.filter(f => f.split("/").some(part => part === domain || part.startsWith(domain + ".")))
      .map(file => ({ title: file.split("/").pop(), note: file, at: { file, line: 1, column: 1 } })))
    const categories = ["Screens & components", "Commands", "Queries", "HTTP contracts", "Handlers", "API clients", "Services",
      "Database tables", "MCP tools", "Related tests", "Errors", "Layers", "Streams", "Schemas", "API groups", "Effects", "Helpers"]
    features[domain] = categories.filter(k => parts.get(k)?.length).map(k => section(k, parts.get(k)))
  }

  // Match both the service binding and method before suggesting a response path.
  function exposure(sources) {
    const surface = new Map()
    const add = (n, note, at) => surface.set(n.id, item(n, note, at))
    const routes = new Set()
    const through = (n, label) => out(n).filter(e => e.kind === label).map(e => nodes.get(e.to))
    const callers = (n, label) => into(n).filter(e => e.kind === label).map(e => nodes.get(e.from))
    for (const n of sources) {
      if (n.kind === "endpoint") routes.add(n)
      if (n.kind === "handler") for (const r of callers(n, "handled by")) routes.add(r)
      if (n.kind === "component") add(n, "References this error directly")
      const services = callers(n, "defines")
        .flatMap(factory => callers(factory, "uses"))
        .flatMap(layer => through(layer, "provides"))
      for (const service of services) {
        for (const handler of callers(service, "uses binding")) {
          if (!signals(handler, "Delegate").some(c => c.text === n.name.split(".").pop())) continue
          for (const r of callers(handler, "handled by")) routes.add(r)
        }
      }
    }
    for (const route of routes) {
      add(route, "Possible response through " + route.detail)
      for (const client of callers(route, "possible client")) {
        const message = client.steps.find(step => step.label === "Literal" && /\s/.test(step.text))
        add(client, "Client of " + route.name + (message ? " · " + message.text : ""), message?.at)
        for (const query of through(client, "provides")) {
          for (const component of callers(query, "uses")) {
            if (component.kind === "component") add(component, "Uses " + query.name)
          }
        }
      }
    }
    return [...surface.values()]
  }

  for (const error of nodes.values()) {
    if (error.kind !== "error") continue
    const creators = [], typed = [], recovered = [], boundaries = [], references = []
    const seen = new Set()
    for (const edge of into(error)) {
      const n = nodes.get(edge.from)
      if (edge.kind === "fails with") typed.push(item(n, "Escapes as " + n.error, edge.at))
      if (edge.kind === "catches tag") {
        const step = n.steps.find(s => s.label === "Handle error" && s.at.line === edge.at.line)
        recovered.push(item(n, step?.text ?? edge.kind, edge.at))
      }
      if (edge.kind === "mentions error") {
        const sites = signals(n, "Construct").filter(c => c.text.split(".").pop() === error.name)
        if (sites.length) for (const c of sites) creators.push(item(n, "Constructs " + error.name, c.at))
        else references.push(item(n, "References " + error.name, edge.at))
      }
      if (!["fails with", "catches tag", "mentions error"].includes(edge.kind) || seen.has(n.id)) continue
      seen.add(n.id)
      for (const step of n.steps) {
        if (step.label === "Transform error" || (step.label === "Handle error" && !step.text.includes("catchTag"))) {
          recovered.push(item(n, "Possible boundary · " + step.text, step.at))
        }
      }
      if (n.kind !== "layer" && n.error === "never") boundaries.push(item(n, "No typed error escapes · " + (n.output ?? "unknown")))
      for (const parent of into(n)) {
        if (!["uses","uses binding","possible client","handled by"].includes(parent.kind)) continue
        const caller = nodes.get(parent.from)
        const handles = caller.steps.filter(s => ["Handle error","Transform error"].includes(s.label))
        for (const step of handles) recovered.push(item(caller, "Caller of " + n.name + " · " + step.text, step.at))
        if (caller.kind === "component" || caller.kind === "endpoint")
          boundaries.push(item(caller, "Refers to " + n.name, parent.at))
      }
    }
    failures[error.id] = [section("Construction sites",creators), section("Typed propagation", typed),
      section("Catches & transformations", recovered), section("Outcomes & callers", boundaries),
      section("Possible user-visible paths", exposure([...seen].map(id => nodes.get(id)))),
      section("Other references", references)].filter(s => s.items.length)
  }

  for (const endpoint of local.filter(mutation)) {
    const members = grouped.get(endpoint.domain) ?? []
    const handlers = out(endpoint).filter(e => e.kind === "handled by").map(e => nodes.get(e.to))
    const clients = into(endpoint).filter(e => e.kind === "possible client").map(e => nodes.get(e.from))
    const commands = []
    const callers = new Set(clients)
    for (const n of clients) for (const e of into(n)) if (e.kind === "uses") callers.add(nodes.get(e.from))
    for (const n of callers) {
      for (const e of out(n)) if (e.kind === "provides" && nodes.get(e.to).ui === "Commands") commands.push(nodes.get(e.to))
      if (n.ui === "Commands") commands.push(n)
    }
    const methods = new Set(handlers.flatMap(h => signals(h, "Delegate").map(c => c.text)))
    const stores = members.filter(n => methods.has(n.name.split(".").pop()) && ["effect","helper"].includes(n.kind))
    const actions = [...new Set([...commands, ...clients])]
    const reached = new Map(stores.map(n => [n, "Candidate method"]))
    const calledBy = new Map()
    for (const [n] of reached) {
      for (const e of out(n)) {
        const to = nodes.get(e.to)
        if (e.kind === "uses" && to.at?.file === n.at.file && ["effect","helper"].includes(to.kind) && !reached.has(to)) {
          reached.set(to, "Called by " + n.name)
          calledBy.set(to, n)
        }
      }
    }
    const relevant = new Set(stores)
    for (const [n] of reached) {
      if (!signals(n, "Write").length && !signals(n, "Signal").length) continue
      for (let cursor = n; cursor && !relevant.has(cursor); cursor = calledBy.get(cursor)) relevant.add(cursor)
    }
    const writes = [...reached].filter(([n]) => relevant.has(n))
      .flatMap(([n,via]) => [item(n, via + " · " + fileLine(n)),
      ...signals(n, "Write").map(c => item(n, "SQL write · " + c.text, c.at))])
    const notify = [...reached.keys()].flatMap(n => signals(n, "Signal").map(c => item(n, c.text, c.at)))
    const invalidations = commands.flatMap(n => signals(n, "Invalidate").map(c => item(n, n.name + " invalidates " + c.text, c.at, c.text)))
    const names = new Set(invalidations.map(i => i.title))
    const reads = local.filter(n => n.ui === "Queries" && names.has(n.name))
    const observers = local.filter(n => n.kind === "component" && (signals(n, "Observe").some(c => names.has(c.text)) ||
      out(n).some(e => reads.includes(nodes.get(e.to)))))
    for (const wrapper of [...observers]) {
      for (const edge of out(wrapper)) {
        const inner = nodes.get(edge.to)
        if (edge.kind === "renders" && inner.at?.file === wrapper.at.file &&
            inner.name === wrapper.name + "NoDeps" && !observers.includes(inner)) observers.push(inner)
      }
    }
    const subscribers = observers.flatMap(n => [...signals(n,"Subscribe"),...signals(n,"Refresh")]
      .filter(c => /HouseholdChanges|Received\w*Change|refresh|"changes"/i.test(c.text)).map(c => item(n, c.text, c.at)))
    const gaps = []
    if (!clients.length) gaps.push("No indexed client call")
    if (!handlers.length) gaps.push("No indexed handler")
    if (!notify.length) gaps.push("No direct notification found on a candidate method")
    if (!invalidations.length) gaps.push("No explicit command invalidation found")
    if (names.size && !observers.length) gaps.push("No component linked to the invalidated queries")
    if (!subscribers.length) gaps.push("No change subscription matched on linked screens")
    flows[endpoint.id] = [
      section("Client & command", actions.map(n=>item(n, fileLine(n)))),
      section("HTTP write", [item(endpoint, endpoint.detail), ...handlers.map(h=>item(h, "Inferred handler"))]),
      section("Possible implementation", writes), section("Notification sites", notify),
      section("Local invalidation", invalidations),
      section("Queries", reads.map(n=>item(n, fileLine(n)))), section("Query consumers", observers.map(n=>item(n, fileLine(n)))),
      section("Possible remote refresh", subscribers),
      section("Check manually", gaps.map(title=>({title,note:"Helpers and runtime wiring can hide this step."}))),
    ].filter(s => s.items.length)
  }
  return { features, flows, failures }
}

import { domainOf } from "./source.mjs"

// Domain edges form a separate graph. A path between two symbols must never
// jump through a folder just because their declarations share a directory.
export function domains(nodes, edges, link) {
  const groups = new Map()
  for (const node of nodes.values()) {
    node.domain = domainOf(node.at?.file)
    if (!node.at) continue
    const id = "domain:" + node.domain
    if (!groups.has(id)) groups.set(id, {
      id, name: node.domain, kind: "domain", domain: node.domain, count: 0, steps: [], issues: [],
    })
    const group = groups.get(id)
    group.count++
    if (node.issues.length) group.steps.push({ label: "Check", text: node.name + " · " + node.issues[0], at: node.at })
  }
  const pairs = new Map()
  for (const edge of edges) {
    const reverse = edge.kind === "provides"
    const a = nodes.get(reverse ? edge.to : edge.from)
    const b = nodes.get(reverse ? edge.from : edge.to)
    if (!a?.at || !b?.at || a.domain === b.domain) continue
    const from = "domain:" + a.domain
    const to = "domain:" + b.domain
    const key = JSON.stringify([from, to])
    if (!pairs.has(key)) pairs.set(key, { from, to, count: 0, at: edge.at })
    pairs.get(key).count++
    const group = groups.get(from)
    if (group.steps.length < 100) group.steps.push({
      label: b.domain, at: edge.at ?? a.at,
      text: a.name + " " + (reverse ? "provided by" : edge.kind) + " " + b.name,
    })
  }
  for (const { from, to, count, at } of pairs.values()) link(from, to, count + (count === 1 ? " link" : " links"), at)
  for (const group of groups.values()) {
    group.detail = group.count + (group.count === 1 ? " symbol" : " symbols")
    nodes.set(group.id, group)
  }
}

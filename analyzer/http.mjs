import * as ts from "typescript/unstable/ast"
import { callName, compact, literal, location, visit } from "./source.mjs"

function option(object, name) {
  if (!object || !ts.isObjectLiteralExpression(object)) return
  return object.properties.find(p => p.name?.text === name)?.initializer
}

// Keep contract matching scoped by group and operation. Duplicate contracts
// remain distinct and cannot be linked by name alone.
export function httpIndex(root, nodes, link) {
  const contracts = new Map()
  const sites = []
  const handlers = new Set()
  const constants = new WeakMap()

  function string(node) {
    if (!node || !ts.isIdentifier(node)) return literal(node)
    const source = node.getSourceFile()
    if (!constants.has(source)) {
      const values = new Map()
      for (const st of source.statements) {
        if (ts.isVariableStatement(st)) {
          for (const d of st.declarationList.declarations) values.set(d.name.text, literal(d.initializer))
        }
      }
      constants.set(source, values)
    }
    return constants.get(source).get(node.text)
  }

  function group(entry, name) {
    const { id, decl, aliases, body } = entry
    const calls = []
    for (const part of decl.heritageClauses ?? [body]) {
      visit(part, node => {
        const match = callName(node, aliases)?.match(/^HttpApiEndpoint\.(get|post|put|patch|del|delete|head|options)$/)
        if (match) calls.push([node, match[1].toUpperCase()])
      })
    }
    for (const [node, method] of calls) {
      const [key, path, options] = node.arguments
      const action = string(key)
      if (!action) continue
      const keyName = name + "." + action
      const endpoint = id + "/" + action
      const route = (method === "DEL" ? "DELETE" : method) + " " + (string(path) ?? compact(path))
      const facts = { id: endpoint, kind: "endpoint", name: route, detail: keyName,
        at: location(root, node), output: compact(option(options, "success")),
        error: compact(option(options, "error")), input: compact(option(options, "payload") ?? option(options, "query")),
        steps: [], issues: [] }
      nodes.set(endpoint, facts)
      link(id, endpoint, "declares", facts.at)
      if (!contracts.has(keyName)) contracts.set(keyName, [])
      contracts.get(keyName).push(endpoint)
      entry.collect(endpoint, node)
    }
  }

  function inspect(entry, node, owner) {
    if (!ts.isCallExpression(node)) return
    const expr = node.expression
    const path = callName(node, entry.aliases)
    if (path === "HttpApiBuilder.group") {
      const name = string(node.arguments[1])
      if (!name) return
      visit(node.arguments[2], call => {
        if (!ts.isCallExpression(call) || !ts.isPropertyAccessExpression(call.expression) ||
            !["handle", "handleRaw"].includes(call.expression.name.text)) return
        const action = string(call.arguments[0])
        if (!action) return
        const at = location(root, call.expression.name)
        const id = owner + "/handle/" + name + "." + action
        nodes.set(id, { id, name: name + "." + action, kind: "handler", at, steps: [], issues: [] })
        link(id, owner, "registered in", at)
        sites.push({ key: name + "." + action, id, at, handler: true })
        entry.collect(id, call.arguments[1])
      })
    }
    if (ts.isPropertyAccessExpression(expr) && ts.isPropertyAccessExpression(expr.expression)) {
      const group = expr.expression.name.text
      const action = expr.name.text
      sites.push({ key: group + "." + action, id: owner, at: location(root, expr.name) })
    }
  }

  function tools(source, file) {
    const areas = new Map()
    for (const st of source.statements) {
      if (!ts.isVariableStatement(st)) continue
      for (const decl of st.declarationList.declarations) {
        const init = decl.initializer
        if (!init || !ts.isCallExpression(init) || init.expression.text !== "area") continue
        const name = string(init.arguments[0])
        if (name) areas.set(decl.name.text, name)
      }
    }
    if (!areas.size) return
    visit(source, call => {
      if (!ts.isCallExpression(call)) return
      const group = areas.get(call.expression.text)
      if (!group) return
      const [operation, tool, options] = call.arguments
      const name = string(tool)
      const action = string(operation)
      if (!name || !action) return
      const id = "tool:" + file + "#" + name
      const at = location(root, call)
      const description = option(options, "description")
      const steps = description ? [{ label: "Description", text: compact(description), at: location(root, description) }] : []
      nodes.set(id, { id, at, kind: "tool", name, detail: group + "." + action, steps, issues: [] })
      sites.push({ key: group + "." + action, at, id, tool: true })
    })
  }

  function finish() {
    for (const site of sites) {
      const matches = contracts.get(site.key) ?? []
      if (matches.length !== 1) {
        if (site.handler) nodes.get(site.id).issues.push(matches.length ?
          "Several contracts match this handler. Inspect the API group." :
          "No matching endpoint was indexed. Check the group name and endpoint key.")
        continue
      }
      const [target] = matches
      if (site.handler) {
        link(target, site.id, "handled by", site.at)
        handlers.add(target)
      } else if (site.id !== target) {
        link(site.id, target, site.tool ? "possible tool" : "possible client", site.at)
      }
    }
    for (const matches of contracts.values()) {
      for (const id of matches) {
        if (matches.length > 1) nodes.get(id).issues.push("This group and operation name appears in multiple contracts.")
        else if (!handlers.has(id)) nodes.get(id).issues.push("No handler found in this folder. It may live in a different project or use a helper.")
      }
    }
  }

  return { group, inspect, finish, tools }
}

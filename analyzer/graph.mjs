import { clues, insights } from "./insights.mjs"
import { createHash } from "node:crypto"
import { domains } from "./domains.mjs"
import { findings } from "./findings.mjs"
import { SignatureKind, SymbolFlags, TypeFlags } from "typescript/unstable/sync"
import * as ts from "typescript/unstable/ast"
import { candidates, callName, compact, literal, localFile, location, moduleNames, step, visit } from "./source.mjs"
import { httpIndex } from "./http.mjs"
export { localFile } from "./source.mjs"

function parts(type) {
  if (type.isUnionType()) return type.getTypes().flatMap(parts)
  // Keep unbound parameters in the displayed signature. They do not identify
  // concrete services, providers or failures until the caller supplies a type.
  return type.flags & (TypeFlags.Never | TypeFlags.TypeParameter) ? [] : [type]
}

function classify(checker, type) {
  if (!type || type.isErrorType() || !type.isTypeReference()) return
  const name = type.getSymbol()?.name
  if (!["Layer", "Effect", "Stream"].includes(name)) return
  if (!checker.getPropertyOfType(type, "~effect/" + name)) return
  const args = checker.getTypeArguments(type)
  if (args.length === 3) return { kind: name.toLowerCase(), args }
}

function identify(checker, type, decl, aliases, nested) {
  if (!type || type.isErrorType()) return
  const direct = classify(checker, type)
  if (direct) return direct
  if (!nested) {
    let key
    let group
    let ui
    let tagged = false
    let tag
    const expressions = decl.heritageClauses ?? (decl.initializer ? [decl.initializer] : [])
    for (const expression of expressions) {
      visit(expression, node => {
        if (ts.isFunctionLikeDeclaration(node) || ts.isObjectLiteralExpression(node)) return false
        if (!ts.isCallExpression(node)) return
        const inner = ts.isCallExpression(node.expression) ? node.expression : node
        const path = callName(inner, aliases)
        if (path === "HttpApiGroup.make") group = literal(node.arguments[0])
        if (path === "Query.Service") ui = "Queries"
        if (path === "Command.Service") ui = "Commands"
        if (path === "Context.Service" || ui) key ??= literal(node.arguments[0])
        if (path === "Schema.TaggedError" || path === "Data.TaggedError") {
          tagged = true
          tag ??= literal(node.arguments[0])
        }
      })
    }
    if (group) return { kind: "group", group }
    if (tagged) return { kind: "error", tag }
    if (key || checker.getPropertyOfType(type, "~effect/Context/Service")) return { kind: "service", key, ui }
    if (checker.getPropertyOfType(type, "~effect/ui/Component")) return { kind: "component" }
    if (checker.getPropertyOfType(type, "~effect/Schema/Schema")) return { kind: "schema" }
  }
  const signature = checker.getSignaturesOfType(type, SignatureKind.Call)[0]
  if (signature) return classify(checker, checker.getReturnTypeOfSignature(signature))
}

function siteKey(symbol) {
  const site = symbol?.valueDeclaration ?? symbol?.declarations[0]
  if (site) return site.path + ":" + site.index
}

function sourceEntries(root, projects, files, http) {
  const entries = []
  for (const { checker, program, rootFiles } of projects) {
    for (const path of rootFiles) {
      const file = localFile(root, path)
      if (!file || files.has(file) || !/\.[cm]?tsx?$/.test(file) ||
          /\.d\.[cm]?ts$|\.(spec|test)\.tsx?$|(^|\/)(node_modules|test|tests|__tests__|dist|build|target)\//.test(file)) continue
      const source = program.getSourceFile(path)
      if (!source) continue
      files.add(file)
      if (file.includes("tools/")) http.tools(source, file)
      const aliases = moduleNames(source)
      const items = candidates(source)
      if (!items.length) continue
      const names = items.map(d => d.decl.name)
      const types = checker.getTypeAtLocation(names)
      const symbols = checker.getSymbolAtLocation(names)
      for (const [i, { decl, name, body, nested }] of items.entries()) {
        let info = identify(checker, types[i], decl, aliases, nested)
        if (!info && body && (ts.isFunctionDeclaration(decl) || ts.isArrowFunction(body) || ts.isFunctionExpression(body))) {
          info = { kind: "helper" }
        }
        if (!info) continue
        const id = info.kind + ":" + file + "#" + name
        entries.push({ checker, aliases, decl, body, name, id, site: siteKey(symbols[i]), ...info })
      }
    }
  }
  return entries
}

export function analyze(root, projects, tests = []) {
  const nodes = new Map()
  const edges = new Map()
  const bySite = new Map()
  const byDecl = new Map()
  const files = new Set()
  const keys = new Map()
  const tags = new Map()
  const caught = []
  const bindings = new Map()
  const link = (from, to, kind, at) => {
    const key = JSON.stringify([from, to, kind])
    if (!edges.has(key)) edges.set(key, { from, to, kind, at })
  }
  const http = httpIndex(root, nodes, link)
  const entries = sourceEntries(root, projects, files, http)
  for (const { decl, id, name, kind, key, group, tag, site, ui } of entries) {
    const at = location(root, decl.name)
    const revision = createHash("sha256").update(decl.getText(decl.getSourceFile())).digest("hex")
    const node = { id, name, kind, at, revision, ui, detail: key ?? group ?? tag, steps: [], issues: [] }
    nodes.set(id, node)
    byDecl.set(decl, id)
    if (site) bySite.set(site, id)
    if (tag) tags.set(tag, tags.has(tag) ? null : id)
    if (key) {
      if (!keys.has(key)) keys.set(key, [])
      keys.get(key).push(node)
    }
  }
  for (const [key, services] of keys) {
    if (services.length < 2) continue
    for (const n of services) n.issues.push("Service key “" + key + "” is also declared by " +
      services.filter(other => n !== other).map(other => other.at?.file).join(", ") + ". Check for accidental sharing.")
  }

  for (const { checker, body } of entries) {
    if (!body) continue
    visit(body, node => {
      if (node !== body && byDecl.has(node)) return false
      if (!ts.isVariableDeclaration(node) || !node.initializer || !ts.isIdentifier(node.name) ||
          !ts.isYieldExpression(node.initializer)) return
      const value = node.initializer.expression
      if (!value || !ts.isIdentifier(value)) return
      const [variable, symbol] = checker.getSymbolAtLocation([node.name, value])
      let target = symbol
      if (target?.flags & SymbolFlags.Alias) target = checker.getAliasedSymbol(target)
      const service = bySite.get(siteKey(target))
      const local = siteKey(variable)
      if (local && nodes.get(service)?.kind === "service") bindings.set(local, service)
    })
  }
  for (const entry of entries) {
    const { id, checker, decl, body, args, kind, group, aliases } = entry
    const owner = nodes.get(id)
    const display = t => checker.typeToString(t, decl)
    function typeNode(t, expected) {
      const symbol = t.getSymbol() ?? t.getAliasSymbol()
      const target = bySite.get(siteKey(symbol))
      const label = display(t)
      if (target && nodes.get(target).kind === expected && !label.includes("<")) return target
      const site = symbol?.declarations[0]
      const declaration = site && !site.path.includes("node_modules/") ? site.resolve() : undefined
      const path = declaration?.getSourceFile().fileName ?? site?.path
      const local = path && localFile(root, path)
      const unit = symbol && path && !symbol.name.startsWith("__")
      const key = unit ? (local ?? path) + "#" + symbol.name : t.isLiteralType() ? "literal" : id
      const ref = expected + ":" + key + (!unit || label.includes("<") ? ":" + label : "")
      if (!nodes.has(ref)) nodes.set(ref, {
        id: ref, name: label, kind: expected, at: location(root, declaration?.name ?? declaration),
        steps: [], issues: [],
      })
      return ref
    }

    if (args) {
      const [output, error, input] = args
      Object.assign(owner, { output: display(output), error: display(error), input: display(input) })
      for (const t of parts(input)) link(id, typeNode(t, "service"), "requires", owner.at)
      for (const t of parts(error)) link(id, typeNode(t, "error"), "fails with", owner.at)
      if (kind === "layer") {
        for (const t of parts(output)) link(id, typeNode(t, "service"), "provides", owner.at)
      }
    }

    entry.collect = (from, expression) => {
      const names = []
      const n = nodes.get(from)
      const seen = new Set()
      const record = (label, node) => {
        const at = location(root, node)
        if (!at || n.steps.length >= 100) return
        const key = label + at.line + "." + at.column
        if (seen.has(key)) return
        seen.add(key)
        n.steps.push({ label, text: compact(node), at })
      }
      visit(expression, node => {
        if (node !== expression && byDecl.has(node)) {
          link(from, byDecl.get(node), "defines", location(root, node.name))
          return false
        }
        if (ts.isTypeNode(node) && !ts.isExpressionWithTypeArguments(node)) return false
        if (ts.isIdentifier(node) && !(ts.isVariableDeclaration(node.parent) && node === node.parent.name)) names.push(node)
        clues(root, node, aliases, n)
        const action = step(node, aliases)
        if (action) record(...action)
        if (ts.isStringLiteral(node) && node.text.length >= 3 && node.text.length <= 120 &&
            !ts.isImportDeclaration(node.parent) && !node.text.startsWith("~effect/")) record("Literal", node)
        if (ts.isCallExpression(node)) {
          const operation = callName(node, aliases)
          if (operation === "Effect.catchTag" || operation === "Effect.catchTags") {
            const [first, second] = node.arguments
            const at = location(root, node)
            if (operation === "Effect.catchTags") {
              const cases = second && ts.isObjectLiteralExpression(second) ? second : first
              if (cases && ts.isObjectLiteralExpression(cases)) for (const property of cases.properties) {
                if (property.name?.text) caught.push({ from, tag: property.name.text, at })
              }
            } else {
              const value = first && (literal(first) || ts.isArrayLiteralExpression(first)) ? first : second
              for (const arg of value && ts.isArrayLiteralExpression(value) ? value.elements : [value]) {
                const tag = literal(arg)
                if (tag) caught.push({ from, tag, at })
              }
            }
          }
          if (n.kind !== "endpoint" && n.kind !== "handler") http.inspect(entry, node, from)
        }
      })
      if (!names.length) return
      const symbols = checker.getSymbolAtLocation(names)
      for (const [i, name] of names.entries()) {
        let sym = symbols[i]
        if (sym?.flags & SymbolFlags.Alias) sym = checker.getAliasedSymbol(sym)
        const site = siteKey(sym)
        const to = bySite.get(site) ?? bindings.get(site)
        if (!to || from === to) continue
        const target = nodes.get(to)
        const relation = bindings.has(site) ? "uses binding"
          : target.kind === "layer" ? "references"
          : target.kind === "schema" ? "uses schema"
          : target.kind === "error" ? "mentions error"
          : target.kind === "component" ? "renders"
          : "uses"
        if (relation === "uses" && ["requires", "provides"].some(r => edges.has(JSON.stringify([from, to, r])))) continue
        link(from, to, relation, location(root, name))
      }
    }
    if (group) http.group(entry, group)
    else if (body) entry.collect(id, body)
    else for (const heritage of decl.heritageClauses ?? []) entry.collect(id, heritage)
    if (ts.isClassDeclaration(decl.parent)) {
      const ownerId = byDecl.get(decl.parent)
      if (ownerId && kind !== "layer") link(ownerId, id, "defines", owner.at)
    }
  }
  http.finish()
  for (const { from, tag, at } of caught) {
    const target = tags.has(tag) ? tags.get(tag) : "error:literal:" + JSON.stringify(tag)
    if (target && nodes.has(target)) link(from, target, "catches tag", at)
  }
  // Retain ordinary functions only when reached from an Effect declaration.
  const dependencies = new Map()
  for (const edge of edges.values()) {
    if (!dependencies.has(edge.from)) dependencies.set(edge.from, [])
    dependencies.get(edge.from).push(edge.to)
  }
  const reachable = new Set()
  const queue = [...nodes.values()].filter(n => n.kind !== "helper").map(n => n.id)
  while (queue.length) {
    const id = queue.pop()
    if (reachable.has(id)) continue
    reachable.add(id)
    for (const to of dependencies.get(id) ?? []) queue.push(to)
  }
  for (const id of nodes.keys()) if (!reachable.has(id)) nodes.delete(id)
  for (const [key, edge] of edges) if (!nodes.has(edge.from) || !nodes.has(edge.to)) edges.delete(key)
  findings(nodes, edges.values())
  domains(nodes, edges.values(), link)
  return {
    ...insights(nodes, edges.values(), tests),
    files: files.size,
    nodes: [...nodes.values()].sort((a, b) => a.name.localeCompare(b.name) || a.id.localeCompare(b.id)),
    edges: [...edges.values()],
  }
}

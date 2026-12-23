import { isAbsolute, relative, sep } from "node:path"
import * as ts from "typescript/unstable/ast"

export function localFile(root, path) {
  const file = relative(root, path)
  if (!file || file === ".." || file.startsWith(".." + sep) || isAbsolute(file)) return
  return file.split(sep).join("/")
}

export function location(root, node) {
  if (!node) return
  const source = node.getSourceFile()
  const file = localFile(root, source.fileName)
  if (!file || file.includes("node_modules/")) return
  const { line, character } = source.getLineAndCharacterOfPosition(node.getStart(source))
  return { file, line: line + 1, column: character + 1 }
}

export function domainOf(file) {
  if (!file) return "External"
  const segments = file.split("/")
  const base = segments.pop().replace(/\.[cm]?tsx?$/, "")
  const src = segments.lastIndexOf("src")
  const parts = segments.slice(src + 1)
  if (["queries", "pages", "tools"].includes(parts[0])) return parts[1] ?? base
  if (parts.length) return parts[0]
  return ["index", "api", "main"].includes(base) ? segments[src - 1] ?? "Root" : base
}

export function visit(node, fn) {
  if (node && fn(node) !== false) node.forEachChild(child => { visit(child, fn) })
}

export function literal(node) {
  if (node && (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node))) return node.text
}

export function compact(node, limit = 165) {
  if (!node) return
  const source = node.getSourceFile()
  const start = node.getStart(source)
  const value = source.text.slice(start, Math.min(node.end, start + limit * 3)).replace(/\s+/g, " ").trim()
  return value.length > limit ? value.slice(0, limit - 1) + "…" : value
}

export function moduleNames(source) {
  const aliases = new Map()
  for (const st of source.statements) {
    if (!ts.isImportDeclaration(st)) continue
    const path = literal(st.moduleSpecifier)
    const bindings = st.importClause?.namedBindings
    if (!bindings || !/^effect(?:\/|$)/.test(path)) continue
    if (ts.isNamedImports(bindings)) {
      for (const spec of bindings.elements) aliases.set(spec.name.text, (spec.propertyName ?? spec.name).text)
    } else if (ts.isNamespaceImport(bindings)) {
      aliases.set(bindings.name.text, path.split("/").pop())
    }
  }
  return aliases
}

export function callName(call, aliases) {
  if (!ts.isCallExpression(call)) return
  const expr = call.expression
  if (!ts.isPropertyAccessExpression(expr) || !ts.isIdentifier(expr.expression)) return
  const owner = aliases.get(expr.expression.text)
  return owner && owner + "." + expr.name.text
}

function* topLevel(source) {
  for (const st of source.statements) {
    if (ts.isVariableStatement(st)) {
      for (const d of st.declarationList.declarations) {
        if (d.initializer && ts.isIdentifier(d.name)) yield d
      }
    } else if (ts.isFunctionDeclaration(st) && st.name && st.body) {
      yield st
    } else if (ts.isClassDeclaration(st) && st.name) {
      yield st
      for (const member of st.members) {
        if ((ts.isPropertyDeclaration(member) || ts.isMethodDeclaration(member)) &&
            ts.isIdentifier(member.name) && (member.initializer || member.body)) yield member
      }
    }
  }
}

export function candidates(source) {
  const out = []
  for (const decl of topLevel(source)) {
    const parent = decl.parent
    const name = ts.isClassDeclaration(parent) ? parent.name.text + "." + decl.name.text : decl.name.text
    const body = decl.initializer ?? decl.body
    out.push({ decl, name, body })
    if (!body) continue
    // Include factory-local operations, e.g. make.read and make.update.
    const counts = new Map()
    visit(body, child => {
      const fn = ts.isFunctionDeclaration(child) && child.name && child.body
      if (!fn && (!ts.isVariableDeclaration(child) || !child.initializer || !ts.isIdentifier(child.name))) return
      if (!fn && !ts.isCallExpression(child.initializer) && !ts.isArrowFunction(child.initializer)) return
      const nested = name + "." + child.name.text
      const count = (counts.get(nested) ?? 0) + 1
      counts.set(nested, count)
      out.push({ decl: child, name: count === 1 ? nested : nested + " (" + count + ")", body: child.initializer ?? child.body, nested: true })
    })
  }
  return out
}

const operations = new Map()
for (const [group, names] of Object.entries({
  "Handle error": "catch catchTag catchTags catchCause catchIf catchFilter match matchEffect orElse orDie ignore exit result",
  "Transform error": "mapError mapBoth mapErrorCause",
  "Failure": "fail failCause die dieMessage",
  "Resilience": "timeout timeoutOrElse timeoutOption retry retryOrElse repeat schedule",
  "Concurrency": "all forEach forkChild forkScoped forkDetach forkIn race raceAll raceFirst zip",
  "Lifetime": "acquireRelease acquireUseRelease scoped addFinalizer ensuring onExit onInterrupt",
  "Supply": "provide provideMerge provideService provideServiceEffect merge mergeAll fresh unwrap effect effectDiscard succeed",
  "Stream": "runCollect runDrain runForEach buffer grouped groupedWithin mapEffect",
  "Trace": "withSpan annotateCurrentSpan logError logWarning",
})) {
  for (const name of names.split(" ")) operations.set(name, group)
}

export function step(node, aliases) {
  if (ts.isIfStatement(node)) return ["Condition", node.expression]
  if (ts.isYieldExpression(node)) return ["Yield", node.expression ?? node]
  if (ts.isThrowStatement(node)) return ["Throw", node]
  if (ts.isReturnStatement(node) && node.expression) return ["Return", node.expression]
  const path = callName(node, aliases)
  if (!path) return
  const [owner, name] = path.split(".")
  if (owner === "Config") return ["Configuration", node]
  if (owner === "Schema" && name.startsWith("decode")) return ["Decode", node]
  if (owner === "HttpApiSchema" && name === "status") return ["HTTP status", node]
  if (owner === "HttpApiBuilder" && name === "group") return ["Handlers", node]
  if (owner === "Layer" && name === "succeed") return ["Supply", node]
  if (name === "succeed" || name === "effect" && owner !== "Layer") return
  if (["Effect", "Layer", "Stream"].includes(owner) && operations.has(name)) return [operations.get(name), node]
}

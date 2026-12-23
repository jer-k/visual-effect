import { isAbsolute, relative, sep } from "node:path"
import { SignatureKind, SymbolFlags, TypeFlags } from "typescript/unstable/sync"
import * as ts from "typescript/unstable/ast"

export function localFile(root, path) {
  const file = relative(root, path)
  if (!file || file === ".." || file.startsWith(".." + sep) || isAbsolute(file)) return
  return file.split(sep).join("/")
}

function location(root, name) {
  const source = name.getSourceFile()
  const file = localFile(root, source.fileName)
  if (!file || file.includes("node_modules/")) return
  const { line, character } = source.getLineAndCharacterOfPosition(name.getStart(source))
  return { file, line: line + 1, column: character + 1 }
}

function* declarations(file) {
  for (const statement of file.statements) {
    if (ts.isVariableStatement(statement)) {
      for (const decl of statement.declarationList.declarations) {
        if (decl.initializer && ts.isIdentifier(decl.name)) yield decl
      }
    } else if (ts.isFunctionDeclaration(statement) && statement.name && statement.body) {
      yield statement
    } else if (ts.isClassDeclaration(statement) && statement.name) {
      yield statement
      for (const member of statement.members) {
        if ((ts.isPropertyDeclaration(member) || ts.isMethodDeclaration(member)) &&
            member.name && ts.isIdentifier(member.name)) yield member
      }
    }
  }
}

function title(decl) {
  const parent = decl.parent
  return ts.isClassDeclaration(parent) ? parent.name.text + "." + decl.name.text : decl.name.text
}

function serviceParts(type) {
  if (type.isUnionType()) return type.getTypes().flatMap(serviceParts)
  if (type.flags & TypeFlags.Never) return []
  return [type]
}

function classify(checker, type) {
  if (!type || type.isErrorType() || !type.isTypeReference()) return
  const name = type.getSymbol()?.name
  if (name !== "Layer" && name !== "Effect") return
  if (!checker.getPropertyOfType(type, "~effect/" + name)) return
  const args = checker.getTypeArguments(type)
  if (args.length === 3) return { kind: name.toLowerCase(), args }
}

// A reference is evidence of composition in source, not a claim about which
// conditional branch ran. Resolve aliases before matching declaration sites.
function references(checker, expression, index, from, link) {
  const names = []
  function visit(node) {
    if (ts.isIdentifier(node)) names.push(node)
    else if (!ts.isTypeNode(node)) node.forEachChild(visit)
  }
  visit(expression)
  if (!names.length) return
  for (let symbol of checker.getSymbolAtLocation(names)) {
    if (symbol?.flags & SymbolFlags.Alias) symbol = checker.getAliasedSymbol(symbol)
    const target = symbol?.valueDeclaration
    if (!target) continue
    const id = index.get(target.path + ":" + target.index)
    if (id && id !== from) link(from, id, "references")
  }
}

export function analyze(root, projects) {
  const nodes = new Map()
  const edges = new Map()
  const declarationsBySite = new Map()
  const compositions = []
  const files = new Set()
  const link = (from, to, kind) => {
    edges.set(JSON.stringify([from, to, kind]), { from, to, kind })
  }

  for (const { checker, program, rootFiles } of projects) {
    for (const path of rootFiles) {
      const file = localFile(root, path)
      if (!file || files.has(file) || !/\.[cm]?tsx?$/.test(file) ||
          /\.d\.[cm]?ts$|\.(spec|test)\.tsx?$|(^|\/)(node_modules|test|tests|__tests__|dist|build|target)\//.test(file)) continue
      const source = program.getSourceFile(path)
      if (!source) continue
      files.add(file)
      const candidates = [...declarations(source)]
      if (!candidates.length) continue
      const types = checker.getTypeAtLocation(candidates.map(d => d.name))
      for (const [i, decl] of candidates.entries()) {
        const type = types[i]
        if (!type || type.isErrorType()) continue
        const name = title(decl)
        const at = location(root, decl.name)
        if (ts.isClassDeclaration(decl)) {
          if (checker.getPropertyOfType(type, "~effect/Context/Service")) {
            const id = "service:" + file + "#" + name
            nodes.set(id, { id, name, kind: "service", at })
          }
          continue
        }
        let result = classify(checker, type)
        if (!result) {
          const signature = checker.getSignaturesOfType(type, SignatureKind.Call)[0]
          if (signature) result = classify(checker, checker.getReturnTypeOfSignature(signature))
        }
        if (!result) continue
        const { kind, args: [output, error, input] } = result
        const id = kind + ":" + file + "#" + name
        const display = t => checker.typeToString(t, decl)
        nodes.set(id, { id, name, kind, at, output: display(output), error: display(error), input: display(input) })

        function service(t) {
          const symbol = t.getSymbol() ?? t.getAliasSymbol()
          const site = symbol?.declarations[0]
          const declaration = site && !site.path.includes("node_modules/") ? site.resolve() : undefined
          const path = declaration?.getSourceFile().fileName ?? site?.path
          const local = path && localFile(root, path)
          const label = display(t)
          // Keep distinct generic services such as HttpApiGroup.Service<...>.
          // Anonymous and unresolved types stay local to their declaration.
          const unit = symbol && path && !symbol.name.startsWith("__") && !(t.flags & TypeFlags.TypeParameter)
          const key = unit && path ? (local ?? path) + "#" + symbol.name : file + "#" + name
          const suffix = !unit || label.includes("<") ? ":" + label : ""
          const ref = "service:" + key + suffix
          if (!nodes.has(ref)) {
            nodes.set(ref, {
              id: ref, name: label, kind: "service",
              at: declaration && location(root, declaration.name ?? declaration),
            })
          }
          return ref
        }
        for (const t of serviceParts(input)) link(id, service(t), "requires")
        if (kind === "layer") {
          for (const t of serviceParts(output)) link(id, service(t), "provides")
          const site = checker.getSymbolAtLocation(decl.name)?.valueDeclaration
          if (site) declarationsBySite.set(site.path + ":" + site.index, id)
          const body = decl.initializer ?? decl.body
          if (body) compositions.push({ checker, body, id })
        }
      }
    }
  }
  for (const { checker, body, id } of compositions) {
    references(checker, body, declarationsBySite, id, link)
  }
  return {
    files: files.size,
    nodes: [...nodes.values()].sort((a, b) => a.name.localeCompare(b.name) || a.id.localeCompare(b.id)),
    edges: [...edges.values()],
  }
}

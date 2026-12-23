import { execFileSync } from "node:child_process"
import { existsSync, mkdirSync, readdirSync, realpathSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import { dirname, join, relative, resolve } from "node:path"
import { fileURLToPath } from "node:url"

const main = fileURLToPath(new URL("./main.mjs", import.meta.url))
const limit = 128 * 1024 * 1024

function analyze(root) {
  const output = execFileSync(process.execPath, [main, root], { maxBuffer: limit, encoding: "utf8" })
  return JSON.parse(output).graph
}

// Keep workspace links inside the revision. Linking node_modules wholesale
// can silently resolve a local package to the current working tree instead.
function dependencies(root, temp, from, to, scoped = false) {
  mkdirSync(to, { recursive: true })
  for (const name of readdirSync(from)) {
    if (name.startsWith(".")) continue
    const source = join(from, name)
    if (!existsSync(source)) continue
    const dest = join(to, name)
    if (!scoped && name.startsWith("@")) {
      dependencies(root, temp, source, dest, true)
      continue
    }
    const target = realpathSync(source)
    const path = relative(root, target)
    const local = !path.startsWith("..") && !path.split("/").includes("node_modules")
    symlinkSync(local ? join(temp, path) : target, dest, "dir")
  }
}

// Read only ordinary source/config blobs. Never check out a ref or run a build.
function snapshot(root, ref) {
  if (!ref) return { version: "Working tree", ...analyze(root) }
  const git = (args, input) => execFileSync("git", args, { cwd: root, input, maxBuffer: limit })
  const sha = git(["rev-parse", "--verify", "--end-of-options", ref + "^{commit}"]).toString().trim()
  const entries = git(["ls-tree", "-rz", sha, "--", "."]).toString().split("\0")
  const files = entries.flatMap(entry => {
    const match = /^100(?:644|755) blob ([0-9a-f]+)\t(.+)$/s.exec(entry)
    if (!match) return []
    const [,hash,file] = match
    if (!/\.(?:[mc]?[jt]sx?|json)$/.test(file) || file.split("/").some(p => !p || p.startsWith(".") || p.toLowerCase() === "node_modules")) return []
    return [{hash,file}]
  })
  const temp = realpathSync(mkdtempSync(join(tmpdir(), "visual-effect-git-")))
  try {
    const dirs = new Set(["."])
    const data = git(["cat-file","--batch"], files.map(f => f.hash + "\n").join(""))
    let offset = 0
    for (const { file } of files) {
      const end = data.indexOf(10, offset)
      const size = Number(data.toString("ascii", offset, end).split(" ")[2])
      if (end < 0 || !Number.isSafeInteger(size)) throw new Error("Invalid Git object")
      const path = join(temp, file)
      mkdirSync(dirname(path), { recursive: true })
      writeFileSync(path, data.subarray(end + 1, end + 1 + size))
      offset = end + size + 2
      if (file.endsWith("package.json")) dirs.add(dirname(file))
    }
    for (const dir of dirs) {
      const deps = join(root,dir,"node_modules")
      if (existsSync(deps)) dependencies(root, temp, deps, join(temp, dir, "node_modules"))
    }
    // Subfolders may rely on dependencies installed above the selected folder.
    if (!existsSync(join(temp, "node_modules"))) {
      for (let parent = dirname(root); parent !== dirname(parent); parent = dirname(parent)) {
        if (existsSync(join(parent,"node_modules"))) {
          dependencies(root, temp, join(parent, "node_modules"), join(temp, "node_modules"))
          break
        }
      }
    }
    const graph = analyze(temp)
    return { version: sha.slice(0,9), ...graph }
  } finally {
    rmSync(temp, { recursive: true, force: true })
  }
}

function index(graph) {
  const nodes = new Map(graph.nodes.map(n=>[n.id,n]))
  const links = new Map()
  const callers = new Map()
  for (const edge of graph.edges) {
    let {from,to,kind} = edge
    if (kind === "provides") { [from,to] = [to,from]; kind = "provided by" }
    if (!links.has(from)) links.set(from, new Map())
    if (!callers.has(to)) callers.set(to, new Set())
    const target = nodes.get(to)
    links.get(from).set(kind + " " + (target.at ? to : target.name), kind + " " + target.name + " · " + target.domain)
    callers.get(to).add(from)
  }
  return { nodes, links, callers }
}

export function compare(base, tip) {
  const before = index(base), after = index(tip)
  const added = [], removed = [], changed = [], warnings = []
  const impacted = new Map()
  for (const id of new Set([...before.nodes.keys(),...after.nodes.keys()])) {
    const a = before.nodes.get(id), b = after.nodes.get(id)
    const n = b ?? a
    if (!n.at || n.kind === "domain") continue
    const item = {id, title:n.name, note:n.kind + " · " + n.at.file}
    for (const title of b?.issues ?? []) if (!a?.issues.includes(title)) warnings.push({...item,title:n.name,note:title})
    if (!a) added.push(item)
    else if (!b) removed.push(item)
    else {
      const notes = []
      for (const key of ["name","input","error","output","detail"]) if (a[key] !== b[key])
        notes.push(key + "   " + (a[key] ?? "—") + " → " + (b[key] ?? "—"))
      const oldLinks = before.links.get(id) ?? new Map(), newLinks = after.links.get(id) ?? new Map()
      for (const [k,v] of oldLinks) if (!newLinks.has(k)) notes.push("− " + v)
      for (const [k,v] of newLinks) if (!oldLinks.has(k)) notes.push("+ " + v)
      if (!notes.length && a.revision === b.revision && JSON.stringify(a.steps.map(s=>s.text)) === JSON.stringify(b.steps.map(s=>s.text))) continue
      changed.push({...item,note:notes.join("\n") || "Source edited · " + n.at.file})
    }
    for (const caller of new Set([...(before.callers.get(id) ?? []), ...(after.callers.get(id) ?? [])])) {
      const c = after.nodes.get(caller) ?? before.nodes.get(caller)
      if (c.at && c.domain !== n.domain) impacted.set(caller,{ id: caller, title:c.name, note:c.domain + " · linked to " + n.name })
    }
  }
  return { title: base.version + " → " + tip.version, sections: [
    {title:"New wiring warnings",items:warnings}, {title:"Changed",items:changed},
    {title:"Added",items:added}, {title:"Removed",items:removed},
    {title:"Direct consumers in other features",items:[...impacted.values()]},
  ].filter(s=>s.items.length) }
}

if (resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const [, ,root,base,tip] = process.argv
  try {
    if (!base) throw new Error("Enter a base revision.")
    process.stdout.write(JSON.stringify(compare(snapshot(realpathSync(root),base),snapshot(realpathSync(root),tip))))
  } catch (e) {
    console.error(e.stdout?.toString().slice(0,300) || e.stderr?.toString().slice(0,300) || e.message)
    process.exitCode = 1
  }
}

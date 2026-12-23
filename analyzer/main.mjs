import { readdirSync, watch } from "node:fs"
import { join, relative, resolve } from "node:path"
import { createInterface } from "node:readline"
import { API } from "typescript/unstable/sync"
import { analyze } from "./graph.mjs"

const skip = new Set(["node_modules", "target", "dist", "build", "coverage", "vendor", "out"])
const send = message => process.stdout.write(JSON.stringify(message) + "\n")

function discover(dir, configs, directories, tests) {
  directories.push(dir)
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    if (entry.name.startsWith(".") || skip.has(entry.name)) continue
    const path = join(dir, entry.name)
    if (entry.isDirectory()) discover(path, configs, directories, tests)
    else if (entry.isFile() && /\.(spec|test)\.[cm]?tsx?$/.test(entry.name)) tests.push(path)
    else if (entry.isFile() && entry.name === "tsconfig.json") configs.push(path)
  }
}

function session(root, generation, live) {
  let api
  let timer
  let reset = true
  let changed = new Set()
  const watchers = []
  let tests = []
  let watchError
  const report = message => send({ generation, ...message })

  function close() {
    clearTimeout(timer)
    for (const watcher of watchers.splice(0)) watcher.close()
    api?.close()
    api = undefined
  }

  function observe(dir) {
    const warn = error => { watchError = "Live updates limited. " + error.message }
    try {
      const watcher = watch(dir, (event, name) => {
        if (name && (skip.has(name) || name.startsWith("."))) return
        if (event === "rename" || !name || /^(tsconfig.*|package)\.json$/.test(name)) reset = true
        else if (/\.[cm]?tsx?$/.test(name)) changed.add(join(dir, name))
        else return
        clearTimeout(timer)
        timer = setTimeout(scan, 450)
      })
      watcher.on("error", warn)
      watchers.push(watcher)
    } catch (error) {
      warn(error)
    }
  }

  function scan() {
    try {
      let update
      if (reset) {
        close()
        const configs = []
        const directories = []
        tests = []
        discover(root, configs, directories, tests)
        if (!configs.length) throw new Error("No tsconfig.json found. Open a TypeScript project folder.")
        watchError = undefined
        if (live) directories.forEach(observe)
        api = new API({ cwd: root })
        update = { openProjects: configs.sort() }
      } else {
        update = { fileChanges: { changed: [...changed] } }
      }
      reset = false
      changed.clear()
      const snapshot = api.updateSnapshot(update)
      try {
        const graph = analyze(root, snapshot.getProjects(), tests.map(file => relative(root, file)))
        report({ graph, warning: watchError })
      } finally {
        snapshot.dispose()
      }
    } catch (error) {
      reset = true
      report({ error: error.message })
      if (!live) process.exitCode = 1
    }
  }

  scan()
  return close
}

if (process.argv[2] === "--worker") {
  let close
  const input = createInterface({ input: process.stdin })
  input.on("line", line => {
    close?.()
    const { root, generation } = JSON.parse(line)
    close = session(root, generation, true)
  })
  input.on("close", () => close?.())
} else {
  const close = session(resolve(process.argv[2] ?? "."), 0, false)
  close()
}

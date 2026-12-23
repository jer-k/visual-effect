// Potential cycles run from an output service through a provider's outstanding
// requirements. Inline provisioning removes requirements from the inferred type.
export function findings(nodes, edges) {
  const providers = new Map()
  const inputs = new Map()
  const consumers = new Set()
  function add(map, key, id) {
    if (!map.has(key)) map.set(key, new Set())
    map.get(key).add(id)
  }
  for (const { from, to, kind } of edges) {
    if (kind === "provides") {
      add(providers, to, from)
    } else if (kind === "requires") {
      add(inputs, from, to)
      consumers.add(to)
    }
  }

  const pending = []
  const seen = new Map()
  const active = new Set()
  const low = new Map()
  function component(id) {
    seen.set(id, seen.size)
    low.set(id, seen.get(id))
    active.add(id)
    pending.push(id)
    for (const layer of providers.get(id) ?? []) {
      for (const input of inputs.get(layer) ?? []) {
        if (!seen.has(input)) {
          component(input)
          low.set(id, Math.min(low.get(id), low.get(input)))
        } else if (active.has(input)) low.set(id, Math.min(low.get(id), seen.get(input)))
      }
    }
    if (seen.get(id) !== low.get(id)) return
    const group = new Set()
    do {
      const member = pending.pop()
      active.delete(member)
      group.add(member)
    } while (!group.has(id))
    for (const output of group) {
      for (const layer of providers.get(output) ?? []) {
        for (const input of inputs.get(layer) ?? []) {
          if (!group.has(input)) continue
          const hint = "Possible cycle. " + nodes.get(layer).name + " supplies " + nodes.get(output).name +
            " and requires " + nodes.get(input).name + ". Check the selected entry layer and alternative providers."
          nodes.get(output).issues.push(hint)
          nodes.get(layer).issues.push(hint)
        }
      }
    }
  }
  for (const id of consumers) {
    if (!seen.has(id)) component(id)
    const node = nodes.get(id)
    if (node?.at && node.kind === "service" && !providers.has(id)) {
      node.issues.push("Required here, but no indexed layer supplies this service. Look for inline provisioning, a runtime adapter or another project.")
    }
  }
}

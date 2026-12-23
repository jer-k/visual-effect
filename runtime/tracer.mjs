import { appendFileSync } from "node:fs"
import { Tracer } from "effect"

/**
 * Opt-in Effect v4 tracer for local Node development. Use static span names.
 * No arguments, arbitrary attributes, causes or return values are serialized.
 */
export function visualTracer(file, onError = () => {}) {
  let disabled = false
  function write(record) {
    if (disabled) return
    try {
      appendFileSync(file, JSON.stringify(record) + "\n", { mode: 0o600 })
    } catch (error) {
      disabled = true
      onError(error)
    }
  }
  return Tracer.make({
    span(options) {
      const span = new Tracer.NativeSpan(options)
      if (!options.sampled) return span
      const base = {
        trace: span.traceId, id: span.spanId, parent: span.parent.value?.spanId,
        name: span.name.slice(0, 300), start: Number(span.startTime / 1000n),
      }
      write({ ...base, status: "running" })
      const finish = span.end.bind(span)
      span.end = (time, exit) => {
        if (span.status._tag === "Ended") return
        finish(time, exit)
        const symbol = span.attributes.get("visual.effect.id")
        const retries = span.attributes.get("visual.effect.retries")
        write({ ...base, status: exit._tag === "Failure" ? "failed" : "ok",
          duration: Number(time - span.startTime) / 1e6,
          symbol: typeof symbol === "string" ? symbol.slice(0, 1024) : undefined,
          retries: Number.isSafeInteger(retries) && retries >= 0 ? retries : 0 })
      }
      return span
    },
  })
}

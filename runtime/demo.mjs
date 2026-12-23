import { Effect } from "effect"
import { visualTracer } from "./tracer.mjs"

const file = process.argv[2]
if (!file) throw new Error("Pass a destination JSONL file")
const tracer = visualTracer(file, error => { throw error })
for (const offline of [false, true]) {
  let attempts = 0
  const sample = Effect.suspend(() => {
    attempts++
    return Effect.sleep("20 millis").pipe(
      Effect.andThen(offline ? Effect.fail("StationOffline") : Effect.succeed(21)),
    )
  }).pipe(Effect.withSpan("Station"))
  const reading = sample.pipe(
    Effect.retry({ times: 1 }),
    Effect.catch(() => Effect.succeed(null)),
    Effect.tap(() => Effect.annotateCurrentSpan("visual.effect.retries", attempts - 1)),
    Effect.withSpan("make.current"),
    Effect.withSpan("forecast.current"),
    Effect.withSpan("GET /api/forecast"),
    Effect.withSpan("showForecast"),
    Effect.withTracer(tracer),
  )
  await Effect.runPromise(reading)
}

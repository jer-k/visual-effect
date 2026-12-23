import { Context, Effect as Fx, Layer, PubSub, Schema, Stream } from "effect"
import type { Reading } from "./domain.ts"

export class StationOffline extends Schema.TaggedError<StationOffline>()("StationOffline", {}) {}

export class Station extends Context.Service<Station, {
  readonly sample: Fx.Effect<number, StationOffline>
}>()("demo/Station") {}

export const working = Layer.succeed(Station, { sample: Fx.succeed(21) })
export const disconnected = Layer.succeed(Station, { sample: Fx.fail(new StationOffline()) })

const make = Fx.gen(function* () {
  const station = yield* Station

  function reading(degrees: number | null): typeof Reading.Type {
    if (degrees === null) return { status: "unavailable", degrees }
    return { status: "fresh", degrees }
  }

  const current = station.sample.pipe(
    Fx.catchTag("StationOffline", () => Fx.succeed(null)),
    Fx.timeoutOrElse({ duration: "4 seconds", orElse: () => Fx.succeed(null) }),
    Fx.map(reading),
  )
  const changes = yield* PubSub.unbounded<typeof Reading.Type>()
  const refresh = () => current.pipe(
    Fx.tap(value => PubSub.publish(changes, value)),
    Fx.withSpan("forecast.refresh.request"),
  )
  return { current, refresh, changes }
})

export class Forecast extends Context.Service<Forecast, Fx.Success<typeof make>>()("demo/Forecast") {
  static readonly layer = Layer.effect(this, make)
}

export const live = Forecast.layer.pipe(Layer.provide(working))
export const demo = Forecast.layer.pipe(Layer.provide(disconnected))
export const samples = Stream.fromEffect(Fx.gen(function* () {
  const station = yield* Station
  return yield* station.sample
}))

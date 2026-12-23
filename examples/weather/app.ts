import { Context, Effect, Layer } from "effect"
import { Forecast, demo as sample, offline } from "./provider.ts"

export class Weather extends Context.Service<Weather, {
  readonly temperature: Effect.Effect<number, "Offline">
}>()("example/Weather") {
  static readonly layer = Layer.effect(this, Effect.gen(function* () {
    const forecast = yield* Forecast
    return { temperature: forecast.read }
  }))
}

export const live = Weather.layer.pipe(Layer.provide(sample))
export const disconnected = Weather.layer.pipe(Layer.provide(offline))

export const read = Effect.gen(function* () {
  const weather = yield* Weather
  return yield* weather.temperature
})

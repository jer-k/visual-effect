import { Context, Effect, Layer } from "effect"

export class Forecast extends Context.Service<Forecast, {
  readonly read: Effect.Effect<number, "Offline">
}>()("example/Forecast") {}

export const demo = Layer.succeed(Forecast, { read: Effect.succeed(19) })
export const offline = Layer.succeed(Forecast, { read: Effect.fail("Offline" as const) })

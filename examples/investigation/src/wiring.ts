import { Context, Effect, Layer } from "effect"

export class Left extends Context.Service<Left, { readonly value: number }>()("demo/Left") {}
export class Right extends Context.Service<Right, { readonly value: number }>()("demo/Right") {}

export const makeLeft = Layer.effect(Left, Effect.gen(function* () {
  const right = yield* Right
  return { value: right.value }
}))
export const makeRight = Layer.effect(Right, Effect.gen(function* () {
  const left = yield* Left
  return { value: left.value }
}))

export class Missing extends Context.Service<Missing, { readonly value: number }>()("demo/Missing") {}
export class Reused extends Context.Service<Reused, { readonly value: number }>()("demo/Missing") {}
export const unresolved = Effect.gen(function* () { return (yield* Missing).value })

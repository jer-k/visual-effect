import { Effect } from "effect"
import { HttpApiBuilder } from "effect/http-api"
import { ForecastApi } from "./domain.ts"
import { Forecast } from "./service.ts"

export const handlers = HttpApiBuilder.group(
  ForecastApi,
  "forecast",
  Effect.fn(function* (group) {
    const forecast = yield* Forecast
    return group
      .handle("current", () => forecast.current)
      .handle("refresh", () => forecast.refresh())
  }),
)

import { Effect } from "effect"
import type { Reading } from "../forecast/domain.ts"

interface Client {
  forecast: { current(): Effect.Effect<typeof Reading.Type>, refresh(): Effect.Effect<typeof Reading.Type> }
}

export const requestRefresh = (api: Client) => api.forecast.refresh()

export const showForecast = (api: Client) => api.forecast.current().pipe(
  Effect.map(value => value.status === "fresh" ? String(value.degrees) : "Weather is unavailable"),
)

import { Schema } from "effect"
import { HttpApi, HttpApiEndpoint, HttpApiGroup } from "effect/http-api"

export const Reading = Schema.Struct({
  status: Schema.Literals(["fresh", "unavailable"]),
  degrees: Schema.NullOr(Schema.Number),
})

export class ForecastGroup extends HttpApiGroup.make("forecast").add(
  HttpApiEndpoint.get("current", "/api/forecast", { success: Reading }),
  HttpApiEndpoint.post("refresh", "/api/forecast/refresh", { success: Reading }),
) {}

export class ForecastApi extends HttpApi.make("demo").add(ForecastGroup) {}

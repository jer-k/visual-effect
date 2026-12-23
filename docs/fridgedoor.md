# Following weather through Fridgedoor

Open the entire Fridgedoor checkout. The weather feature is a useful
investigation example because several conditions can produce an unavailable
reading even when the request succeeds. This walkthrough uses static
analysis and does not assume a production incident.

## Start with what the user observed

| Observation | Search for | First question |
| --- | --- | --- |
| A weather settings error | `Couldn’t load weather settings.` | Which query supplies the settings screen? |
| The weather request succeeded but the card has no current reading | `unavailable` or `/api/weather` | Which conditions produce this status? |
| The assistant reports an empty forecast | `weather_get` | Does it reach the same operation as the web client? |
| A forecast stopped refreshing after a deployment | `WeatherProviderNode` | Which provider does that entry point select? |

Use **Domains** to open `weather`. Expect to find HTTP contracts, handlers,
queries, tool definitions and components together. Platform adapters can
belong to a different domain. Clear the sidebar filter to search everywhere.

## Follow one read

Search for `TodayWeather` and press Return. Choose **Trace from here**,
enter `WeatherProvider` and press Return. Check the two inferred links
at the HTTP boundary before drawing conclusions. Select any hop to inspect
its evidence while keeping the complete path visible.

Start at `TodayWeather` in the web app and look for `GetWeather`. Its query
layer calls `api.weather.get()`. Inspect `weatherRead` for the client timeout
and conversion to `WeatherReadFailed`. An error at this boundary can hide
the original transport or server failure.

Follow the inferred operation to `GET /api/weather`. Inspect the
`HouseholdWeather` response schema and the `weather.get` callback in
`WeatherHandlers`. Check **Evidence** at each boundary. A matching group
and operation name is a useful clue and can be ambiguous across APIs.

The handler obtains `WeatherService`. Follow `WeatherService.layer` to
`make` in `apps/server/src/weather/service.ts`. Several features use the
same factory name, so check the path. Search for `weather make.get` and `weather make.reading`.
The latter is an ordinary helper. **Steps** should expose these decisions.

- Without a location the status is `disabled`.
- A missing cached observation or one from another settings revision can
  produce `unavailable`. An observation beyond the stale threshold is discarded.
- The provider call handles `WeatherProviderError` and has a four-second
  timeout. Both paths can produce an empty option. The code then evaluates
  the cached reading. A successful response can carry an unavailable status.
- A changed settings version can prevent a result from entering the cache.
  A retry delay can suppress another provider call.

## Narrow the suspect list

Search for `WeatherProvider`. Compare the disabled layer and the Node adapter
in **Composition**. Inspect the configuration branch in `WeatherProviderNode`
and the composition at the relevant platform entry point. Use **Limit providers
to this layer** where a named entry layer is available. Check for defaults,
conditional expressions and inline arguments in the source.

For a wiring issue, start with the service's candidate providers. Inspect each
layer's outstanding requirements separately. A cycle in the union of all
candidate providers may disappear once the intended provider is selected.

For a regression, choose **Compare from now** before editing. Check **Changes**
after the next snapshot, then use **Impact** on an edited service or schema.
Filter by endpoint, component or MCP tool to identify callers worth checking.
Save a report with the relevant path. To establish which branch actually ran,
compare the source evidence with the HTTP response, runtime configuration,
logs or a focused reproduction.

declare function area(name: string): (key: string, tool: string, options: { description: string }) => unknown

const forecast = area("forecast")
export const tools = [
  forecast("current", "forecast_current", { description: "Read the latest forecast" }),
]

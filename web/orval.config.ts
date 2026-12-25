import { defineConfig } from "orval";

// Makes src/lib/api from the description that the server writes about itself.
export default defineConfig({
  raff: {
    input: "./openapi.json",
    output: {
      target: "src/lib/api/index.ts",
      client: "svelte-query",
      httpClient: "fetch",
      clean: true,
      tsconfig: {}, // ours does not exist yet in a new copy
      // Give me the answer itself, and throw if it went wrong.
      override: { fetch: { includeHttpResponseReturnType: false, forceSuccessResponse: true } },
    },
  },
});

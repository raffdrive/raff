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
      override: {
        mutator: { path: "./src/lib/ask.ts", name: "ask" },
        fetch: { includeHttpResponseReturnType: false }, // give me the answer itself
      },
    },
  },
});

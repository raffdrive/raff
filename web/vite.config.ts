import adapter from "@sveltejs/adapter-static";
import { sveltekit } from "@sveltejs/kit/vite";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    sveltekit({
      adapter: adapter({ fallback: "200.html" }),
      // The browser runs and loads only what comes from Raff itself.
      csp: {
        directives: { "default-src": ["self"], "base-uri": ["self"], "form-action": ["self"] },
      },
    }),
  ],
  // `bun run dev` shows changes at once and asks a running Raff for the data.
  server: { proxy: { "/api": "http://localhost:8480" } },
});

import adapter from "@sveltejs/adapter-static";
import { paraglideVitePlugin } from "@inlang/paraglide-js";
import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [
    tailwindcss(),
    // Texts live in messages/. This turns them into functions, so a missing one does not build.
    paraglideVitePlugin({
      project: "./project.inlang",
      outdir: "./src/lib/paraglide",
      emitTsDeclarations: true,
      strategy: ["preferredLanguage", "baseLocale"],
    }),
    sveltekit({
      adapter: adapter({ fallback: "200.html" }),
      // The browser runs and loads only what comes from Raff itself. Svelte writes some styles
      // straight into the page, so those stay allowed. Scripts in the page do not.
      csp: {
        directives: {
          "default-src": ["self"],
          "style-src": ["self", "unsafe-inline"],
          "base-uri": ["self"],
          "form-action": ["self"],
        },
      },
    }),
  ],
  // `bun run dev` shows changes at once and asks a running Raff for the data.
  server: { proxy: { "/api": "http://localhost:8480" } },
});

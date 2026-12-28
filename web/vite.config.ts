import adapter from "@sveltejs/adapter-static";
import { paraglideVitePlugin } from "@inlang/paraglide-js";
import { sveltekit } from "@sveltejs/kit/vite";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

const editor =
  /node_modules\/(@codemirror|@lezer|@marijn|crelt|style-mod|w3c-keyname)\/|\/files\/(code\.ts|Code\.svelte)/;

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
      // Only for whoever wants messages on this device, see push.svelte.ts.
      serviceWorker: { register: false },
      // The browser runs and loads only what comes from Raff itself. Svelte writes some styles
      // straight into the page, so those stay allowed. Scripts in the page do not. A film comes in
      // pieces that are put together here (blob).
      csp: {
        directives: {
          "default-src": ["self"],
          "style-src": ["self", "unsafe-inline"],
          "media-src": ["self", "blob:"],
          "base-uri": ["self"],
          "form-action": ["self"],
        },
      },
    }),
  ],
  build: {
    rolldownOptions: {
      // What two screens share comes in one file. Otherwise every button and every word is a file of
      // its own. SvelteKit notices a new version by starting in steps, so the order has to stay.
      // The editor is big, and all its languages share it: it only comes with the first one.
      output: {
        codeSplitting: {
          groups: [{ name: "shared", minShareCount: 2, test: (id) => !editor.test(id) }],
        },
        strictExecutionOrder: true,
      },
    },
  },
  // `bun run dev` shows changes at once and asks a running Raff for the data.
  server: { proxy: { "/api": "http://localhost:8480" } },
});

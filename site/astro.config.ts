import sitemap from "@astrojs/sitemap";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "astro/config";

export default defineConfig({
  site: "https://raffdrive.app",
  trailingSlash: "never",
  // A line break before a link is a space.
  compressHTML: true,
  // Nothing stands inside the page, so public/_headers can forbid it.
  build: { format: "file", inlineStylesheets: "never" },
  integrations: [sitemap()],
  vite: { plugins: [tailwindcss()], build: { assetsInlineLimit: 0 } },
});

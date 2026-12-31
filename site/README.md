# raffdrive.app

Made with [Astro](https://astro.build). Colours and letters are those of [DESIGN.md](../DESIGN.md).

```sh
bun install
bun run dev      # look at it while you change it
bun run preview  # as it will be at Cloudflare
bun run deploy   # put it online, for whoever has the account at Cloudflare
```

- `src/pages`: the start page, and privacy, terms and support as Markdown.
- `src/assets/pictures`: whole screens of Raff. `Phone.astro` draws the phone around them.
- `public/videos`: Google Play asks for a film of an upload. Its form links to it, so the address stays.
- `public/og.png`: what others show when somebody sends a link, 1200 by 630.

The stores link to `/privacy` and `/support`, so these addresses stay. `/compose.yaml` leads to the file of the newest release.

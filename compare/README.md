# The comparison

The numbers on [raffdrive.app/compare](https://raffdrive.app/compare) come from here. `run.ts` starts Raff, Nextcloud, OpenCloud and Seafile one after the other, opens their websites in a browser, uploads there like a person, and writes `results.json`.

You need Linux with Docker, [Bun](https://bun.sh), 8 cores and about 15 GB of free disk. It takes about 15 minutes and removes everything it made.

```sh
cd web && bun install && bunx playwright install chromium && cd ..
NODE_PATH=web/node_modules taskset -c 4-7 bun compare/run.ts
```

- The servers get the cores 0 to 3, see [`compose.yaml`](compose.yaml). `taskset` keeps the browser away from them.
- Each server is set up the way its own documentation says. Do you know a setting that makes one of them faster? Please tell us, and we measure again.
- Everything runs over localhost. Over a real network all of them are slower, and those that send every file on its own even more so.
- What each of them can do is in [`site/src/lib/compare.ts`](../site/src/lib/compare.ts), with a link to where we read it.

# For everybody who builds Raff, people and AIs

Read this first, then [DESIGN.md](DESIGN.md) before you touch a screen. Keep both short: only what holds everywhere, never one single case.

## What counts, in this order

1. **No file is ever lost, and Raff never goes down.** "Saved" is only said when it is true. Work in the background can never hurt the app.
2. **It feels instant.** Show at once what is known, load ahead what comes next, never a loading circle.
3. **Everybody understands it without thinking.** It works and speaks like the apps people know. No word of our own where a known one exists.
4. **Easy to run at home.** One compose file, nothing to edit. Every setting also as an environment variable, which wins and is shown on the website. A backup is a dump of the database and a copy of the folders, with any tool.
5. **Little code.** Every line is read by a person and kept for years. The best code is the code we do not need.

## Code

- One change does one thing, about 400 lines or less. Tests come first, and a fix has a test that failed before.
- Easy to read beats clever. Comments say why, in plain words, and never repeat the code.
- A very good, widely used library, unless ours is about twice as good. Compare and measure, do not guess. Every library has a line in [LIBRARIES.md](LIBRARIES.md).
- Every text exists in all languages, also errors and emails. `bun tests/languages.ts` says what is missing. No word stands in the code itself. A second AI that is strong in languages reads every new or changed translation before it is merged.
- All queries of one area together in one Rust file. No query reads a whole big table.
- The version before must still work with your tables: add, never remove or rename.
- This project becomes public. No names, addresses, secrets or files of real people or servers, also not in commits.

| Folder | What is in it | Never |
| --- | --- | --- |
| `server/api` | Web addresses, the `raff` program | SQL, looking inside a file |
| `server/core` | The rules of Raff | SQL, web addresses |
| `server/db` | All SQL, one file per area | |
| `server/helper` | Background jobs, reading files | |
| `web` | The website | Colours, fonts or words that DESIGN.md does not allow |
| `android` | The app for Android phones and tablets | The same as the website, and words that are not in it too |
| `ios` | The app for iPhones | The same as the app for Android |
| `relay` | Hands messages for iPhones over to Apple. It runs at Cloudflare | Keeping or writing down who gets what |
| `site` | raffdrive.app: a page about Raff, privacy, terms and support. Astro makes it, and Cloudflare only hands out the files | Cookies, counting people, anything from another server |
| `stores` | The pages in Google Play and the App Store: words, pictures, and what sends them | Names, files or photos of real people |
| `tests` | Tests of the whole thing | |

## Before you say it is done

- `./check` is green, and the heavier part of what you touched: `./check browser` for the website, `./check heavy` for queries, films, scans and similar files. After changing a query or an address of the API: `./check update`.
- `./check release` runs everything. Once, before a new version, not after every change. GitHub only runs a small part, for what others send.
- You used it yourself in a real browser, on a phone and a desktop size, in light and dark, and looked at the pictures.
- For anything that can lose a file or let somebody in: tests for two things at the same moment, and for a crash in the middle.
- After big changes: `./check speed` and `./check safety` alone, and a review of everything by somebody who did not write it.
- Tell what you did in a few plain sentences, with pictures and numbers. Say openly what does not work.

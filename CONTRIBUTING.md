# Build Raff with us

Every kind of help is welcome: a bug you found, a better word, a new language, or code. For something bigger, open an issue first, so that nobody works for nothing.

## Start

You need Docker, [Rust](https://rustup.rs) and [Bun](https://bun.sh).

```sh
docker build -t ghcr.io/raffdrive/raff .   # the image, from what is in this folder
docker compose up --wait                   # then open http://localhost:8480
./check                                    # all tests of one change
```

You only changed one part? `./check web`, `server`, `android`, `ios` or `relay`. `android` also needs the [Android SDK](https://developer.android.com/studio). To build the iPhone app you need a Mac, see [its page](ios/README.md).

[AGENTS.md](AGENTS.md) says what counts, which folder holds what, and the rules for the code. It is one page. [DESIGN.md](DESIGN.md) says how Raff looks and speaks, and [PRODUCT.md](PRODUCT.md) who it is for.

You may work with an AI, if you have read and understood every line yourself.

Your contributions are licensed under Raff's [licence](LICENSE), including the permission for app stores in the README. You keep your copyright.

## Languages

A language is three files, each a list of short texts beside the English ones:

- Raff in the browser: `web/messages/de.json`
- the apps: `android/app/src/main/res/values-de/strings.xml`
- errors and emails of the server: `server/api/languages/de.json`

For a new one, also add it to `web/project.inlang/settings.json` and `web/src/app.html`. `bun tests/languages.ts` says what is missing.

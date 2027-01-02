# Libraries

Every library we ask for has a line here. A new one needs an answer to "why not our own?".
The rule: a very good library wins, unless our own is about twice as good.

## Server

| Library | What for | Why not our own |
| --- | --- | --- |
| `axkit` | Web server on top of axum, API description, logs, clean stop | It is ours, in its own project |
| `sqlx` | Talks to Postgres, checks every query while building | The hardest part to get right |
| `tokio` | Many things at once | axum and sqlx are built on it |
| `serde` | Settings and JSON | Everyone uses it |
| `serde_json` | JSON inside the database | Same project as serde |
| `time` | Dates and times | Time zones and calendars; sqlx knows it |
| `uuid` | The id of every row | sqlx knows it, already inside |
| `axum-extra` | Reads and writes cookies | Part of axum |
| `utoipa` | Describes the API, so the website's code for it is made by a program | axkit is built on it |
| `getrandom` | Random keys from the system | Never write this yourself |
| `semver` | Says which of two versions is newer | The rules are longer than they look |
| `sha2` | Fingerprints of keys | Never write this yourself |
| `pdf_oxide` | The words in a PDF | Thousands of ways to write a PDF. In our test of 1,134 files it found the most words, and it is small |
| `office_oxide` | The words in Word, Excel and PowerPoint, also from before 2007 | The same people; the old formats have no other good reader |
| `calamine` | The values in Excel and OpenDocument tables | The one that nearly everybody uses in Rust, and it reads a sheet piece by piece |
| `ssfmt` | Shows a number as Excel would: "€ 1,234.50", "25%" | Checked against 19 million answers of SheetJS. A format has hundreds of small rules |
| `csv` | Tables that are only text | By the author of ripgrep; quotes and line breaks in a value are easy to get wrong |
| `flate2` | A big table travels compressed | `zip` uses it already |
| `image` | Reads and turns photos | Every kind of photo is a book of its own |
| `jpeg-decoder` | Reads a very big photo at a quarter of its size | Five times less memory; made by the people of `image` |
| `fast_image_resize` | Makes them small | Uses what the processor has for it |
| `moxcms` | The colours of phones on every screen | Already inside `image` |
| `kamadak-exif` | Says when and where a photo was taken, and keeps that when it is changed, without the small picture hidden beside it | Every camera writes them in its own way |
| `img-parts` | Puts them into a WebP picture | WebP needs another kind of box for that |
| `webp` | Writes them small | Google's own code; the ones written in Rust only write big files |
| `hayro` | Draws the first page of a PDF | 1,115 of 1,134 test files, no crash. The one of Chrome is C++ and hung twice |
| `ooxmlsdk-pdf` | Makes a PDF of a letter or slides, and a picture of their first page | 29 of 31 pages like LibreOffice, which is 600 MB. Very young, so the version is fixed and it runs in the locked helper |
| `oficrab-odf` | Makes a PDF of a letter or slides of LibreOffice, and a picture of their first page | Our test files look nearly the same as in LibreOffice itself. As young as the one above, so the same is true for it |
| `oficrab-rtf` | The same for RTF, and its words | Same project |
| `oficrab-core` | What a document is made of | Same project |
| `oficrab-layout` | Puts it on pages | Same project |
| `oficrab-pdf` | Writes the PDF | Same project |
| `msoffice-crypto` | Opens Word, Excel and PowerPoint files with their password | Already inside `office_oxide`. The one that more people use cannot open old Excel files |
| `odf-crypto` | Opens LibreOffice files with their password | By the same author |
| `tantivy` | Finds words in all files | Years of work, as fast as the big ones, and it is a library, not one more server to run |
| `rten` | Works out what a text is about, and reads scans, with the models below | All in Rust. The one that most use, `ort`, brings a big C++ library of Microsoft with it |
| `rten-tensor` | Hands it the numbers | Same project |
| `quick-xml` | Reads the XML of LibreOffice and books | Already inside |
| `chardetng` | In which alphabet an old text file is written | Firefox asks it too |
| `encoding_rs` | Reads that alphabet | Part of Firefox, already inside |
| `landlock` | The helper that opens files cannot reach anything else | The only way to ask Linux for it without unsafe code |
| `tar` | The headers inside a tar file | Every tar program must be able to read them |
| `rustix` | How much room is left on the disk, and how much memory the helper may take | Rust itself cannot say it, and asking the system needs unsafe code |
| `icu_normalizer` | One way to write "é" in a file name, and none at all when searching | The rules of Unicode, from its own makers; already inside |
| `walkdir` | Goes through all folders of an import | No limit in depth or number, and it knows what can go wrong; already inside |
| `indicatif` | How far an import is: size, speed, time left | Every terminal is different, and a good guess of the time is hard |
| `clap` | The commands of `raff`, and their `--help` | Nearly every program in Rust uses it, and it explains a typing mistake |
| `xattr` | What OpenCloud writes onto its files: shares, tags and more | Rust itself cannot read it, and asking the system needs unsafe code |
| `rmp-serde` | The same, where OpenCloud packed it into a file (MessagePack) | The usual one; goes with `serde` |
| `serde_bytes` | Bytes in these files | By the author of `serde`, already inside |
| `bcrypt` | Checks the password of a public link that came from another cloud | Never write this yourself |
| `dav-server` | The network drive: speaks WebDAV with file managers and office programs. What the words mean, and who holds a lock, is our own code | A 20 year old protocol, and every program has its own idea of it. It passes the official tests (litmus) |
| `xmltree` | Keeps what a program writes into its lock | `dav-server` hands it over like this |
| `httpdate` | Says when a file was changed, in the way of HTTP | Already inside |
| `bytes` | Takes the pieces of an upload from `dav-server` | Already inside |
| `http-range-header` | Reads "only bytes 100 to 200, please" | Small, tested with random input; made for `tower-http` |
| `mime_guess` | Tells the browser that a file is a picture or a video, by its ending | A long list; already inside |
| `crc32fast` | The checksums in a zip | Uses what the processor has for it; already inside |
| `zip` | Opens zips, and documents: most of them are a zip. The zips we write are our own code: `zip` keeps every name in memory | Broken zips are an old trick to attack |
| `tempfile` | Only in tests: a file without a name | Small, made for this |
| `percent-encoding` | Any file name in the header of a download | Already inside |
| `tokio-util` | Sends a file piece by piece | Part of tokio |
| `futures-util` | Waits for the next piece of an upload | Already inside |
| `password-auth` | Stores and checks passwords (argon2) | Never write this yourself |
| `openidconnect` | Logging in with any SSO | Checking the answers of an SSO is easy to get wrong |
| `lettre` | Sends mails with the mail server of an admin | Letters, encryption and logins at a mail server have many rules. The one that everybody uses in Rust |
| `reqwest` | Asks the SSO, the push services and GitHub for the newest version; trusts the certificates of the system | openidconnect is built on it |
| `web-push-native` | Locks and signs a message for a device | Never write this yourself. All in Rust, no OpenSSL |
| `webauthn-rs` | Passkeys: finger, face or security key | Never write this yourself; made by Kanidm |
| `webauthn-rs-proto` | The words of `webauthn-rs`, to change one wish of ours | Same project |
| `webauthn-authenticator-rs` | Only in tests: plays a finger | Same project |
| `totp-rs` | Checks the codes of an authenticator app | Small, but never write this yourself |
| `chacha20poly1305` | Locks the secrets in the database | Never write this yourself |
| `governor` | Slows down whoever tries many passwords | Exact and with little memory |
| `base64` | Keys as text | Tiny, already inside |
| `tower` | Only in tests: sends requests without a network | axum is built on it |
| `tracing` | Logs | axkit is built on it |
| `rust-embed` | The website inside the program | 50 fiddly lines of build script |

One more program is in the image, built by us with only what we need (39 MB, with `ffprobe`): `ffmpeg`, for photos of iPhones, a moment of a film, and films that a browser cannot play as they are. Every one of these formats took its makers years. In it is `x264`, still the best at making films that play everywhere. That makes this one program GPL, and Raff only starts it.

So is a model, 160 MB: [`bekko-embedding-v1-a25m`](https://huggingface.co/hotchpotch/bekko-embedding-v1-a25m), MIT. It turns a text into 384 numbers that are near to those of a text about the same, also in another language. Nothing leaves the server. In our test with short questions in six languages the right file was among the first five for 95 of 100, better than with four others of its size. The program that cuts a text into its pieces is ours: the library for it needs nine times the memory for the same answer.

Four more models, 39 MB together, read what is written in scans and photos: [PP-OCR](https://github.com/PaddlePaddle/PaddleOCR) of PaddlePaddle, Apache 2.0. One finds the lines, one reads Latin letters, Chinese and Japanese, one Arabic letters and one Cyrillic ones. On 50 old and noisy forms they found 91 of 100 words. Tesseract, which everybody knows, found 63, and it is a big C++ program. The part around them, about 400 lines, is ours: it cuts out the lines, also slanted ones, and notices pages that lie on their side or on their head.

## Web

| Library | What for | Why not our own |
| --- | --- | --- |
| `svelte` | Screens | It is the base of the web app |
| `@sveltejs/kit` | Pages, links, building | Made for Svelte by the same people |
| `@sveltejs/adapter-static` | Turns the web app into plain files | Part of SvelteKit |
| `@sveltejs/vite-plugin-svelte` | Lets Vite read Svelte | Part of Svelte |
| `vite` | Building, and showing changes at once | SvelteKit needs it |
| `typescript` | Types | Finds mistakes before a person does |
| `@types/node` | Types for the test settings | Belongs to TypeScript |
| `svelte-check` | Types inside Svelte files | Part of Svelte |
| `oxlint` | Common mistakes | Fast, knows Svelte |
| `oxfmt` | One style of writing | Same project as oxlint |
| `@tanstack/svelte-query` | Asks the server, remembers answers, tries again | The hard parts of loading data |
| `orval` | Makes the code that talks to our API from its description | No types written twice |
| `tus-js-client` | Sends big files in pieces and goes on after a break | The other half of the server's open tus standard, made by its authors |
| `pdfjs-dist` | Shows PDFs. Loaded only when somebody opens one | Firefox shows its PDFs with it |
| `markdown-it` | Shows Markdown as it is meant. Loaded only when somebody opens one | Never lets a page or a dangerous link inside the text through, so it needs no second library that cleans up behind it, as `marked` does |
| `@codemirror/view` | Shows and changes texts and code, also with 100,000 lines. Loaded only when somebody opens one | Writing in a browser is years of work. A quarter of `monaco-editor`, and it works on phones |
| `@codemirror/state` | The text in it | Same project |
| `@codemirror/language` | Its colours | Same project |
| `@codemirror/language-data` | Which language belongs to which ending; each one is loaded when it is needed | Same project |
| `@codemirror/commands` | Its keys, and taking back what was written | Same project |
| `@codemirror/search` | Its search | Same project |
| `@lezer/highlight` | The names of what gets a colour | Same project |
| `world-atlas` | The countries on the small map of a photo. Loaded only when somebody looks at one with a place | Natural Earth, free for everybody, already made small. A map from outside would learn where every photo was taken |
| `topojson-client` | Reads it | By the same person |
| `@types/topojson-client` | Its types | |
| `@videojs/html` | The buttons of a film: time, sound, speed, full screen, keys, fingers. Loaded only when somebody opens one | Video.js, made since 2010. `media-chrome` is as small, but has no double tap and tells screen readers less |
| `bits-ui` | The calendar for choosing a day: keys, screen readers, first day of the week. Loaded only when somebody needs it | The most used parts without a look for Svelte. The browser's own calendar looks different everywhere |
| `@internationalized/date` | Days without a time, for that calendar | Made by Adobe, `bits-ui` is built on it |
| `uqr` | Draws the QR code for an authenticator app | The rules of QR codes; without any library of its own |
| `tailwindcss` | Styles, only with the colours of DESIGN.md | Less CSS to write and read |
| `@tailwindcss/vite` | Lets Vite read it | Part of Tailwind |
| `@inlang/paraglide-js` | Texts in several languages | A missing text does not build |
| `@inlang/plugin-message-format` | Reads the text files for it | Part of the same project |
| `@lucide/svelte` | Icons | Drawing 40 icons |
| `@fontsource-variable/readex-pro` | The letters, Latin and Arabic | Shipped with Raff, not loaded from others |
| `@playwright/test` | Uses the website like a person, in a real browser | Nobody writes this again |
| `@axe-core/playwright` | Finds what people with a screen reader or weak eyes cannot use | Years of rules |

The towns of the world, so a photo can say where it was taken without asking anybody, are in `server/helper/src/towns.tsv`: from [GeoNames](https://www.geonames.org), CC BY 4.0.

## The relay for iPhones

| Library | What for | Why not our own |
| --- | --- | --- |
| `jose` | Checks who sends, locks the tickets, signs for Apple | Never write this yourself. Without any library of its own |
| `valibot` | Looks at what comes from outside, and gives it its type | A type that nobody checked is only a hope. A tenth of `zod` |
| `wrangler` | Brings it to Cloudflare, and makes the types of what it may use | Made by Cloudflare |
| `vitest` | Runs its tests | The next one needs it |
| `@cloudflare/vitest-plugin` | In the same runtime as at Cloudflare | Made by Cloudflare |

## raffdrive.app

| Library | What for | Why not our own |
| --- | --- | --- |
| `astro` | Makes the pages: one frame around all, texts in Markdown, pictures in every size | It sends no program of its own to the browser |
| `@astrojs/sitemap` | The list of pages for search engines | Part of Astro |
| `@astrojs/check` | Types inside its files | Part of Astro |
| `@lucide/astro` | Icons, the same as in Raff | Same project as `@lucide/svelte` |

## Android

What Google makes for Android counts as a part of the phone. Everything else has to be worth it.

| Library | What for | Why not our own |
| --- | --- | --- |
| `com.android.application` | Builds the app | The only way |
| `org.jetbrains.kotlin:kotlin-gradle-plugin` | The language | Google's own choice for Android |
| `org.jetbrains.kotlin.plugin.compose` | Lets Kotlin read screens | Part of Kotlin |
| `org.jetbrains.kotlin.plugin.serialization` | Reads and writes JSON without looking into classes while running | Part of Kotlin |
| `org.jetbrains.kotlinx:kotlinx-serialization-json` | The same, at run time | Made by the people of Kotlin |
| `org.openapi.generator` | Makes the types of all answers from `web/openapi.json` | No types written twice. The questions are ours: its own are 15,000 lines |
| `com.google.devtools.ksp` | Lets Room write its code | Room needs it |
| `androidx.compose:compose-bom` | Versions of Compose that fit together | Part of Compose |
| `androidx.compose.material3:material3` | Buttons, drawers, dialogs, fields | They behave like the rest of the phone |
| `androidx.activity:activity-compose` | Shows them in a window | Part of Compose |
| `androidx.lifecycle:lifecycle-runtime-compose` | Stops asking while nobody looks | Part of Compose |
| `androidx.navigation3:navigation3-ui` | From screen to screen, and back with a finger | The back gesture of every Android version |
| `androidx.core:core-splashscreen` | The first moment, the same on every version | Older phones have none |
| `androidx.browser:browser` | The login in the browser of the phone | Every way to log in works, and no other app can catch the answer |
| `androidx.room3` | The copy of the list on the phone, checked while building | Google's own, on the phone's SQLite |
| `androidx.room3:room3-runtime` | The same, at run time | |
| `androidx.room3:room3-compiler` | Writes that code | |
| `androidx.sqlite:sqlite-framework` | Uses the SQLite of the phone, instead of bringing one | |
| `androidx.work:work-runtime` | Uploads go on when the app is closed or the phone restarts | Every phone maker has its own rules for that |
| `com.squareup.okhttp3:okhttp` | Talks to the server | Nearly every app does it with this one; Android itself did |
| `com.squareup.okhttp3:okhttp-coroutines` | Waits for the answer without a thread | Same project |
| `com.squareup.okhttp3:mockwebserver3` | Only in tests: a server that breaks on command | Same project |
| `io.coil-kt.coil3:coil-compose` | Loads, shrinks and keeps pictures | The usual one for Compose |
| `io.coil-kt.coil3:coil-network-okhttp` | Lets it use our connection | Same project |
| `io.coil-kt.coil3:coil-gif` | Pictures that move | Same project |
| `androidx.exifinterface:exifinterface` | Says which way is up in a photo | Coil brings it anyway; the one inside Android has old bugs |
| `me.saket.telephoto:zoomable-image-coil3` | Two fingers and a double tap make a picture bigger, and huge ones come in parts | The feel of a good photo app is a year of work |
| `com.mikepenz:multiplatform-markdown-renderer` | Shows Markdown as it is meant | The one most Compose apps use; what a link may open is ours |
| `com.mikepenz:multiplatform-markdown-renderer-code` | Gives code its colours | Same project |
| `androidx.media3:media3-exoplayer` | Plays films and songs | Google's own, and every phone maker has other bugs |
| `androidx.media3:media3-datasource-okhttp` | Lets it use our connection | Same project |
| `androidx.media3:media3-ui-compose` | The area a film is drawn on. The buttons are ours | Same project |
| `org.unifiedpush.android:connector` | Messages while the app is closed. It keeps the key and unlocks them | An open standard: with Google, or without it. Each phone picks its own way |
| `org.unifiedpush.android:embedded-fcm-distributor` | The way through Google, for everybody who has no other one | Same project. No account at Google, and none of its libraries |
| `com.google.guava:guava` | Nothing of ours. Media3 brings it, and we only say which version | The one Media3 asks for has a known hole |
| `com.composables:icons-lucide-android` | The icons of the website | Only the ones we use reach the phone |
| `com.pinterest.ktlint:ktlint-cli` | One style of writing | The usual one for Kotlin |
| `junit:junit` | Runs tests | Everyone uses it |
| `androidx.test:runner` | Runs them on a phone | |
| `androidx.compose.ui:ui-test-junit4` | Uses the screens like a person | |
| `androidx.compose.ui:ui-test-manifest` | An empty window for those tests | |
| `androidx.test.uiautomator:uiautomator` | Presses what is outside the app | |

## The app for iPhones

What Apple makes counts as a part of the phone. Only two others were worth it.

| Library | What for | Why not our own |
| --- | --- | --- |
| `GRDB` | The copy of the list on the phone, and lists that change by themselves | The usual one for SQLite in Swift. Apple's own SwiftData hides its SQL |
| `Nuke` | Loads, shrinks and keeps pictures | The usual one, with a cache that survives a restart |

## The stores

Ruby is only needed by whoever sends something to Google Play or the App Store.

| Library | What for | Why not our own |
| --- | --- | --- |
| `fastlane` | Sends the apps, words and pictures to both stores | The one everybody uses. It knows the rules of both, which change often |

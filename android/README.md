# The app for Android

Kotlin and Jetpack Compose, for Android 8 and newer. [DESIGN.md](../DESIGN.md) says how it looks, [AGENTS.md](../AGENTS.md) what counts.

| Folder in `app/src/main/kotlin/app/raffdrive` | What is in it |
| --- | --- |
| `net` | All questions to the server. The types of the answers are made from `web/openapi.json` while building |
| `store` | What the phone remembers, with all SQL |
| `login` | Which server, and who |
| `files` | Lists of files and what one can do with them |
| `view` | Pictures, films, PDFs and texts |
| `uploads`, `photos` | What goes to the server, also while the app is closed |
| `downloads` | What comes to the phone, and what stays there |
| `phone` | Raff inside the Files app of the phone |
| `settings` | Settings and the lock |
| `ui` | Colours, letters, buttons |

## Build

You need a JDK 17 and the Android SDK, for example from Android Studio, with `ANDROID_HOME` set to its folder.

```sh
./gradlew installDebug   # puts it on the phone that is connected
./gradlew format         # tidies the code
../check android         # style, mistakes, tests, and a finished app
../check phone           # uses the app on every running emulator, with a real Raff
```

A finished app needs a key of its own, or no phone takes it:

```sh
keytool -genkeypair -keystore raff.keystore -alias raff -keyalg EC -validity 20000
RAFF_KEYSTORE=$PWD/raff.keystore RAFF_KEYSTORE_PASSWORD=... ./gradlew assembleRelease
```

Keep that file for ever. An update signed with another key is refused, and people would have to delete the app first.

# The app for iPhones

Swift and SwiftUI, for iOS 17 and newer. [DESIGN.md](../DESIGN.md) says how it looks, [AGENTS.md](../AGENTS.md) what counts.

| Folder in `Raff` | What is in it |
| --- | --- |
| `Net` | All questions to the server |
| `Store` | What the phone remembers, with all SQL |
| `Login` | Which server, and who |
| `Files` | Lists of files and what one can do with them |
| `Search` | Search, filters and saved searches |
| `View` | Pictures, films, PDFs and texts |
| `Uploads`, `Photos` | What goes to the server, also while the app is closed |
| `Places` | Settings, storage, news, the bin, the lock |
| `UI` | Colours, letters, buttons |
| `Net/Told`, `Places/Push` | Messages while the app is closed |
| `Made` | Made by `made.ts`: the types of the answers, the colours, the texts. Never change it by hand |

Beside `Raff` are three small programs that iOS starts alone. They share its files, its login and nothing else, see `Login/Common.swift`:

| Folder | What it is |
| --- | --- |
| `Share` | Raff in the share menu of other apps |
| `FilesApp` | Raff as a place in the Files app, and wherever another app opens or saves a file |
| `Message` | Opens a message that came while Raff was closed. They come through the [relay](../relay/README.md) |

`words` holds the few texts that only the iPhone needs. All others come from the app for Android.

## Build

At developer.apple.com, Xcode makes everything it needs by itself, with one exception: if it knows you only by an API key, make the app group of `Beside.entitlements` by hand, and tick it for each of the four apps.

You need a Mac with Xcode 26 and [XcodeGen](https://github.com/yonaskolb/XcodeGen), which makes the project from `project.yml`.

```sh
bun made.ts          # after a change of the API, a colour or a text
xcodegen             # makes Raff.xcodeproj
open Raff.xcodeproj  # choose your team and your iPhone, then Run
../check ios         # is everything in Made still right? Works on any computer
```

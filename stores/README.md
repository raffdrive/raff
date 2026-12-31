# The stores

Everything that Google Play and the App Store show about Raff is in this folder, and `../ship` sends it there.

| What | Where |
| --- | --- |
| The words, one file for each language | `texts/*.toml` |
| The pictures | `pictures/android`, `iphone`, `ipad`, `play` |
| The screens in those pictures | `pictures/raw`. Every name and photo in them is made up or free |
| How the pictures look | `pictures.ts` |
| What is sent, and how | `fastlane/Fastfile` |

## Change something

```sh
./ship check          # does everything fit? Sends nothing
./ship pictures       # after a new screen or caption
./ship stores --try   # Google says whether it would take it. Apple cannot do that
./ship stores         # sends words and pictures
```

It needs [Bun](https://bun.sh), Ruby (`cd stores && bundle install`) and the [Infisical](https://infisical.com/docs/cli/overview) program. The first time: `infisical login && infisical init`.

## Release a version

1. Write the new version into `server/Cargo.toml` and what is new into `news` of every language. Merge that.
2. `git tag v0.2.0 && git push origin v0.2.0`. GitHub builds the image and the release page. An app that has changed since the last release is built too, and testers get it in Google Play or TestFlight. One that has not keeps its version: `./ship versions` tells.
3. Try them. Then press the button in each store: Google Play Console, "Promote release"; App Store Connect, "Submit for Review".

Nothing gets to people without that button.

## The keys

They are in Infisical, and nowhere in this project. Infisical hands the folder `GitHub` to GitHub by itself, into the environment `release`, which only a version tag may use.

| Folder | Name | What it is |
| --- | --- | --- |
| `GitHub` | `GOOGLE_PLAY_SERVICE_ACCOUNT_JSON` | Lets fastlane into Google Play |
| `GitHub` | `RAFF_KEYSTORE_BASE64`, `RAFF_KEYSTORE_PASSWORD` | Signs the app for Android. Never lose it |
| `GitHub` | `APPSTORE_UPLOAD_KEY`, `APPSTORE_UPLOAD_KEY_ID`, `APPSTORE_ISSUER_ID`, `APPLE_TEAM_ID` | Hands the app to TestFlight. Role "Developer", so it cannot release anything |
| `GitHub` | `APPLE_CERTIFICATE_BASE64`, `APPLE_CERTIFICATE_PASSWORD` | Signs the app for the iPhone. After a year: `./ship signing` |
| `Cloudflare` | `APPLE_KEY`, `APPLE_KEY_ID`, `APPLE_TEAM`, `TICKET_KEY` | For the [relay](../relay/README.md) |
| at the top | `APPSTORE_KEY`, `APPSTORE_KEY_ID` | Changes the page in the App Store, and makes certificates. Role "Admin", so it never goes to GitHub |
| at the top | `REVIEW_SERVER`, `REVIEW_USER`, `REVIEW_PASSWORD` | A Raff for the people at Apple who try the app. Only for `./ship stores` |

## Only by hand, once

The stores ask some things only on their websites. These answers fit what the apps do today.

**Google Play Console**

| Question | Answer |
| --- | --- |
| App access | Needs a login: the name and password of the review server. Its address goes into the notes |
| Ads | No |
| Content rating | Utility. No to everything, but yes to "users share content", which here means their own files |
| Target audience | 18 and over |
| Data safety, collects data? | Yes: Google also counts what goes to the server of the user. Name, email, user IDs, photos, videos, all three kinds of audio, files and documents, app interactions (the list of logins and changes), other content of users (tags and saved searches), and as "device or other IDs" the address for push messages. Needed for the app to work, not for anything else |
| Data safety, shares data? | No |
| Data safety, can people create an account? | No. They log in with one that whoever runs the server made, or their SSO |
| Data safety, encrypted on the way? | No. In a home without https it is not |
| Data safety, can people have it deleted? | Yes, by whoever runs their server |
| Photo and video permission | Main feature: uploads all new photos of the chosen albums automatically, also while the app is closed |
| Foreground service, data sync | Network processing, other: shows the progress of uploads and downloads that the person started. Photos that upload by themselves do without it, because Google does not allow it for them. [The film](https://raffdrive.app/videos/android-upload.mp4) is in `../site/public/videos` |

**App Store Connect**

| Question | Answer |
| --- | --- |
| App privacy | Data not collected. Apple only counts what we, or those we work with, can read and keep |
| Encryption | Only what is exempt. The app already says so |
| Price | Free, in every country |

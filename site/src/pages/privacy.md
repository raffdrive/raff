---
layout: "@/layouts/MarkdownLayout.astro"
title: Privacy
description: What Raff Drive knows about you, and who sees it.
---

31 December 2026. For the apps, the server and this website.

You run Raff yourself, or somebody you know does. Your files, your account and everything you do in Raff are on that server. We, the makers of Raff Drive, cannot see any of it. There is no account with us, no ads and no tracking.

## Your files and your account

They go from your phone or browser to your server, and nowhere else. Whoever runs that server can see and delete them, and decides how long they stay. If it belongs to your company or your family, ask them. To see everything they have about you, or to have your account and your files deleted, ask them too: we cannot reach any of it.

## What the apps may use on your phone

- **Files**, if you upload them, send them to Raff from another app, or keep them on the phone to open them without internet.
- **Photos and videos**, if you switch on photo upload or choose some yourself. They go to your server as they are, also with the place and time that your camera wrote into them.
- **Camera and microphone**, if you take a photo or a video inside the app.
- **Fingerprint or face**, if you lock the app. Your phone checks it, and the app only hears yes or no.
- **The local network**, to find a server in your home.

## Notifications

They are optional. Your server encrypts every message, and only your phone or browser can open it. On the way there, others see that a message came, but not what is in it:

| Where | Who passes it on |
| --- | --- |
| Android | The push service of your phone. Usually that is Google, or another one that you have chosen. |
| iPhone and iPad | A small server of ours, and then Apple. Ours sees when a message comes, the IP address of your server and the push token, which is the address that Apple gives your device for this. It writes none of that down. If you switch messages off, it keeps a random number for a year at most, so that nobody can use the old permission. That number says nothing about you. |
| Browser | The push service of its maker, such as Google, Mozilla or Apple. |

## What a server asks by itself

Once a day, your server asks GitHub for the newest version of Raff. GitHub sees the IP address of your server then. Whoever runs it can switch that off.

If you connect an SSO, a mail server or a virus scanner, your server talks to those as well. You choose which ones. The virus scanner, ClamAV, also downloads its newest list of viruses.

## This website

It sets no cookies and counts nobody. If you switch between light and dark, only your browser remembers that. Cloudflare delivers it for us, and handles your IP address for that.

## The stores

If you get the app from Google Play or the App Store, Google and Apple know that. They show us how many people have the app and, if you allowed that on your phone, reports of crashes. We do not see who you are.

To test the Android app, you join a Google Group. We see the name and email address you join with, and use them only for the test. Google runs the group, with its own privacy policy. You can leave at any time.

## Questions, and changes

Write to [hello@raffdrive.app](mailto:hello@raffdrive.app). We use your email only to answer you. You can ask us what we have about you, and have it corrected or deleted. You can also complain to the data protection authority of your country.

If something here changes, the date at the top changes too, and [earlier versions](https://github.com/raffdrive/raff/commits/main/site/src/pages/privacy.md) are on GitHub.

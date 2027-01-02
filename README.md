<h1><img src="web/static/icon.svg" width="40" align="top" alt=""> Raff Drive</h1>

A file server you run yourself, for a family or a company. Open source, with apps for the phone. Raff (رفّ) is Arabic for shelf.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/pictures/raff-dark.webp">
  <img src="docs/pictures/raff-light.webp" alt="Raff in the browser, showing a list of files, and on a phone, showing photos">
</picture>

- Upload whole folders, share with people, groups or by link, and get back older versions and deleted files
- Search in names and in the text of PDFs, Office files, scans and photos
- Open photos, films, music, PDFs and Office files without another program
- New photos upload from the phone automatically
- Password, passkey, authenticator app or your own SSO
- A network drive for Windows, Mac and Linux
- English, Arabic, French, German, Spanish and Turkish

## How it compares

We installed all four on the same computer and measured them. [All numbers, all features and how it was tested](https://raffdrive.app/compare), or [run it yourself](compare/README.md).

| | Raff | Nextcloud | OpenCloud | Seafile |
| --- | --- | --- | --- | --- |
| Upload 1,000 small files | **0.4 s** | 25.4 s | 6.7 s | 19.5 s |
| Upload one file of 1 GB | **1.4 s** | 6.0 s | 3.8 s | 4.1 s |
| Download on the first visit | **0.3 MB** | 6.3 MB | 1.0 MB | 2.9 MB |
| Memory while uploading, at most | **246 MB** | 327 MB | 301 MB | 833 MB |
| Memory when nobody uses it | 198 MB | **161 MB** | 277 MB | 702 MB |
| Search inside files | Built in | 3 more apps | With Apache Tika | In the paid edition |
| Search by meaning | Built in | With Context Chat | Not in its documentation | In the paid edition |
| A program that syncs to your computer | No, only a network drive | Yes | Yes | Yes |
| Edit Office files together | Planned | With Nextcloud Office | With Collabora | With Collabora |
| End-to-end encryption | No | Yes | Yes | Yes |
| Calendar, contacts | No | Yes | With Radicale | No |

## Install

You need Docker, on a computer that is always on.

```sh
mkdir raff && cd raff
curl -LO https://github.com/raffdrive/raff/releases/latest/download/compose.yaml
docker compose up --wait
docker compose logs raff    # shows the code for the setup
```

Open http://localhost:8480 and enter the code. There is no settings file to edit. To reach Raff from your phone, or to set it up on a rented server, [put it behind https](docs/install.md#with-https).

## Documentation

- [Install](docs/install.md): https, your own folder, updates
- [Move from Nextcloud or OpenCloud](docs/move.md): everybody at once, with shares and links
- [Files](docs/files.md): from a folder, the network drive, and out again
- [Log in](docs/login.md): SSO, invitations and email
- [Backup](docs/backup.md), and how to bring it back
- [Settings](docs/settings.md): all of them, and the virus scanner

The apps: [Android](android/README.md) and [iPhone](ios/README.md).

## Help

Something does not work, or could be better? [Open an issue](https://github.com/raffdrive/raff/issues). To change it yourself, or to add your language, see [CONTRIBUTING.md](CONTRIBUTING.md). Found a security hole? Please tell us [in private](SECURITY.md).

## Licence

[AGPL-3.0](LICENSE). You may use Raff for anything, including in a company. If you pass it on, or change it and let others use it over a network, you must give them the full source code under the same licence.

Additional permission under section 7: you may distribute the mobile apps through app stores, such as Google Play and the App Store, even where their terms add restrictions that the AGPL would forbid. Everything else in the AGPL still applies, including the source code.

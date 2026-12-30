# Raff

A file server you run yourself, for a family or a company. Raff (رفّ) is Arabic for shelf.

It is being built. What works in the browser, on a computer and on a phone:

- Files and folders: upload whole folders, share with people, groups and by link, versions, a bin, zips
- Search in names and in the text of PDFs, Word, Excel, PowerPoint, LibreOffice and books
- Small pictures of photos (iPhones too), films and PDFs, and a viewer for them
- A [network drive](#network-drive) for the file manager of your computer and for other programs
- In English, Arabic, German, French, Spanish and Turkish, see [Languages](#languages)
- Accounts with a password, an authenticator app, a passkey or your SSO, and shared drives for teams

The [app for Android](android/README.md) does all of this too. It also uploads new photos by itself, keeps files for times without a network, and shows Raff wherever another app opens or saves a file. The [app for iPhones](ios/README.md) can do nearly all of that, and is still being tested.

- [PRODUCT.md](PRODUCT.md): who it is for
- [DESIGN.md](DESIGN.md): how it looks
- [AGENTS.md](AGENTS.md): what counts, the rules for the code, and which folder holds what

## Start

```sh
docker compose up --wait           # then open http://localhost:8480
docker compose logs raff          # shows the code for the setup
```

There is no settings file to edit. If you want to change something, put it into a file named `.env` next to `compose.yaml`, see [Settings](#settings).

## With https

Passkeys, and logging in from other devices without anybody reading along, need https. For that you put a proxy in front, on the same computer. With [Caddy](https://caddyserver.com) this is the whole file:

```
files.example.com {
  reverse_proxy localhost:8480
}
```

Other proxies work too, if they pass on two things: the address that people typed, and the address of whoever is asking. Caddy does it by itself. For nginx:

```
proxy_pass http://localhost:8480;
proxy_set_header Host $http_host;
proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
client_max_body_size 0;       # otherwise it refuses files over 1 MB
proxy_request_buffering off;  # otherwise it collects every upload first
```

Traefik ends an upload after 60 seconds, which is too short for a big file through a slow line. Give its entry point `transport.respondingTimeouts.readTimeout: 0`.

Open Raff there and do the setup, so it knows its address. Did you set it up somewhere else? Admin, Server, "Use this address from now on".

## At home without https

Only this computer can open Raff. To let in your whole network without a proxy, put this into `.env`:

```sh
RAFF_PORT=8480   # for every device in the network, not only this computer
RAFF_PROXIES=0   # nothing is in front, so believe nobody who says otherwise
```

## Log in with your SSO

Admin, Server, "Add an SSO". It shows the address that your SSO wants to know (redirect URL). Then Raff needs three things: the address of the SSO, a client ID and a client secret.

| SSO | Its address |
| --- | --- |
| Kanidm | `https://idm.example.com/oauth2/openid/raff` |
| Keycloak | `https://sso.example.com/realms/NAME` |
| Authentik | `https://sso.example.com/application/o/raff/` |
| Google | `https://accounts.google.com` |
| Another one | whatever it calls issuer. It has to speak OpenID Connect |

**SSO only.** Most homes want one way to log in. Admin, Server, "SSO only" switches off passwords, authenticator apps and passkeys for everybody. Whoever has not connected the SSO yet needs a new link from an admin.

**Without the website.** The same as environment variables, for example in `.env`. A new Raff then needs no password at all, not even for the setup:

```sh
RAFF__SSO__ADDRESS=https://idm.example.com/oauth2/openid/raff
RAFF__SSO__CLIENT_ID=raff
RAFF__SSO__CLIENT_SECRET=...
RAFF__SSO__NAME=Kanidm        # what the button says
RAFF__SSO__NEW_PEOPLE=true    # everybody there gets an account, without an invitation
RAFF__SSO__ONLY=true          # no passwords, authenticator apps or passkeys
```

The SSO wants to know a redirect URL: the address of your Raff with `/api/sso/callback` at the end. What is set here shows on the website, but can only be changed here. If you take a line away, the last value stays, and the website can change it again.

Does your SSO have a certificate from your own authority? Put a file into the container and set `SSL_CERT_FILE` to its path. It replaces the usual list, so if you also use an SSO on the internet, the file needs both.

If the SSO is down, everybody who is logged in stays logged in.

## Network drive

Settings, "Network drive" makes a password for one computer or program, and says where to enter it. Any program that speaks WebDAV can use it: the file managers of Windows, Mac and Linux, LibreOffice, rclone, and many apps for phones. The address is that of your Raff with `/dav` at the end.

- Whoever has the password sees the same files as you, and nothing else: no settings, no other people. Every program is a line under Devices. Remove it there, and it is out.
- What is deleted goes into the bin, and a file that is saved again gets a newer version.
- A file that is open in LibreOffice or Word is locked for everybody else, also when they came to it through a shared folder. The website still saves, as a newer version.
- Windows needs [https](#with-https), and by itself only opens files up to 50 MB. Its registry value `FileSizeLimitInBytes` under `WebClient\Parameters` raises that.

## Mails

Admin, Server, "Email". Any mail server works, such as the one of your provider. Then invitations go out by themselves, and people hear about what they have not seen yet. Everybody chooses in Settings about what. Without a mail server you pass invitations on yourself.

The same as environment variables:

```sh
RAFF__MAIL__HOST=smtp.example.com
RAFF__MAIL__FROM=raff@example.com
RAFF__MAIL__USER=raff@example.com
RAFF__MAIL__PASSWORD=...
RAFF__MAIL__SECURITY=tls      # or starttls, or none for one on the same computer
RAFF__MAIL__PORT=465          # only if it is an unusual one
```

## Your own folder

Without any settings, Docker keeps the files in a volume of its own. If you want them in a normal folder, for example on a big disk, make one and put this into `.env` before the first start:

```sh
RAFF_DATA=/srv/raff        # all files
RAFF_USER=1000:1000         # whom the folder belongs to, see `id`
RAFF_DATABASE=/srv/raff-db # only if you want it on another disk than Docker
RAFF_CACHE=/srv/fast        # small pictures and the search, if you want them on another disk
```

The files can be on a big, slow disk that turns. The database belongs on an SSD: otherwise everything takes about five times as long.

Did you start without it? `docker compose cp raff:/data/. /srv/raff` copies the files there.

## Backup

Use any tool you like. Everything is in [your own folder](#your-own-folder). What is in `cache` Raff can make again in a short time, so it can stay out. Only the database needs a copy that a program can make while it runs. With [restic](https://restic.net), every night:

```sh
#!/bin/sh -e
docker compose exec -T postgres pg_dump -U raff -Fc raff > /srv/raff/database.new
mv /srv/raff/database.new /srv/raff/database.dump
restic backup /srv/raff --exclude /srv/raff/cache
```

Raff can stay on, and people can go on working. Two things count:

- First the database, then the files. Raff never changes a file on the disk, and deletes it a week after nobody needs it. So everything that is in the database is also in the copy, if that is done within a week.
- A copy of the folder `RAFF_DATABASE` is no backup.

And back: put the folder where it was, or anywhere else, and start a Raff with an empty database. If the second line shows an error, nothing was restored:

```sh
docker compose up --wait postgres
docker compose exec -T postgres pg_restore -U raff -d raff -1 < /srv/raff/database.dump
docker compose up --wait
docker compose exec raff raff check   # reads every file again
```

The search and the small pictures come back by themselves, about a thousand files in a minute. What took longer, like reading scans and learning what files are about, is in the database. `raff check` also names files that came after the backup. You can delete them, nobody can open them any more.

`raff check` can also run at any other time. By itself, Raff reads every file again once a month, and writes into its log if one is damaged. Such a file comes back from a backup: copy it to where it was. Uploading the same file again works too.

## Bring your files

From OpenCloud, Nextcloud or any other folder. It copies, and changes nothing there:

```sh
docker compose run --rm --volume /path/to/the/folder:/import:ro raff raff import /import you@example.com
```

They come into the drive of this person, with their folders and dates. It can run while people work, and as often as you like: the next time only what is new comes. So first take everything, try Raff for some days, and then take the rest.

- A file that was changed in Raff meanwhile stays as it is. One that was moved, renamed or deleted there comes again.
- OpenCloud has the files of a person in `storage/users/users/<id>`, Nextcloud in `<name>/files`.
- Raff has to be allowed to read them. They belong to the user `RAFF_USER`, or everybody may read them.
- Older versions, shares, links and what is in the bin stay behind.

## Take everything out

On the disk, small files are packed together. This writes everything as normal files and folders, one folder for every person and every shared drive:

```sh
mkdir export
docker compose run --rm --user "$(id -u)" --volume ./export:/export raff raff export /export
```

## Virus scanner

[ClamAV](https://www.clamav.net) comes with it, but it is off, because it needs about 2 GB of memory. To switch it on, put this into `.env`:

```sh
COMPOSE_PROFILES=clamav
RAFF__SCANNER__CLAMAV=clamav:3310
```

New files are scanned right after they are saved, and older ones one after the other. Nobody can download a file with a virus. Whoever uploaded a file can open it at once, everybody else only after the scan. What the scanner cannot look into, such as a locked zip or a file with more than 100 MB, opens with a warning.

## Update

The settings say whether there is a newer version. To get it:

```sh
docker compose pull
docker compose up --wait
```

If an update fails, it changes nothing: put the version before into `.env`, such as `RAFF_VERSION=0.1.0`, and it still works. The same line keeps Raff at one version until you change it.

## The only admin cannot log in any more

```sh
docker compose exec raff raff link you@example.com
```

The link also works with "SSO only". And if the SSO itself is gone for good, `RAFF__SSO__ONLY=false` lets passwords in again.

## Settings

All of them are environment variables, and none is needed.

| Name | What it does |
| --- | --- |
| `RAFF__DATABASE__URL` | Another Postgres, version 18 or newer. Raff's user has to own the database |
| `RAFF__HTTP__PROXIES` | How many proxies are in front, 1 if nothing is set. Raff needs it to know who is asking, for the list of devices and to slow down whoever tries many passwords |
| `RAFF__DATA` | The folder for all files and the key. With Docker see [Your own folder](#your-own-folder) |
| `RAFF__CACHE` | The folder for small pictures and the search, `cache` in the folder above if nothing is set. With Docker: `RAFF_CACHE` |
| `RAFF__STORAGE__KEEP_DELETED_DAYS` | So long things stay in the trash, and older versions of a file: 30 if nothing is set |
| `RAFF__STORAGE__DRIVE_LIMIT_GB` | So much fits into every drive that has no limit of its own |
| `RAFF__STORAGE__KEEP_FREE_MB` | So much stays free on the disk, 1024 if nothing is set. Before that, uploads stop |
| `RAFF__SCANNER__CLAMAV` | See [Virus scanner](#virus-scanner) |
| `RAFF__SEARCH__READ_PICTURES` | `true` reads what is written in scans and photos, `false` never does. If nothing is set, an admin decides on the website |
| `RAFF__SEARCH__MEANING` | `false` finds files only by their words, and not by what they are about. That saves memory: the program for it needs about 100 MB while it runs. If nothing is set, an admin decides on the website |
| `RAFF__UPDATES` | `false` never asks GitHub whether there is a newer version of Raff. Otherwise it does once a day, and the settings show it |
| `RAFF__MAIL__...` | See [Mails](#mails) |
| `RAFF__PUSH__LOCAL` | `true` lets devices use a push service in your own network, such as your own ntfy. Usually Raff sends messages only to the internet |
| `RAFF__SSO__...` | See [Log in with your SSO](#log-in-with-your-sso) |

## Languages

The website and the app use the language of the browser and the phone, and everybody can choose another one in their settings. Something reads wrong, or yours is not there yet? A language is three files, each a list of short texts beside the English ones:

- the website: `web/messages/de.json`
- the app: `android/app/src/main/res/values-de/strings.xml`
- errors and emails of the server: `server/api/languages/de.json`

For a new one, also add it to `web/project.inlang/settings.json` and `web/src/app.html`. `bun tests/languages.ts` says what is missing.

## Working on it

`docker build -t ghcr.io/raffdrive/raff .` builds the image from what is in this folder, and `docker compose up --wait` starts it.

`./check` runs the tests for every change, and `./check release` all there are. It needs Docker, Rust and Bun. The licence is chosen before the first public release.

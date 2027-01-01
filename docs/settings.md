# Settings

All of them are environment variables, for example in `.env`. None is needed.

| Name | What it does |
| --- | --- |
| `RAFF__DATABASE__URL` | Another Postgres, version 18 or newer. Raff's user has to own the database |
| `RAFF__HTTP__PROXIES` | How many proxies are in front, 1 if nothing is set. Raff needs it to know who is asking, for the list of devices and to slow down whoever tries many passwords |
| `RAFF__DATA` | The folder for all files and the key. With Docker see [Your own folder](install.md#your-own-folder) |
| `RAFF__CACHE` | The folder for small pictures and the search, `cache` in the folder above if nothing is set. With Docker: `RAFF_CACHE` |
| `RAFF__STORAGE__KEEP_DELETED_DAYS` | How many days Raff keeps deleted files and older versions: 30 if nothing is set |
| `RAFF__STORAGE__DRIVE_LIMIT_GB` | How many GB fit into a drive that has no limit of its own |
| `RAFF__STORAGE__KEEP_FREE_MB` | How many MB stay free on the disk, 1024 if nothing is set. Uploads stop before that |
| `RAFF__SCANNER__CLAMAV` | See [Virus scanner](#virus-scanner) |
| `RAFF__SEARCH__READ_PICTURES` | `true` reads what is written in scans and photos, `false` never does. If nothing is set, an admin decides |
| `RAFF__SEARCH__MEANING` | `false` finds files only by their words, and not by what they are about. That saves memory: the program for it needs about 100 MB while it runs. If nothing is set, an admin decides |
| `RAFF__LINKS__PORT` | A second port with nothing but public links behind it, such as `8481`. See [Share with people outside](install.md#share-with-people-outside) |
| `RAFF__LINKS__ADDRESS` | What public links begin with, such as `https://share.example.com`. If nothing is set, they begin like all of Raff |
| `RAFF__UPDATES` | `false` never asks GitHub whether there is a newer version of Raff. Otherwise it does once a day, and the settings show it |
| `RAFF__MAIL__...` | See [Email](login.md#email) |
| `RAFF__PUSH__LOCAL` | `true` lets devices use a push service in your own network, such as your own ntfy. Usually Raff sends messages only to the internet |
| `RAFF__SSO__...` | See [Log in with your SSO](login.md#log-in-with-your-sso) |

Only `compose.yaml` reads these:

| Name | What it does |
| --- | --- |
| `RAFF_VERSION` | Stay at one version, such as `0.1.0` |
| `RAFF_PORT` | Where Raff can be reached, `127.0.0.1:8480` if nothing is set. See [Install](install.md#with-https) |
| `RAFF_DATA`, `RAFF_DATABASE`, `RAFF_CACHE`, `RAFF_USER` | See [Your own folder](install.md#your-own-folder) |

## Virus scanner

[ClamAV](https://www.clamav.net) comes with it, but it is off, because it needs 2 to 4 GB of memory more. To switch it on, put this into `.env`:

```sh
COMPOSE_PROFILES=clamav
RAFF__SCANNER__CLAMAV=clamav:3310
```

New files are scanned right after they are saved, and older ones one after the other. Nobody can download a file with a virus. Whoever uploaded a file can open it at once, everybody else only after the scan. What the scanner cannot look into, such as a locked zip or a file with more than 100 MB, opens with a warning.

# Raff

A file server you run yourself, for a family or a company. "Raff" is a working name.

It is being built and cannot store files yet. What works: accounts, logging in with a password, a passkey, 6-digit codes or your SSO, invitations, and the list of devices.

- [PRODUCT.md](PRODUCT.md): who it is for
- [DESIGN.md](DESIGN.md): how it looks
- [CLAUDE.md](CLAUDE.md): the rules for the code, and which folder holds what

## Start

```sh
docker compose up --wait           # then open http://localhost:8480
docker compose logs raff          # shows the code for the setup
```

There is no settings file to edit.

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
```

Open Raff there and do the setup, so it knows its address. Did you set it up somewhere else? Admin, Server, "Use this address from now on".

## At home without https

Only this computer can open Raff. To let in your whole network without a proxy, put this into a file named `.env` next to `compose.yaml`:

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

Does your SSO have a certificate from your own authority? Put a file into the container and set `SSL_CERT_FILE` to its path. It replaces the usual list, so if you also use an SSO on the internet, the file needs both.

If the SSO is down, everybody who is logged in stays logged in.

## Backup

Two things belong together: the database, and the key that opens the secrets in it.

```sh
docker compose exec -T postgres pg_dump -U raff raff > raff.sql
docker compose cp raff:/data/key - > raff-key.tar
```

And back, into a new and empty Raff. If the second line shows an error, nothing was restored:

```sh
docker compose up --wait postgres
docker compose exec -T postgres psql -q -1 -v ON_ERROR_STOP=1 -U raff raff < raff.sql
docker compose create raff
docker compose cp - raff:/data < raff-key.tar
docker compose up --wait
```

## Update

Get the new version, then `docker compose up --build --wait`. If an update fails, it changes nothing: start the version before again, it still works.

## The only admin cannot log in any more

```sh
docker compose exec raff raff link you@example.com
```

## Settings

All of them are environment variables, and none is needed.

| Name | What it does |
| --- | --- |
| `RAFF__DATABASE__URL` | Another Postgres, version 18 or newer. Raff's user has to own the database |
| `RAFF__HTTP__PROXIES` | How many proxies are in front, 1 if nothing is set. Raff needs it to know who is asking, for the list of devices and to slow down whoever tries many passwords |
| `RAFF__DATA` | The folder for the key |

## Working on it

`./check` runs every test, the same as on GitHub. It needs Docker, Rust and Bun. The licence is chosen before the first public release.

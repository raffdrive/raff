# Install

You need [Docker](https://docs.docker.com/get-docker/) with Compose, on a computer that is always on, best with Linux. A small one is enough: 2 GB of memory, and a 64-bit processor from Intel, AMD or ARM.

```sh
mkdir raff && cd raff
curl -LO https://github.com/raffdrive/raff/releases/latest/download/compose.yaml
docker compose up --wait           # then open http://localhost:8480
docker compose logs raff           # shows the code for the setup
```

Is that a server without a screen, such as a rented one? Then set up [https](#with-https) first and open Raff there. Or run `ssh -L 8480:localhost:8480 your-server` on your own computer, and open the same address.

There is no settings file to edit. If you want to change something, put it into a file named `.env` next to `compose.yaml`. All that can be in it: [Settings](settings.md).

## With https

You need https for passkeys, and to log in safely from other devices. For that, put a proxy in front, on the same computer. With [Caddy](https://caddyserver.com) this is the whole file:

```
files.example.com {
  reverse_proxy localhost:8480
}
```

Other proxies work too, if they pass on two things: the address that people typed, and the address of whoever is asking. Caddy does so without any settings. For nginx:

```
proxy_pass http://localhost:8480;
proxy_set_header Host $http_host;
proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
client_max_body_size 0;       # otherwise it refuses files over 1 MB
proxy_request_buffering off;  # otherwise it collects every upload first
```

**The proxy runs in Docker too?** Then `localhost` is the container of the proxy itself. Let it into the network of Raff, and use `raff:8480` as the address:

```sh
docker network connect raff_default caddy   # the name of your proxy's container
docker restart caddy
```

To keep it after an update of the proxy, add `raff_default` as an `external` network to its own compose file. **The proxy runs on another computer?** Put `RAFF_PORT=8480` into `.env`, and let only the proxy reach that port.

Traefik ends an upload after 60 seconds, which is too short for a big file through a slow line. Give its entry point `transport.respondingTimeouts.readTimeout: 0`.

Open Raff there and do the setup, so it knows its address. Did you set it up somewhere else? Admin, Server, "Use this address from now on".

## At home without https

Only this computer can open Raff. To let in your whole network without a proxy, put this into `.env`:

```sh
RAFF_PORT=8480          # for every device in the network, not only this computer
RAFF__HTTP__PROXIES=0   # nothing is in front, so believe nobody who says otherwise
```

## Share with people outside

If everybody can reach your Raff from the internet, public links just work. If it stays at home, only the links can go outside: give them a port of their own. Put this into `.env`:

```sh
RAFF__LINKS__PORT=8481
RAFF__LINKS__ADDRESS=https://share.example.com   # what people outside open
```

Behind that port are the public links and nothing else: no login, no settings, and everything else is a plain 404, also for an admin. Links that you sent before keep working at the address they have.

Now one proxy has to lead `share.example.com` to that port. Use one that leads nowhere else: if the proxy for all of Raff is open to the internet, so is all of Raff. It has to be exactly one, so Raff can tell visitors apart when one of them tries many passwords.

**With a tunnel** your router needs no open port. For [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/), make a file `compose.override.yaml` next to `compose.yaml`, and choose `http://raff:8481` as the service for `share.example.com` at Cloudflare. Cloudflare can see what passes through.

```yaml
services:
  tunnel:
    image: cloudflare/cloudflared:latest
    command: tunnel run
    environment: { TUNNEL_TOKEN: "${TUNNEL_TOKEN}" } # from Cloudflare, put it into .env
    restart: unless-stopped
```

**With a proxy of your own** the settings are the same as [above](#with-https), only with 8481 instead of 8480. If it does not run in Docker, this `compose.override.yaml` opens the port for it. Leave `RAFF_PORT` as it is, because that one always leads to all of Raff.

```yaml
services:
  raff:
    ports: ["127.0.0.1:8481:8481"] # only for this computer
```

The proxy runs on another computer? Write `8481:8481` there, and let only the proxy reach that port.

At the end, run `docker compose up --wait`. Admin, Server shows the address of public links.

## Your own folder

Without any settings, Docker keeps the files in a volume of its own. If you want them in a normal folder, for example on a big disk, put this into `.env` before the first start:

```sh
RAFF_DATA=/srv/raff        # all files
RAFF_USER=1000:1000         # whom the folder belongs to, see `id`
RAFF_DATABASE=/srv/raff-db # only if you want it on another disk than Docker
RAFF_CACHE=/srv/fast        # small pictures and the search, if you want them on another disk
```

Make every folder you name there yourself, and give `RAFF_DATA` and `RAFF_CACHE` to that user, such as `sudo install -d -o 1000 -g 1000 /srv/raff`. If you leave it to Docker, they belong to root and Raff cannot write into them.

The files can be on a big, slow hard disk. The database belongs on an SSD: otherwise everything takes about five times as long.

Did you start without it? This copies the files there:

```sh
docker compose stop raff
sudo docker compose cp raff:/data/. /srv/raff
sudo chown -R 1000:1000 /srv/raff
```

Then add the lines to `.env`, except the one for the database, and run `docker compose up --wait`.

## Update

The settings say whether there is a newer version. To get it:

```sh
docker compose pull
docker compose up --wait
```

If an update fails, it has changed nothing: put the version before into `.env`, such as `RAFF_VERSION=0.1.0`, and run `docker compose up --wait` again. The same line keeps Raff at one version until you change it.

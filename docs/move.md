# Move from Nextcloud or OpenCloud

One command moves everybody at once: all people with all their files and dates. Shares, links, older versions and more come too, if you want them. Nothing changes in the old cloud, and you can go on using it meanwhile.

**Let an AI do it.** On the server, give this to an AI that can run commands there, such as Claude Code:

> Move my Nextcloud to Raff. Follow https://github.com/raffdrive/raff/blob/main/docs/move.md, steps 1 to 4. Ask me what should come besides the files. Show me everything that `--dry-run` says, above all who can open more than before, and wait for my yes before you move anything. Do step 5 only when I say so. Never change or delete files of the old cloud, and never use `chmod`, `chown` or `:Z` on them.

## Who gets which files

Raff recognizes people by their email. Nobody has to log in first, but everybody needs an account before their files can come. There are two ways:

- **Raff makes the accounts:** add `accounts` to `--with`, see below. At the end you get a link for each new person. There they choose a password, or your SSO if you have [set it up](login.md#log-in-with-your-sso).
- **They log in with the SSO once, before you move.** That makes the accounts too, if new people may come in on their own (`RAFF__SSO__NEW_PEOPLE=true`). Then nobody needs a link.

If somebody has no account and gets none, their files do not come, and the command says so.

Somebody uses another email in Raff, or has none in the old cloud? Add `--person ida=ida@example.com`: first their login name in the old cloud, then their email in Raff.

## 1. Get ready

- [Install Raff](install.md), open it in the browser and make your own account. If it will have an address of its own, set that up first, because the links for new people begin with it.
- Raff copies, so the disk needs room for everything once more.
- Raff has to reach the data folder of the old cloud. It is easiest if both are on the same computer. This shows where the folder is, with the name of the old cloud's container at the end:

```sh
docker inspect -f '{{ range .Mounts }}{{ .Destination }}  is  {{ .Source }}{{ println }}{{ end }}' nextcloud
```

| Old cloud | Its folder in the container |
| --- | --- |
| Nextcloud | `/var/www/html/data`. If only `/var/www/html` is in the list, add `/data` to the folder on the right |
| Nextcloud All-in-One | `/mnt/ncdata`, in the container `nextcloud-aio-nextcloud` |
| Nextcloud from linuxserver.io | `/data` |
| Nextcloud without Docker | See `datadirectory` in its `config/config.php` |
| OpenCloud | `/var/lib/opencloud` |

- Let Raff read it. This gives the user of Raff the right to read, and nothing else:

```sh
old=/path/to/the/data/folder
sudo setfacl -R -m u:65532:rX "$old"   # or the user in RAFF_USER, if you changed that
```

Do not use `chmod` or `chown` instead. The old cloud may not start any more after that.

## 2. Write down what the old cloud knows

Who the people are and what they share is not in the files. Run this in the folder of Raff while the old cloud is running. It makes the file `known.json`.

**Nextcloud.** A small program of Raff runs inside Nextcloud. It only reads:

```sh
# Nextcloud. For All-in-One, write nextcloud-aio-nextcloud instead of nextcloud
docker compose run --rm -T raff raff migrate script | docker exec -i -u www-data nextcloud php > known.json

# From linuxserver.io
docker compose run --rm -T raff raff migrate script | docker exec -i -u abc -w /app/www/public nextcloud php > known.json

# Without Docker, with the folder where occ is
docker compose run --rm -T raff raff migrate script | (cd /var/www/nextcloud && sudo -u www-data php) > known.json
```

**OpenCloud.** It tells an admin. This makes a password in OpenCloud that works for one hour, and changes nothing else:

```sh
cloud=https://cloud.example.com
password=$(docker exec opencloud opencloud auth-app create --user-name=admin --expiration=1h | sed -n 's/.*token: *//p')
curl -fsS -u "admin:$password" "$cloud/graph/v1.0/users" > known.json
curl -fsS -u "admin:$password" "$cloud/graph/v1.0/groups?\$expand=members" >> known.json
```

## 3. Look first

With `--dry-run` nothing happens. Raff only says what would come, what cannot come, and why. Check two things: does everybody become the right person (`ida, now ida@example.com`), and is there enough room? The dry run does not look at the room, and a few stars and tags less may come than it says. Write `opencloud` instead of `nextcloud` if you come from there:

```sh
docker compose run --rm --volume "$old:/old:ro" --volume ./known.json:/known.json:ro raff \
  raff migrate nextcloud /old /known.json --with accounts,groups,shared-drives,shares,links --dry-run
```

The files always come. You choose the rest with `--with`:

| Part | What comes |
| --- | --- |
| `accounts` | An account for everybody who has none in Raff yet |
| `groups` | Groups with the people in them. A group with the same name in Raff is used |
| `shared-drives` | Team folders of Nextcloud and spaces of OpenCloud, with who may open them. If nobody manages one, the first admin of Raff does |
| `shares` | What people shared with each other and with groups |
| `links` | Public links, with their passwords and end dates. [Old links go on working](#old-links) |
| `versions` | Older versions of files. Most people do not need them, and they can take a lot of room. From OpenCloud, they do not come for files that are open to somebody who could not see older versions there. Raff keeps them for 30 days from now on, or as long as `RAFF__STORAGE__KEEP_DELETED_DAYS` says |
| `starred` | Favourites |
| `tags` | Tags. In Raff only you see your tags, so they go to the owner of the file |
| `all` | All of these |

More to choose:

- `--only ida` takes only the files of this person, or of the shared drive with this name. You can write it more than once. Good for a first try.
- `--person ida=ida@example.com` says who somebody is in Raff. You can write it more than once.

`raff migrate nextcloud --help` explains all of this too.

## 4. Move

The same command without `--dry-run`. At the end it says what did not come, and it has a link for each new person. Keep this text to yourself: whoever has a link can open that account. If an AI runs the command, it reads the links too. Each link works once, for 7 days. Later, make a new one under Admin, People.

If you will use both for some time, move only `accounts` and the files now, and everything else on the last day. Raff never takes away what it has: if somebody stops sharing something in the old cloud after this step, it stays shared in Raff.

Have a look around in Raff. You can use both for some days. Delete `known.json` now, because the scrambled passwords of public links are in it. You write a new one on the last day.

## 5. The last day

Run everything once more. Only what is new comes, so it is fast.

- If a file was changed in both, the later change counts. If that is the one from the old cloud, the one from Raff becomes an older version.
- What somebody deleted, moved or renamed in the old cloud since then also stays in Raff as it was. Rights and links that got stricter there do not get stricter in Raff. The command names them if they are still there. It cannot know about those that are gone.
- What somebody deleted, moved or renamed in Raff comes again if it is still in the old cloud. That is also true for shares. So leave out the parts of `--with` that people have already changed in Raff.

1. Write `known.json` again, like in step 2. Do it before you stop the old cloud.
2. Stop the old cloud, so nobody saves anything there any more. OpenCloud: stop its container. Nextcloud: `docker exec -u www-data nextcloud php occ maintenance:mode --on`, with the same user and folder as in step 2.
3. Let Raff read the new files: the `setfacl` from step 1.
4. Move, like in step 4, and delete `known.json`.
5. Keep the old cloud for some weeks. Then you can delete it.

## Old links

A public link of the old cloud looks like `https://cloud.example.com/s/Ab3dE…`. Raff understands these too. So send people from the old address to Raff, and old links still open, with the same password. With Caddy:

```
cloud.example.com {
  redir https://files.example.com{uri}
}
```

If your links have [an address of their own](install.md#share-with-people-outside), use that one here.

## What is different in Raff

Nobody can do more in Raff than before. If Raff does not have the same right, people get less, and the command names each one:

- Somebody could change files but not delete them: now they can only look.
- A link through which others could change or upload something: now they can look and download. A link only for uploading does not come.
- Shares for people that end on a day, or that forbid downloading, do not come.
- A file with several links keeps the newest one.
- Shares and links that do not open in the old cloud any more do not come, for example because whoever made them is switched off.
- Somebody is switched off in the old cloud, but has an account in Raff: they get their own files, and nothing of others.
- Guests of Nextcloud get no account. Send them a link instead.
- Parts of a team folder are closed for some people (advanced permissions): only who manages it can open it in Raff, until you share it yourself. Shares and links of folders with closed parts do not come.
- Rules of other apps, such as File access control, do not count in Raff.
- Shares with other servers, with teams of Nextcloud and in Talk do not come.

A group or a shared drive that is in Raff already is used, and the command names everybody who can open more because of that. A folder that is in Raff already is used too. So if it is shared, others also see what was in it before. If two groups or two shared drives of the old cloud have the same name, none of them comes until you rename one.

What is in the bin stays behind, and so do external storages of Nextcloud, comments, limits for how much somebody may store, and everything that is not a file, such as calendars, contacts and passwords of people.

## If it does not work

- **Permission denied:** run the `setfacl` from step 1 once more. New files of the old cloud need it too.
- **`setfacl` says "Operation not supported":** the disk has no such rights. If `zfs get acltype` says `off` for it, `sudo zfs set acltype=posixacl` with the name of the dataset switches them on. If it says `nfsv4`, as on many a NAS, leave that as it is, and let the user of Raff read the folder on the page for rights of your NAS. On a network drive, run `setfacl` on the computer that has the disk.
- **Nextcloud encrypts its files:** make a backup, then decrypt them there with `occ encryption:decrypt-all`.
- **The files are in S3 or another object storage**, or OpenCloud uses `decomposed` instead of `posix` for its files: then `raff migrate` cannot read them. Copy the files of each person with [rclone](files.md#from-anything-else).
- **It stopped in the middle:** run it again. It goes on where it was, and says the links for new people at the end.

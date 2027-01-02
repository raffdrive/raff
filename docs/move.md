# Move from Nextcloud or OpenCloud

One command copies everyone's files at once and keeps their modification dates. You can also include accounts, shares, public links, older versions, and more. Your old cloud is not modified and stays usable during the move.

**Let an AI do it.** Give this prompt to an AI that can run commands on the server (such as Claude Code):

> Move my Nextcloud to Raff. Follow https://github.com/raffdrive/raff/blob/main/docs/move.md, steps 1 to 4. Ask me what to copy besides the files. Show me everything `--dry-run` prints, especially anyone who would gain wider access, and wait for my confirmation before copying anything. Do step 5 only when I say so. Never modify or delete files in the old cloud, and never use `chmod`, `chown`, or `:Z` on them.

## Who gets which files

Raff matches users by email. Everyone needs an account in Raff first:

- **Let Raff create accounts:** add `accounts` to `--with` (step 3). Raff prints an invitation link for each new user to set a password or use [SSO](login.md#log-in-with-your-sso).
- **Users sign in with SSO first:** with `RAFF__SSO__NEW_PEOPLE=true`, signing in once creates their account with no invitation needed.

Users without a Raff account are skipped and listed in the output.

If someone's email differs in Raff (or is missing in the old cloud), map their old login name to their Raff email with `--person ida=ida@example.com` (repeatable).

## 1. Get ready

- [Install Raff](install.md) and create your account. If Raff will have its own URL, set that up first so invitation links use it.
- Ensure you have enough free disk space for a full copy.
- Raff needs local access to the old cloud's data folder (easiest on the same machine). Find its host path using your container name:

```sh
docker inspect -f '{{ range .Mounts }}{{ .Destination }}  is  {{ .Source }}{{ println }}{{ end }}' nextcloud
```

| Old cloud | Data folder |
| --- | --- |
| Nextcloud | `/var/www/html/data` (if only `/var/www/html` is listed, append `/data` to the host path) |
| Nextcloud All-in-One | `/mnt/ncdata` in container `nextcloud-aio-nextcloud` |
| Nextcloud (linuxserver.io) | `/data` |
| Nextcloud (without Docker) | Check `datadirectory` in `config/config.php` |
| OpenCloud | `/var/lib/opencloud` |

- Grant Raff's user read-only access:

```sh
old=/path/to/the/data/folder
sudo setfacl -R -m u:65532:rX "$old"   # or your RAFF_USER if you changed it
```

Do not use `chmod`, `chown`, or Docker's `:Z` option on this folder. They can stop the old cloud from starting.

## 2. Export users and shares

Users and shares are not in the file folder. Run this from your Raff directory while the old cloud is running to create `known.json`.

**Nextcloud.** Pipes a read-only Raff script into Nextcloud:

```sh
# Standard Docker (for All-in-One, use nextcloud-aio-nextcloud instead of nextcloud)
docker compose run --rm -T raff raff migrate script | docker exec -i -u www-data nextcloud php > known.json

# linuxserver.io
docker compose run --rm -T raff raff migrate script | docker exec -i -u abc -w /app/www/public nextcloud php > known.json

# Without Docker (use the folder containing occ)
docker compose run --rm -T raff raff migrate script | (cd /var/www/nextcloud && sudo -u www-data php) > known.json
```

**OpenCloud.** Creates a 1-hour app password to read users and groups, changing nothing else. Replace both `admin` if your admin has another name:

```sh
cloud=https://cloud.example.com
password=$(docker exec opencloud opencloud auth-app create --user-name=admin --expiration=1h | sed -n 's/.*token: *//p')
curl -fsS -u "admin:$password" "$cloud/graph/v1.0/users" > known.json
curl -fsS -u "admin:$password" "$cloud/graph/v1.0/groups?\$expand=members" >> known.json
```

## 3. Run a dry run

`--dry-run` changes nothing. It lists what would be copied, what would be skipped, and why. Verify user mappings (`ida, now ida@example.com`) and free disk space (the dry run does not check free space). Use `opencloud` instead of `nextcloud` for OpenCloud:

```sh
docker compose run --rm --volume "$old:/old:ro" --volume ./known.json:/known.json:ro raff \
  raff migrate nextcloud /old /known.json --with accounts,groups,shared-drives,shares,links --dry-run
```

Files are always copied. Choose what else to include with `--with`:

| Option | What it copies |
| --- | --- |
| `accounts` | Accounts for users who do not have one in Raff yet |
| `groups` | Groups and members (reuses Raff groups with the same name) |
| `shared-drives` | Nextcloud team folders and OpenCloud spaces with permissions. Any drive without a manager gets Raff's first admin as "Can manage" |
| `shares` | User and group shares |
| `links` | Public links with passwords and expiry dates ([old links keep working](#old-links)) |
| `versions` | Older versions of files (usually unneeded and large). On OpenCloud, skipped for files shared with someone who could not view older versions there. Kept 30 days from migration, or per `RAFF__STORAGE__KEEP_DELETED_DAYS` |
| `starred` | Starred items (favourites) |
| `tags` | File tags. Tags are private in Raff, so they go to the file owner |
| `all` | Everything above |

Use `--only ida` to copy only one user's files or one shared drive (repeatable; useful for a test run). Run `raff migrate nextcloud --help` for all options.

## 4. Run the migration

Run the same command without `--dry-run`. Raff lists skipped items and prints an invitation link for each new user.

Keep this output private: anyone with an invitation link can claim that account (including an AI running the command). Each invitation works once for 7 days; create new ones under **Admin > People**.

If running both clouds for a while, copy only files and `accounts` now and the rest on the last day. Raff never removes data, so revoking a share in the old cloud later leaves it shared in Raff.

Delete `known.json` now. It contains the password hashes of your public links, and you will export a fresh one in step 5.

## 5. Final switch

Run the migration one last time. Only new and changed data is copied, so it is fast.

- If a file changed in both clouds, the newer change wins. If the old cloud's version is newer, Raff's version is kept as an older version.
- Deletions, moves, and renames in the old cloud since step 4 do not apply in Raff. Tightened permissions and public links do not carry over either; the command flags those that still exist, but cannot detect removed ones, so remove those in Raff yourself.
- Files or shares deleted, moved, or renamed in Raff are copied again if still in the old cloud. Omit any `--with` options users have already changed in Raff.

1. Export `known.json` again (step 2) before stopping the old cloud.
2. Stop the old cloud so nobody saves changes there: stop the OpenCloud container, or put Nextcloud in maintenance mode with `docker exec -u www-data nextcloud php occ maintenance:mode --on` (using the same user and folder as in step 2).
3. Re-run `setfacl` from step 1 so Raff can read new files.
4. Run the migration command from step 4, then delete `known.json`.
5. Keep the old cloud for a few weeks before deleting it.

## Old links

Raff accepts old public link URLs like `https://cloud.example.com/s/Ab3dE…` with the same passwords. Redirect your old domain to Raff so existing links keep working. With Caddy:

```
cloud.example.com {
  redir https://files.example.com{uri}
}
```

If your public links use [a separate address](install.md#share-with-people-outside), redirect there instead.

## What is different in Raff

When a permission has no exact match in Raff, Raff grants less access (never more) and logs each case:

- Users who could edit files but not delete them get "Can view".
- Public links that allowed editing or uploading become view-and-download only. Upload-only links are skipped.
- Shares with people or groups that have an expiry date or block downloads are skipped.
- If a file has multiple public links, only the newest one is copied.
- Shares and public links that no longer work in the old cloud (for example, created by a disabled account) are skipped.
- If an account is disabled in the old cloud but exists in Raff, only their own files are copied, with no shares from others.
- Nextcloud guests do not get accounts. Send them a public link instead.
- If a team folder has subfolders restricted with advanced permissions, only users with "Can manage" can open it in Raff until you share it yourself. Shares and public links inside or above a restricted folder are skipped.
- Access rules from other apps, such as File access control, do not apply in Raff.
- Shares with other servers, Nextcloud teams, and Talk are skipped.

Existing groups, shared drives, and folders in Raff are reused. The command lists anyone who gains wider access because of an existing group or shared drive. If an existing folder gets shared, its prior contents become visible too. If two groups or two shared drives in the old cloud have the same name, neither is copied until you rename one.

**Not copied:** items in the bin, Nextcloud external storages, comments, storage quotas, user passwords, and non-file data such as calendars and contacts.

## Troubleshooting

- **Permission denied:** run `setfacl` from step 1 again. New files in the old cloud need it too.
- **`setfacl` says "Operation not supported":** POSIX ACLs are not enabled on that filesystem. On ZFS, check `zfs get acltype`: if it is `off`, enable them with `sudo zfs set acltype=posixacl` and the dataset name. If it is `nfsv4` (common on NAS systems), leave it as is and grant Raff's user read access in your NAS permissions settings. On a network drive, run `setfacl` on the machine hosting the disk.
- **Nextcloud encrypts its files:** make a backup first, then decrypt them with `occ encryption:decrypt-all`.
- **Files are in S3 or another object storage, or OpenCloud uses `decomposed` instead of `posix`:** `raff migrate` cannot read them. Copy each user's files with [rclone](files.md#from-anything-else).
- **It stopped partway through:** run it again. It picks up where it left off and prints the invitation links for new accounts at the end.

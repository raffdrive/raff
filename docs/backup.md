# Backup

Use any tool you like. Everything is in [your own folder](install.md#your-own-folder). You can leave out `cache`, because Raff makes that again in a short time. Only the database needs a program that can copy it while it runs. With [restic](https://restic.net), every night:

```sh
#!/bin/sh -e
cd /path/to/raff   # where compose.yaml is
docker compose exec -T postgres pg_dump -U raff -Fc raff > /srv/raff/database.new
mv /srv/raff/database.new /srv/raff/database.dump
restic backup /srv/raff --exclude /srv/raff/cache
```

Raff can stay on, and people can go on working. Two things count:

- First the database, then the files. Raff never changes a file on the disk, and deletes it a week after nobody needs it. So everything that is in the database is also in the copy, if that is done within a week.
- A copy of the folder `RAFF_DATABASE` is no backup.

And back: put the folder where it was, or anywhere else, with `compose.yaml` and `.env` as before and an empty database: an empty `RAFF_DATABASE`, or without the old Docker volume. Do not start Raff before these lines. If the second one shows an error, nothing was restored:

```sh
docker compose up --wait postgres
docker compose exec -T postgres pg_restore -U raff -d raff -1 < /srv/raff/database.dump
docker compose up --wait
docker compose exec raff raff check   # reads every file again
```

Raff builds the search and the small pictures again, about a thousand files a minute. What took longer, like reading scans and learning what files are about, is in the database. `raff check` also names files that came after the backup. You can delete them, nobody can open them any more.

`raff check` can also run at any other time. Raff also does it automatically once a month, and writes into its log if a file is damaged. Such a file comes back from a backup: copy it to where it was. Uploading the same file again works too.

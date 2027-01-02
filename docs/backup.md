# Backup

Use any tool you like. Everything is in [your own folder](install.md#your-own-folder). You can skip `cache`, as Raff rebuilds it quickly. Only the database needs a live dump. With [restic](https://restic.net), every night:

```sh
#!/bin/sh -e
cd /path/to/raff   # where compose.yaml is
docker compose exec -T postgres pg_dump -U raff -Fc raff > /srv/raff/database.new
mv /srv/raff/database.new /srv/raff/database.dump
restic backup /srv/raff --exclude /srv/raff/cache
```

Raff can stay running during backups. Two rules:

- First the database, then the files. Raff never changes a file on the disk, and deletes it a week after nobody needs it. So everything that is in the database is also in the copy, if that is done within a week.
- A copy of the folder `RAFF_DATABASE` is no backup.

To restore: place your data folder with `compose.yaml`, `.env`, and an empty database (an empty `RAFF_DATABASE`, or no old Docker volume). Do not start Raff first. If the second command fails, nothing was restored:

```sh
docker compose up --wait postgres
docker compose exec -T postgres pg_restore -U raff -d raff -1 < /srv/raff/database.dump
docker compose up --wait
docker compose exec raff raff check   # reads every file again
```

Raff rebuilds thumbnails and the search index at about 1,000 files a minute (scan text and search-by-meaning data stay in the database). `raff check` also lists files added after the backup; you can delete them.

`raff check` can also run at any other time. Raff also does it automatically once a month, and writes into its log if a file is damaged. Restore a damaged file from backup, or upload the same file again.

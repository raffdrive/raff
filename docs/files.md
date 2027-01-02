# Move your files in and out

## Move to Raff

### From Nextcloud or OpenCloud

One command copies everyone's files, plus shares, public links and older versions if you want: [Move from Nextcloud or OpenCloud](move.md).

### From a folder

`raff import` copies a folder into one person's drive, keeping modification dates and leaving the source untouched. Create their account first, then run this from Raff's folder:

```sh
docker compose run --rm --volume /path/to/the/folder:/import:ro raff raff import /import ida@example.com
```

- You can run it again: only new and changed files are copied.
- Files edited in Raff since then are not overwritten. Files moved, renamed or deleted in Raff are copied again.
- "Permission denied"? Raff reads as user 65532 (or `RAFF_USER`). Grant read access with `sudo setfacl -R -m u:65532:rX /path/to/the/folder`

### From anything else

Use any WebDAV client over the [network drive](#network-drive). In [rclone](https://rclone.org/webdav/), choose WebDAV with vendor `owncloud` to keep modification dates. `My files` is your drive, with shared drives alongside it:

```sh
rclone copy old-cloud: "raff:My files" --progress
```

## Network drive

Create a password for a computer or app under **Settings > Network drive**. Any WebDAV client works: Windows, macOS and Linux file managers, LibreOffice, rclone, and mobile apps. The URL is your Raff address plus `/dav`.

- The password grants access to your files only, not your settings. Each connection is listed under Devices, where you can remove it.
- Deleted files go to the bin, and saving over a file creates a new version.
- Files open in LibreOffice or Word are locked for everyone else, including in shared folders. In the browser, Raff still saves edits as a new version.
- Windows needs [https](install.md#with-https), and only opens files up to 50 MB by default. Its registry value `FileSizeLimitInBytes` under `WebClient\Parameters` raises that.

## Export your files

On disk, Raff packs small files together. This writes everything as standard files and folders, one folder per person and shared drive:

```sh
mkdir export
docker compose run --rm --user "$(id -u)" --volume ./export:/export raff raff export /export
```

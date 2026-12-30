# Move your files in and out

How to move from another program, how to open Raff like a drive on your computer, and how to leave again.

## Move to Raff

`raff import` copies a folder with everything in it, and the dates stay. It changes nothing in the old place. First give the person an account, because the files come into their drive.

**From Nextcloud**, on the same computer. It keeps the files of a person in `data/<name>/files`, and Nextcloud All-in-One directly in `<name>/files`. If it runs in Docker, this shows where on the disk that is:

```sh
docker volume ls | grep nextcloud
docker volume inspect -f '{{ .Mountpoint }}' nextcloud_aio_nextcloud_data   # the name from the line before
```

Then, in the folder of Raff:

```sh
docker compose run --rm --volume /path/to/data/ida/files:/import:ro raff raff import /import ida@example.com
```

**From OpenCloud** it is the same. The files of a person are in `storage/users/users/<id>`.

**From anything else**, or from another computer: any program that can copy to a [network drive](#network-drive). With [rclone](https://rclone.org/webdav/), choose WebDAV and the vendor `owncloud` for Raff, so the dates stay. `My files` is your own drive, and the shared drives are beside it:

```sh
rclone copy nextcloud: "raff:My files" --progress
```

- You can do it again as often as you like, also while people work: only what is new comes. So first take everything, try Raff for some days, and then take the rest.
- With `raff import`, a file that was changed in Raff meanwhile stays as it is. One that you moved, renamed or deleted in Raff is copied again.
- "Permission denied"? Raff reads as the user 65532, or as `RAFF_USER`. This lets it read a folder, and changes nothing else: `sudo setfacl -R -m u:65532:rX /path/to/the/folder`
- Files that Nextcloud encrypted on the server have to be decrypted there first.
- Older versions, shares, links and what is in the bin stay behind.

## Network drive

Settings, "Network drive" makes a password for one computer or program, and says where to enter it. Any program that speaks WebDAV can use it: the file managers of Windows, Mac and Linux, LibreOffice, rclone, and many apps for phones. The address is that of your Raff with `/dav` at the end.

- Whoever has the password sees the same files as you, and nothing else: no settings, no other people. Every program is a line under Devices. Remove it there, and it is out.
- What is deleted goes into the bin, and a file that is saved again gets a newer version.
- A file that is open in LibreOffice or Word is locked for everybody else, also when they came to it through a shared folder. In the browser, Raff still saves it, as a newer version.
- Windows needs [https](install.md#with-https), and only opens files up to 50 MB by default. Its registry value `FileSizeLimitInBytes` under `WebClient\Parameters` raises that.

## Take everything out

On the disk, small files are packed together. This writes everything as normal files and folders, one folder for every person and every shared drive:

```sh
mkdir export
docker compose run --rm --user "$(id -u)" --volume ./export:/export raff raff export /export
```

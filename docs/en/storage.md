# Storage

The location is where players and the Minecraft server download the modpack and new versions of the updater from. This page is the reference for all the ways to do it. If you just want to get going, use the [server admin guide](server-admin.md). All of this is an alpha. Your own server hasn't been tried with a real domain on the internet yet.

The app is only available in German for now, so this page shows the German labels with a translation.

## The options compared

This is what the addresses look like:

- GitHub release: `release:owner/repo`
- Own server: `https://pack.example.de`
- Webspace: `https://example.de/pack`
- GitHub branch: `github:owner/repo`

| | GitHub release | Own server | Webspace with folder / SFTP | GitHub branch |
|---|---|---|---|---|
| You need | GitHub account | server with a domain and https | webspace with https | GitHub account and token |
| Publishing | release on GitHub | app or command | app or command, then upload yourself | app or command |
| Admin signature | no | yes | yes | yes |
| Largest file | GitHub's limit | 512 MB | 512 MB | 95 MB |
| New version visible | immediately | immediately | after uploading | after up to 5 minutes |

The modpack is publicly readable in every case. In the app, under “Speicherort” (Location), you choose between “GitHub”, “Eigener Server” (own server) and “Ordner / SFTP” (folder / SFTP).

## GitHub release

The admin attaches an `.mrpack` file to a release, and the newest one counts, including alphas and betas. All the steps are in the [guide](server-admin.md). There is **no signature** from the admin: the modpack is protected by the GitHub account and checksums. The changelog comes from the release text.

## Own server

The web server can be completely separate from the Minecraft server, just like GitHub is: webspace, a NAS or a small VPS. Requirements:

- **https with a valid certificate**, for example from Let's Encrypt. The updater won't accept an address without https.
- **Reachable from outside**, for all players and for the Minecraft server.
- If your tunnel only passes on the Minecraft port, downloads need a second way.

Every version is signed with the admin's key. So whoever takes over the web server can't distribute their own mods.

### Option 1: psychose serve

`psychose serve` accepts publications directly. It only listens on `127.0.0.1:8787`, so put a web server with https in front of it. The examples are for Linux, and the `psychose` program comes from the server package.

**1. Get your public key.** It's the part after the `#` in the long invite from the app (with several admins, all of them, separated by commas). Without the app, `psychose keygen` shows it. It isn't secret.

**2. Create a token.** It permits uploading and needs at least 24 characters. It goes into a file that only `root` can read, not onto the command line, where others can see it.

```bash
sudo install -m 755 psychose /usr/local/bin/psychose
sudo useradd --system --create-home --home-dir /srv/psychose psychose
sudo sh -c 'umask 077; echo "PSYCHOSE_TOKEN=$(openssl rand -hex 32)" > /etc/psychose.env'
sudo cat /etc/psychose.env
```

Enter the value after the `=` in “Zugangstoken” (access token) in the app.

**3. Run it as a service.** File `/etc/systemd/system/psychose.service`:

```ini
[Unit]
Description=Psychose Updater pack server
After=network-online.target
Wants=network-online.target

[Service]
User=psychose
EnvironmentFile=/etc/psychose.env
ExecStart=/usr/local/bin/psychose serve --dir /srv/psychose --key PUBLIC_KEY
Restart=on-failure

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable --now psychose
```

**4. Put https in front.** With Caddy this is enough, and Caddy gets the certificate itself:

```
pack.example.de {
    reverse_proxy 127.0.0.1:8787
}
```

With nginx you have to raise `client_max_body_size`, or uploading fails with error 413. Get the certificates with certbot, for example.

```nginx
server {
    listen 443 ssl;
    server_name pack.example.de;
    ssl_certificate     /etc/letsencrypt/live/pack.example.de/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/pack.example.de/privkey.pem;

    client_max_body_size 512m;

    location / {
        proxy_pass http://127.0.0.1:8787;
        proxy_request_buffering off;
        proxy_read_timeout 600s;
    }
}
```

**5. In the app**, choose “Eigener Server” under “Speicherort”, enter “Adresse” (Address) and “Zugangstoken”, save and click “Verbindung testen” (Test connection).

**New version of `psychose serve`:** The service doesn't update itself. Replace `/usr/local/bin/psychose` with the new file and restart it with `sudo systemctl restart psychose`. The app from 0.2.0 on needs at least 0.2.0 there too.

### Option 2: webspace with folder / SFTP

No program runs on the server here. It only serves files. In the app you choose “Ordner / SFTP”, enter “Öffentliche Adresse” (public address), pick a folder on your PC with “Ordner wählen” (choose folder), publish and upload the contents with SFTP, FTP or rsync. If the folder already is the web folder, there's nothing to upload.

- **Order:** first the folders (`packs`, `app`, `versions`, `files`), **at the very end** `latest.json`, `app.json` and `server-app.json`. Otherwise apps look for files that aren't there yet.
- **Keep the folder.** The next comparison and the changelog build on it.
- **Fixed paths.** `https://your-address/latest.json` has to return exactly that file. So share links from Nextcloud, Dropbox or Google Drive **don't** work, unless the files are available there under fixed paths like that.

The three `.json` files shouldn't be cached, or players see new versions late. Here are some examples, set up the certificate as above.

**nginx:**

```nginx
server {
    listen 443 ssl;
    server_name pack.example.de;
    ssl_certificate     /etc/letsencrypt/live/pack.example.de/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/pack.example.de/privkey.pem;
    root /var/www/psychose;

    location ~ ^/(latest|app|server-app)\.json$ {
        add_header Cache-Control "no-cache";
    }
}
```

**Apache**, needs the `headers` module. On webspace, put the `<FilesMatch>` part into a `.htaccess` in the pack folder:

```apache
<VirtualHost *:443>
    ServerName pack.example.de
    DocumentRoot /var/www/psychose
    SSLEngine on
    SSLCertificateFile    /etc/letsencrypt/live/pack.example.de/fullchain.pem
    SSLCertificateKeyFile /etc/letsencrypt/live/pack.example.de/privkey.pem

    <FilesMatch "^(latest|app|server-app)\.json$">
        Header set Cache-Control "no-cache"
    </FilesMatch>
</VirtualHost>
```

**Caddy:**

```
pack.example.de {
    root * /var/www/psychose
    @index path /latest.json /app.json /server-app.json
    header @index Cache-Control no-cache
    file_server
}
```

### File layout

```
latest.json                          newest version of the modpack, signed
packs/<number>-<random>/<name>.mrpack
versions/… and files/…               when publishing from an instance
app.json                             app packages, signed
server-app.json                      server program, signed
app/<version>-<random>/<file>
```

## GitHub branch

Signed versions can also live in a branch of a public repo. The repo may be empty. Under GitHub, Settings, Developer settings you need a fine-grained token: only this repo, permission “Contents: Read and write”. The address is `github:owner/repo`. GitHub caches files for up to 5 minutes.

## Key and signature

The app creates the admin key when you first set your code. Without the app:

```bash
psychose keygen
```

This asks for a code (at least 8 characters) and creates `admin.key.json`. The public key it shows goes after the `#` of the invite. The file stays secret, doesn't belong on the web server and needs a backup: without it nobody can publish updates that the players accept.

## Commands instead of the app

The `psychose` program is in the server package (to build it yourself: `cargo build --release` in the `core` folder, Rust 1.89 or later). It asks for your code or reads it from `PSYCHOSE_CODE`. To upload to a server it needs `PSYCHOSE_TOKEN`. This way the token doesn't end up in your shell history:

```bash
read -rs PSYCHOSE_TOKEN && export PSYCHOSE_TOKEN
```

**Publish an `.mrpack`.** The version is in the modpack, `--version` overrides it. You don't need a rules file.

```bash
psychose publish --mrpack pack.mrpack --to https://pack.example.de --key admin.key.json --notes "Short text"
```

**Write into a folder** and upload it yourself:

```bash
psychose publish --mrpack pack.mrpack --to https://example.de/pack --folder ./pack --version 4.3
```

**Publish from an instance.** Copy `core/pack-regeln.beispiel.toml` to `pack-regeln.toml` and adjust it first.

```bash
psychose publish --source /path/to/instance --to https://pack.example.de --version 4.2
```

Use exactly one of `--mrpack` and `--source`.

**Copy the app and server program.** This copies the newest version from the updater's releases on GitHub, checks the checksums, signs and uploads. With `--folder` everything goes into the folder.

```bash
psychose mirror --to https://pack.example.de --key admin.key.json
```

With several admins the command needs the `pack-regeln.toml` with their keys (`--rules`), otherwise it won't recognise their signature.

**Start the server** (see above):

```bash
psychose serve --dir /srv/psychose --key PUBLIC_KEY
```

## Switching locations

Switching from GitHub to your own server and back works the same way:

1. First everyone needs an app version that knows the new location. It arrives by itself from the updater's releases. The server updates its program when it restarts.
2. Publish something new at the **new** location. An old version still lying there isn't enough.
3. Send the new invite from the app to all players. They enter it under “Einstellungen” (Settings), using “Ändern” (Change) next to the modpack.
4. Put the new invite into the Minecraft server's start script too.

## Limits

- Most mods still come from Modrinth, the modpack only lists the links. The Minecraft server and the players have to be able to reach Modrinth.
- `http://` without the s isn't allowed, except on your own computer.
- A file can be at most 512 MB on your own server and 95 MB in a GitHub branch.

## Players

In the app, players paste the invite on first start. The admin copies it under “Speicherort”. It looks like this: `https://pack.example.de#PUBLIC_KEY`. Without the app, use commands:

```bash
psychose setup --launcher prism --einladung 'INVITE'
```

`psychose launchers` shows which launchers were found. To take over an existing instance, use `--dir /path/to/game/folder` instead of `--launcher`. After that these are enough:

| Command | What it does |
|---|---|
| `psychose update` | update all set up launchers |
| `psychose move --from prism --to modrinth` | switch launchers, the old instance stays |
| `psychose rollback --dir …` | go back one version |
| `psychose drop --launcher prism` | no more updates, nothing is deleted |

Keybinds, graphics, worlds, your own mods and configs you changed yourself are kept by all of these.

## Minecraft server

Best put in the start script before the actual start:

```bash
psychose update --side server --dir /path/to/server --einladung 'INVITE'
```

The command also puts the mod `psychose-server.jar` on the server. It tells the apps the server's version over the Minecraft port. NeoForge isn't installed for you, the command only names the version needed.

**Note when something doesn't match.** If a mod that both client and server need differs for a player, the updater names it and says who is behind. Client-only and server-only mods, optional mods and configs don't count. Nothing is blocked, and single player always works. If the server doesn't report anything, it compares with the newest published version.

## Server address and restarts

With an `.mrpack` (GitHub release or own server), the address comes from the server list in the modpack. Restart times, a different address, categories and optional mods can go into `config/psychose-regeln.toml` in the modpack, modelled on `core/pack-regeln.beispiel.toml`. You don't need `name`, `minecraft` or `neoforge` there. When publishing from an instance, these settings live in the app under “Speicherort” or in `pack-regeln.toml`:

```toml
[server]
address = "mc.example.de:25565"
name = "Psychose"
restarts = ["04:00", "16:00"]
zone = "Europe/Berlin"
```

**The address is publicly readable in the pack.** For a server at home that's your own internet connection, so it's best to turn on the whitelist. SRV records aren't resolved for the status, so include the port in that case. Your server still does the restart itself, the app only shows the times.

## Problem reports, feedback and app versions

Reports arrive at the server over the Minecraft port, see the [server admin guide](server-admin.md#3-minecraft-server). At most 200 are kept, 512 KB each. Only the admin can read them, in the app under “Berichte” (Reports). Texts are limited to 2000 characters, and control characters are removed before sending and again on the admin's side.

With `psychose serve` you can also have reports sent there. Enter the address and token in the app under “Eigener Server für Berichte” (own server for reports). If the app can't use either way, the player gets a file to pass on.

The app and the server program look for new versions in the updater's releases and at your own location. The newer one wins, and on a tie your own server. Under “App für die Spieler” (app for the players), “Von GitHub übernehmen” (copy from GitHub) brings the newest versions to your server, and “Dateien wählen” (choose files) distributes your own packages. With a GitHub repo this needs a fine-grained token with “Contents: Read and write”.

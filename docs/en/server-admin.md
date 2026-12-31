# Server admin guide

The Psychose Updater keeps the modpack up to date for all players and on the server. You export the modpack and publish it on GitHub or on your own server, and the program does the rest. This is an **alpha for testing**. The one-time setup takes about 20 minutes, a bit longer with your own server.

The app is only available in German for now, so this guide shows the German labels with a translation.

You need:

- the app: `…-setup.exe` (Windows) or `….AppImage` (Linux)
- the server program: `psychose-server-linux-x64.tar.gz` or `psychose-server-windows-x64.zip`
- a GitHub account **or** a web server with https
- a launcher that can export `.mrpack` files, such as Prism or the Modrinth App

**Before you start:** Test on a copy of your server folder, not on the real server. The updater doesn't back up the world.

## 1. Choose a location and export the modpack

The location is where players and the Minecraft server download the modpack from. You have two equal options:

| | A: GitHub | B: Own server |
|---|---|---|
| You need | a GitHub account | a web server with https and a domain |
| New version | create a release with the `.mrpack` | pick the `.mrpack` in the app |
| Signature | none, protected by your GitHub account | every version is signed with your admin key |

You prepare the modpack the same way for both:

1. Add the server to the server list in your instance. All players get this address. If there's only one server in the list, that's the one. Otherwise the top one counts. If it doesn't run on port 25565, include the port.
2. Export the instance as a **Modrinth pack (`.mrpack`)**. Tick `mods`, `config`, `servers.dat` and anything else that belongs to the modpack, such as `kubejs`.

Anyone can read everything in the modpack, including configs and the server address. **Check your configs for passwords and tokens first. Nothing here does that for you.**

### Option A: GitHub

1. Create a new **public** repo on GitHub, for example `psychose-pack`.
2. In the repo, go to “Releases” and “Create a new release”. Enter the version as the tag (for example `v4.0-alpha`), attach the `.mrpack` file, describe the changes and publish.

### Option B: Own server

The web server can be a completely separate one, such as webspace, a NAS or a small VPS. It does **not** have to be the Minecraft server. What matters:

- It's reachable **from outside** over https, because all players and the Minecraft server download from it.
- If your tunnel only passes on the Minecraft port, downloads need a second way, such as another port forwarding rule or webspace somewhere else.

There are two ways to fill it:

- **“Eigener Server” (own server):** `psychose serve` runs there behind Caddy or nginx. The app uploads directly.
- **“Ordner / SFTP” (folder / SFTP):** Ordinary webspace is enough. The app writes into a folder on your PC and you upload it yourself.

[Storage](storage.md) explains how to set up both, with complete examples. Publishing happens in step 2.

## 2. Set up the app as admin

1. Open the app, press **Ctrl+Shift+A** and choose a code with at least 8 characters.
2. Under “Speicherort” (Location), pick your option:
   - **A, “GitHub”:** Enter your repo in “Adresse” (Address), for example `yourname/psychose-pack`, and save. You don't need a GitHub token.
   - **B, “Eigener Server”:** Enter something like `https://pack.example.de` in “Adresse” and your server's token in “Zugangstoken” (access token), then save.
   - **B, “Ordner / SFTP”:** Enter the https address in “Öffentliche Adresse” (public address), use “Ordner wählen” (choose folder) to pick the folder the app should write to, and save.
3. “Eigener Server” only: `psychose serve` needs your public key. It's the part after the `#` in the long invite. Start the server with it, then click “Verbindung testen” (Test connection) in the app (save first).
4. B only: Under “Veröffentlichen” (Publish), stay on “.mrpack-Datei” (.mrpack file), pick your file with “.mrpack-Datei wählen” (choose .mrpack file), check the version and changes and click “Veröffentlichen”. With “Ordner / SFTP”, upload the contents of the folder afterwards, `latest.json` last.
5. Copy the **long invite** and send it to the players. They paste it into the app once.
6. Back up the key file (at the very bottom under “Speicherort”). Without it and your code, you can't read feedback any more or publish anything new on your own server.

**Short invite code (later):** “Erzeugen” (Generate) creates a short code and the encrypted file `psychose-config.txt`. The code only works in apps that know this file. Send it to whoever builds the app and it will be built into the next version. To try it out, you can also put the file next to the program.

## 3. Minecraft server

1. Unpack the package, for example next to the server folder. NeoForge has to be installed already. The program only tells you which version you need.
2. Copy the “Befehl für den Minecraft-Server” (command for the Minecraft server) from the app and adjust the path. It goes into your start script, before the actual start:

```bash
./psychose update --side server --dir /path/to/server --einladung 'INVITE' || echo "Update not possible, starting the old version"
```

3. Start the server. The log should say: “Feedback und Fehlerberichte kommen auf dem Minecraft-Port an” (feedback and problem reports arrive on the Minecraft port).

The command first updates itself if there's a new version of the program. It looks on GitHub and on your own server, and the newer one wins. It only replaces itself if the checksum matches and the new version starts, otherwise the old one keeps running. You can turn this off with `--no-self-update`. After that it downloads the server mods and adds a small mod called `psychose-server.jar`. This mod receives feedback and tells the apps which version the server is on. All of that uses the normal Minecraft port, so your tunnel **doesn't need any extra rules** for it. The Minecraft server itself does have to be able to reach the location (GitHub or your server) and Modrinth.

## 4. Please test

| No. | What | What should happen |
|---|---|---|
| 1 | Paste the invite into the app and pick a launcher | The modpack is installed and the server is in the server list |
| 2 | Overview in the app (“Übersicht”) | The server is online and shows the player count |
| 3 | Play from the launcher and join the server | Works without any extra steps |
| 4 | “Einstellungen” (Settings), “Feedback geben” (Give feedback) | “Feedback gesendet” (Feedback sent), **through the tunnel too** |
| 5 | Admin area, “Berichte” (Reports) | The message is there and readable |
| 6 | Change a keybind and a config, then publish a new version | The app updates by itself and your changes stay |
| 7 | Restart the server | It downloads the same version |
| 8 | Add your own client mod, then update | The mod stays |
| 9 | Publish a new version without restarting the server | The app points out the different versions, the game still starts |

**What to report:** the number, what happened, Windows or Linux, and which launcher. For problems in the app, use “Fehler melden” (Report a problem) or send the file it offers. For the server, send the output of the command and `logs/latest.log`.

These have never been tried, so they're the most interesting: the app on Windows, real launchers, the real GitHub, your own web server on the internet and your real tunnel.

## 5. Release a new version

First export as `.mrpack` like in step 1. Then:

- **A, GitHub:** Create a release with the `.mrpack` file, done. The **newest** release with such a file always counts, including alphas and betas. Drafts don't count.
- **B, own server:** In the app, pick the new `.mrpack` file under “Veröffentlichen” (Publish) and publish. The version comes from the modpack. If it's empty or already taken, the app suggests the next one. With “Ordner / SFTP”, upload again afterwards.

The apps check every 30 minutes and before every game start, the server checks on every restart.

- **Something's broken?** On GitHub, delete the release and the previous one counts again. On your own server, publish the older `.mrpack` file again under a **new** version number.
- **Removed mods** also disappear for players and on the server. Make a backup before removing world generation mods.
- **Client only or server only:** The program works this out by itself for mods from Modrinth.
- **Finer settings** like restart times, categories or optional mods are optional and go into `config/psychose-regeln.toml`. There's an example in the server package.

On your own server, the app can also publish “Aus einer Instanz” (from an instance) instead of an `.mrpack`.

## New versions of the updater

These arrive by themselves. The app and the server program look at the updater's releases on GitHub and at your own server. The newer version wins. If one of the two can't be reached, the other is enough. The app checks every 30 minutes and installs once its window is closed. With the `.deb`, you click “Jetzt installieren” (Install now) and enter your password. The server checks on every restart.

If your own server should offer these versions too, go to “Speicherort”, “App für die Spieler” (app for the players) and click “Von GitHub übernehmen” (copy from GitHub). This copies the newest app and server program, signed with your key. Click it again after a new version of the updater. To distribute your own packages, use “Dateien wählen” (choose files).

## Security

- **Mods are programs.** No updater can reliably tell whether a mod is malicious. Only use mods from sources you trust. The app shows which mods aren't published on Modrinth.
- These are rejected: programs and scripts such as `.exe`, `.bat` or `.sh`, mods from sources other than Modrinth, CurseForge, GitHub and GitLab, unknown mod files with hidden programs, tampered downloads and server files such as `server.properties`. Worlds, keybinds and `options.txt` in the modpack are skipped.
- **With GitHub:** Whoever can write to the pack repo can send mods to everyone. Turn on two-factor authentication and don't give anyone access they don't need.
- **With your own server:** Every version is signed with your admin key. So someone who breaks into the web server can't distribute their own mods, at worst they can stop updates. The key file and your code do **not** belong on the web server. Keep a backup somewhere safe. The modpack is still readable by anyone who knows the address.
- What goes for the pack repo also goes for the updater's repo: the app and the server program update themselves from there.
- The invite code is the same for everyone and can be passed on. It only hides where the modpack is. Use the whitelist to keep individual people out. You should have it on anyway.
- Feedback is limited to 2000 characters and only ever shown as text. It's encrypted for you, so not even the server can read it. The server accepts at most 40 messages an hour and keeps 200, so delete the ones you're done with.

## If something goes wrong

| Message | Cause |
|---|---|
| “Es gibt noch kein Release mit einer .mrpack-Datei” (no release with an .mrpack file yet) | The release is a draft, or the file is missing |
| “… antwortet mit Fehler 404” or “… gibt es nicht (404)” (not found) | GitHub: the pack repo is private or misspelled. Own server: wrong address or nothing published yet |
| “… antwortet mit Fehler 403” (error 403) or 429 | GitHub allows 60 requests an hour per internet connection. It works again later, and you can still play |
| “… ist nicht erreichbar” (can't be reached) | The server is off, not opened to the outside, or the certificate is wrong |
| “Nur https-Adressen sind erlaubt” (only https addresses) | The address starts with `http://` |
| “Der Server lehnt den Zugang ab” (the server rejects the access) | “Zugangstoken” in the app isn't the token of `psychose serve` |
| “… hochladen: Fehler 413” (upload error 413) | nginx only allows small files, set `client_max_body_size 512m` |
| “… kommt nicht von Modrinth, CurseForge, GitHub oder GitLab” (doesn't come from one of these sites) | Put the mod file itself into the modpack when exporting |
| “Der Server kennt deinen Admin-Schlüssel nicht” (the server doesn't know your admin key) | The start command has an old invite, or the server hasn't been restarted since |
| Feedback is only offered as a file | The server is off, `psychose-server.jar` is missing, or the tunnel includes a proxy such as Velocity or BungeeCord. A plain TCP tunnel is fine |
| The server is shown as “nicht erreichbar” (not reachable) | The port is missing from the address. The app doesn't resolve SRV records |

## More options

Setting up a web server, switching between GitHub and your own server, commands instead of the app: see [Storage](storage.md).

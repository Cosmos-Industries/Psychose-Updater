# Server admin guide

The Psychose Updater keeps the modpack up to date for all players and on the server. You export the modpack and upload it to GitHub as a release, and the program does the rest. This is an **alpha for testing**. The one-time setup takes about 20 minutes.

The app is only available in German for now, so this guide shows the German labels with a translation.

You need:

- the app: `…-setup.exe` (Windows) or `….AppImage` (Linux)
- the server program: `psychose-server-linux-x64.tar.gz` or `psychose-server-windows-x64.zip`
- a GitHub account
- a launcher that can export `.mrpack` files, such as Prism or the Modrinth App

**Before you start:** Test on a copy of your server folder, not on the real server. The updater doesn't back up the world.

## 1. Put the modpack on GitHub

1. Create a new **public** repo on GitHub, for example `psychose-pack`.
2. Add the server to the server list in your instance. All players get this address. If there's only one server in the list, that's the one. Otherwise the top one counts. If it doesn't run on port 25565, include the port.
3. Export the instance as a **Modrinth pack (`.mrpack`)**. Tick `mods`, `config`, `servers.dat` and anything else that belongs to the modpack, such as `kubejs`.
4. In the repo, go to “Releases” and “Create a new release”. Enter the version as the tag (for example `v4.0-alpha`), attach the `.mrpack` file, describe the changes and publish.

Anyone can read everything in the modpack, including configs and the server address. **Check your configs for passwords and tokens first. Nothing here does that for you.**

## 2. Set up the app as admin

1. Open the app, press **Ctrl+Shift+A** and choose a code with at least 8 characters.
2. Under “Speicherort” (Location), enter your repo in “Adresse” (Address), for example `yourname/psychose-pack`, and save. You don't need a GitHub token.
3. Copy the **long invite** and send it to the players. They paste it into the app once.
4. Back up the key file (at the very bottom of the page). Without it and your code, you can't read feedback any more.

**Short invite code (later):** “Erzeugen” (Generate) creates a short code and the encrypted file `psychose-config.txt`. The code only works in apps that know this file. Send it to whoever builds the app and it will be built into the next version. To try it out, you can also put the file next to the program.

## 3. Minecraft server

1. Unpack the package, for example next to the server folder. NeoForge has to be installed already. The program only tells you which version you need.
2. Copy the “Befehl für den Minecraft-Server” (command for the Minecraft server) from the app and adjust the path. It goes into your start script, before the actual start:

```bash
./psychose update --side server --dir /path/to/server --einladung 'INVITE' || echo "Update not possible, starting the old version"
```

3. Start the server. The log should say: “Feedback und Fehlerberichte kommen auf dem Minecraft-Port an” (feedback and problem reports arrive on the Minecraft port).

The command first updates itself if there's a new version of the program on GitHub. It only replaces itself if the checksum matches and the new version starts, otherwise the old one keeps running. You can turn this off with `--no-self-update`. After that it downloads the server mods and adds a small mod called `psychose-server.jar`. This mod receives feedback and tells the apps which version the server is on. All of that uses the normal Minecraft port, so your tunnel **doesn't need any extra rules**. The server itself does have to be able to reach GitHub and Modrinth.

## 4. Please test

| No. | What | What should happen |
|---|---|---|
| 1 | Paste the invite into the app and pick a launcher | The modpack is installed and the server is in the server list |
| 2 | Overview in the app (“Übersicht”) | The server is online and shows the player count |
| 3 | Play from the launcher and join the server | Works without any extra steps |
| 4 | “Einstellungen” (Settings), “Feedback geben” (Give feedback) | “Feedback gesendet” (Feedback sent), **through the tunnel too** |
| 5 | Admin area, “Berichte” (Reports) | The message is there and readable |
| 6 | Change a keybind and a config, then upload a new release | The app updates by itself and your changes stay |
| 7 | Restart the server | It downloads the same version |
| 8 | Add your own client mod, then update | The mod stays |
| 9 | Upload a new release without restarting the server | The app points out the different versions, the game still starts |

**What to report:** the number, what happened, Windows or Linux, and which launcher. For problems in the app, use “Fehler melden” (Report a problem) or send the file it offers. For the server, send the output of the command and `logs/latest.log`.

These have never been tried, so they're the most interesting: the app on Windows, real launchers and your real tunnel.

## 5. Release a new version

Export, create a release, done. The **newest** release with an `.mrpack` file always counts, including alphas and betas. Drafts don't count. The apps check every 30 minutes and before every game start, the server checks on every restart.

- **Something's broken?** Delete the release and the previous one counts again.
- **Removed mods** also disappear for players and on the server. Make a backup before removing world generation mods.
- **Client only or server only:** The program works this out by itself for mods from Modrinth.
- **Finer settings** like restart times, categories or optional mods are optional and go into `config/psychose-regeln.toml`. There's an example in the server package.

## New versions of the updater

These arrive by themselves as long as the updater's GitHub repo is public. The app checks every 30 minutes and installs once its window is closed. With the `.deb`, you click “Jetzt installieren” (Install now) and enter your password. The server checks on every restart.

## Security

- **Mods are programs.** No updater can reliably tell whether a mod is malicious. Only use mods from sources you trust. The app shows which mods aren't published on Modrinth.
- These are rejected: programs and scripts such as `.exe`, `.bat` or `.sh`, mods from sources other than Modrinth, CurseForge, GitHub and GitLab, unknown mod files with hidden programs, tampered downloads and server files such as `server.properties`. Worlds, keybinds and `options.txt` in the modpack are skipped.
- **Whoever can write to the pack repo can send mods to everyone.** Turn on two-factor authentication on GitHub and don't give anyone access they don't need.
- The same goes for the updater's repo: the app and the server program update themselves from there.
- The invite code is the same for everyone and can be passed on. It only hides where the modpack is. Use the whitelist to keep individual people out. You should have it on anyway.
- Feedback is limited to 2000 characters and only ever shown as text. It's encrypted for you, so not even the server can read it. The server accepts at most 40 messages an hour and keeps 200, so delete the ones you're done with.

## If something goes wrong

| Message | Cause |
|---|---|
| “Es gibt noch kein Release mit einer .mrpack-Datei” (no release with an .mrpack file yet) | The release is a draft, or the file is missing |
| “… antwortet mit Fehler 404” (responds with error 404) | The pack repo is private or misspelled |
| “… antwortet mit Fehler 403” or 429 | GitHub allows 60 requests an hour per internet connection. It works again later, and you can still play |
| “… kommt nicht von Modrinth, CurseForge, GitHub oder GitLab” (doesn't come from one of these sites) | Put the mod file itself into the modpack when exporting |
| “Der Server kennt deinen Admin-Schlüssel nicht” (the server doesn't know your admin key) | The start command has an old invite, or the server hasn't been restarted since |
| Feedback is only offered as a file | The server is off, `psychose-server.jar` is missing, or the tunnel includes a proxy such as Velocity or BungeeCord. A plain TCP tunnel is fine |
| The server is shown as “nicht erreichbar” (not reachable) | The port is missing from the address. The app doesn't resolve SRV records |

## More options

You can also upload the modpack from the app, use your own web server, post Discord messages and distribute your own app packages. See `docs/speicherort.md` in the updater's repo (in German).

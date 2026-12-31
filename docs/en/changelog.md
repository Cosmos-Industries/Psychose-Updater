# Changelog

All versions of the app and the server program, newest first.

## App 0.2.0

- **Your own server instead of GitHub:** The modpack can now live on any web server with https. It doesn't have to be the Minecraft server, simple web hosting is enough. GitHub still works as before.
- **Publish an `.mrpack` directly:** Pick the file in the admin area, write the changelog, done. Every version on your own server is signed.
- **New app versions from your own server too:** “Von GitHub übernehmen” (Copy from GitHub) puts them there. The apps check both places, and one of them being reachable is enough.
- “Verbindung testen” (Test connection) tells the admin whether the storage location can be reached from outside.
- Switching from GitHub to your own server and back now works. Before, the app thought the new version was outdated.

## Server 0.2.0

- **Gets the modpack and new program versions from your own server too**, no longer only from GitHub.
- New command `psychose publish --mrpack`: publishes an `.mrpack` file on your own server.
- New command `psychose mirror`: copies new versions of the app and the server program from GitHub to your own server.
- `psychose setup --einladung` works now. Before, the address from the invite got lost.
- **Important if you already use `psychose serve`:** put the new program there first, then publish with app 0.2.0. The old one rejects new versions.

## App 0.1.0

- First alpha: sets up the modpack in your launcher, keeps it up to date, shows the server status and sends feedback to the admin.

## Server 0.1.0

- First alpha: syncs the mods on the server and receives feedback on the Minecraft port.

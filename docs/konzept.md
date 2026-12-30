# Konzept: Psychose Updater

Stand: Planung. `ui/` ist ein klickbarer Prototyp mit Beispieldaten, es wird noch nichts installiert oder geladen.

## Ziel

Eine App für Windows und Linux (macOS ist nicht geplant), die das Modpack in den vorhandenen Launcher einrichtet und aktuell hält. Dieselbe App hat eine Admin-Ansicht, mit der ein neuer Stand veröffentlicht wird.

## Aufbau

| Teil | Aufgabe |
|---|---|
| packwiz-Format | Modliste, Versionen, Prüfsummen, Client/Server, optionale Mods |
| `psychose.toml` (eigene Zusatzdatei) | Kategorien, Changelog, Pack-Version, Signatur-Infos |
| Kern (Rust) | Launcher finden, vergleichen, laden, prüfen, zurückrollen |
| Oberfläche (Tauri 2) | Eine Codebasis für beide Systeme |
| Server-Befehl | Derselbe Kern ohne Oberfläche, läuft vor dem Serverstart |

packwiz liefert das Format, die App liest es selbst. Deshalb braucht es weder Prism noch den packwiz-installer beim Spieler. Das Pack bleibt mit packwiz-Werkzeugen lesbar.

## Spieler

1. App öffnen. Die Pack-Adresse ist eingebaut.
2. Launcher werden gefunden, der zuletzt benutzte ist vorausgewählt.
3. Ein Klick legt eine eigene Instanz an, installiert NeoForge und lädt die Mods.
4. Danach passiert alles von selbst: Updates werden im Hintergrund geladen und installiert, anschließend kommt eine Benachrichtigung mit Link zum Changelog.

### Automatische Updates

- Die App startet auf Wunsch mit dem Computer und prüft regelmäßig. Ist sie aus, wird beim Öffnen oder beim Spielstart aktualisiert.
- Läuft Minecraft, wird nur geladen. Installiert wird erst nach dem Spielende.
- Es wird nichts gefragt. Nur bei einem Problem, das der Spieler lösen muss (zum Beispiel kein Speicherplatz), sagt die Benachrichtigung, was zu tun ist. Die alte Version bleibt dann spielbar.
- Die Benachrichtigung lässt sich abschalten, der Changelog bleibt immer lesbar.

### Launcher

Recherche-Stand: 30. Dezember 2026. „Update beim Start“ heißt, dass der Launcher vor dem Spiel einen Befehl ausführen kann. „Offen“ heißt: in der Recherche nicht belegt, am echten Launcher prüfen.

| Stufe | Launcher | Einrichtung | Update beim Start |
|---|---|---|---|
| 1 | Prism Launcher | eigene Instanz oder `.mrpack` | ja |
| 1 | Modrinth App | `.mrpack` | ja (Launch Hooks) |
| 1 | CurseForge App | eigenes Profil im CurseForge-Format | offen |
| 1 | Minecraft Launcher | NeoForge-Installer plus eigenes Profil | offen |
| 2 | Dawn (früher Feather) | `.mrpack` | offen |
| 2 | NoRisk Client | `.mrpack` | offen |
| 3 | ATLauncher, GDLauncher, MultiMC | je Launcher prüfen | MultiMC ja, sonst offen |

- **Feather** wurde übernommen und verweist auf [Dawn](https://feathermc.com). Dawn unterstützt laut [eigener Seite](https://dawn.gg/minecraft-mod-launcher) NeoForge, der Dawn-Client selbst läuft in NeoForge-Profilen aber noch nicht mit. Linux ist dort experimentell. Alte Feather-Installationen werden erkannt und bekommen einen Hinweis.
- **NoRisk** unterstützt NeoForge-Profile und importiert `.mrpack`. Das Pack zuerst ohne die NoRisk-Mods einrichten, das vermeidet Konflikte.
- **Stufe 3** taucht in den meisten Launcher-Vergleichen 2026 auf. Belastbare Nutzerzahlen gibt es laut [Vergleich](https://sekin.in/best-minecraft-launchers-for-modding-in-2026-prism-modrinth-curseforge-and-more) nicht, deshalb am besten in der Gruppe fragen.
- **Nicht geplant:** Lunar und Badlion (für PvP, keine freien NeoForge-Packs), FTB App (nur eigene Packs), Technic (kaum noch genutzt), PolyMC, TLauncher.

Die App erzeugt aus der packwiz-Liste eine `.mrpack` für die Ersteinrichtung. Einen Import muss der Spieler je nach Launcher einmal bestätigen. Danach arbeitet der Updater direkt im Instanz-Ordner. Ohne Update beim Start prüft die App im Hintergrund oder über den Knopf „Spielen“.

### Mehrere Launcher und Umzug

- Bei der Einrichtung werden alle Launcher erkannt, der Spieler wählt einen oder mehrere. Einer ist der Standard für „Spielen“, weitere lassen sich später hinzufügen.
- Mods werden einmal in einen gemeinsamen Speicher geladen. Ein Update gilt für alle eingerichteten Launcher. Scheitert es in einem, bleibt dort die alte Version und die App zeigt es an.
- Welten und Einstellungen bleiben je Launcher getrennt. Ein automatischer Abgleich könnte Welten beschädigen.
- **Umzug:** Ziel wählen, dann Welten, Einstellungen, eigene Mods und Screenshots einzeln an- oder abwählen. Es wird nur kopiert, geprüft und erst dann umgestellt. Gleichnamige Welten werden nicht überschrieben, die alte Instanz wird nie automatisch gelöscht. Minecraft muss dafür geschlossen sein.
- Anmeldedaten werden nie kopiert. Der Spieler meldet sich im neuen Launcher selbst an.
- „Nicht mehr nutzen“ beendet nur die Updates, die Instanz bleibt liegen.

### Aussehen

Helligkeit (System, Hell, Dunkel) und Farbthema sind getrennt wählbar: Kupfer, Violett, Blau, Grün, Rot, Orange, Pink, Graphit. Ein Thema besteht nur aus Farbton und Farbstärke in `ui/data.js`. „Neu“, „Aktualisiert“ und „Entfernt“ behalten in jedem Thema ihre Farben.

### Regeln für Dateien

- Der Updater führt Buch, welche Dateien er installiert hat, und löscht nur diese.
- Eigene Mods, Welten, Screenshots und `options.txt` werden nicht angefasst.
- Vom Spieler geänderte Configs bleiben, außer der Admin markiert eine Datei als Pflicht.
- Downloads landen erst in einem Zwischenordner, werden geprüft und dann getauscht. Schlägt etwas fehl, bleibt die alte Version.
- Eigene Mods mit Inhalten (Blöcke, Items) können den Beitritt zum Server verhindern. Die App warnt bei doppelten Mod-IDs.

## Kategorien

- **Seite:** Client, Server, beide. Wird aus Modrinth vorgeschlagen, der Admin kann korrigieren.
- **Thema:** Performance, Technik, Welt, Abenteuer, Komfort, Bibliothek und eigene.
- Admin-Kategorien gelten für alle, Spieler können lokal eigene anlegen.

## Admin

### Versteckter Zugang

- In der normalen Oberfläche gibt es keinen Hinweis auf die Admin-Ansicht. Fünf Klicks auf die Versionszeile in den Einstellungen oder Strg+Umschalt+A öffnen die Code-Abfrage.
- **Der Code allein reicht nicht zum Veröffentlichen.** Er entsperrt nur den Admin-Schlüssel, der verschlüsselt auf dem Gerät des Admins liegt. Wer den Code errät, aber keinen Schlüssel hat, kann nichts verteilen.
- Kein Code und kein Schlüssel steht im Programm. Der Code 1234 gilt nur im Prototyp.
- Nach drei falschen Versuchen folgt eine Wartezeit. Schlüssel einzelner Admins lassen sich sperren.

### Ablauf

1. Die App findet die lokale Instanz mit dem Modpack und merkt sie sich als Quelle.
2. Sie vergleicht den Ordner mit der letzten Version: neu, aktualisiert, entfernt.
3. Jede Mod wird über ihre Prüfsumme bei Modrinth gesucht. Treffer werden nur verlinkt.
4. Der Changelog wird aus dem Vergleich vorbereitet, der Admin ergänzt Text.
5. Veröffentlichen lädt Modliste, Configs und eigene Dateien hoch und signiert den Stand.
6. Der Server holt sich beim nächsten Neustart seine Mods. Vorher wird ein Backup gemacht.

Die Spieler laden vom veröffentlichten Stand, nicht direkt vom PC des Admins. Der darf also aus sein.

## Offene Punkte

- **Speicherort:** Vorschlag ist ein öffentliches Repo mit GitHub Releases. Dieses Repo ist privat, Spieler könnten daraus nicht laden. Alternative ist ein eigener Webserver.
- **Mods außerhalb von Modrinth:** Die CurseForge-Schnittstelle braucht einen Schlüssel, der nicht in die Spieler-App gehört. Je Mod ist zu klären, ob sie verlinkt, mit Erlaubnis gehostet oder von Hand geladen wird.
- **Signierung der App:** Ohne Zertifikat warnt Windows beim ersten Öffnen (SmartScreen). Entweder ein Zertifikat kaufen oder den Spielern eine kurze Anleitung geben.
- **Signierung des Packs:** Jeder Admin braucht einen eigenen Schlüssel, damit ein übernommener Speicherort keine fremden Mods verteilen kann.

## Reihenfolge

1. Kern: packwiz lesen, vergleichen, laden, prüfen, zurückrollen. Mit Tests.
2. Einrichtung für die Launcher der Stufe 1 auf Windows und Linux.
3. Oberfläche an den Kern anschließen.
4. Admin: Vergleich, Changelog, Veröffentlichen, Server-Befehl.
5. Launcher der Stufen 2 und 3, Selbst-Update der App, Discord-Nachricht.

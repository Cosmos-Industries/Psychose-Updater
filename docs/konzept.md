# Konzept: Psychose Updater

Stand: `ui/` ist ein klickbarer Prototyp mit Beispieldaten. `core/` ist der echte Kern mit Befehlen für die Kommandozeile, mit Launcher-Erkennung, Einrichtung und Umzug, aber noch ohne Verbindung zur Oberfläche.

## Ziel

Eine App für Windows und Linux (macOS ist nicht geplant), die das Modpack in den vorhandenen Launcher einrichtet und aktuell hält. Dieselbe App hat eine Admin-Ansicht, mit der ein neuer Stand veröffentlicht wird.

## Aufbau

| Teil | Aufgabe |
|---|---|
| packwiz-Format | Modliste, Versionen, Prüfsummen, Client/Server, optionale Mods |
| `psychose.json` und `latest.json` (eigene Zusatzdateien) | Kategorien, Changelog, Pack-Version, Unterschrift |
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

Recherche-Stand: 30. Dezember 2026.

| Launcher | Einrichtung | Update vor dem Spielstart | Belegt durch |
|---|---|---|---|
| Prism Launcher | Instanz wird direkt angelegt | ja, wird eingetragen | Quellcode, Datei mit Qt gelesen |
| MultiMC | Instanz wird direkt angelegt | ja, wird eingetragen | gleiches Format wie Prism, ungeprüft |
| Minecraft Launcher | NeoForge und Profil werden angelegt | nein | echter NeoForge-Installer |
| Modrinth App | einmal `.mrpack` importieren | möglich, Spieler trägt den Befehl ein | Quellcode |
| NoRisk Client | einmal `.mrpack` importieren | möglich, Spieler trägt den Befehl ein | Quellcode |
| ATLauncher, GDLauncher | einmal `.mrpack` importieren | möglich, Spieler trägt den Befehl ein | Quellcode |
| CurseForge | einmal `.zip` importieren | nichts gefunden | [Hilfe des Herstellers](https://support.curseforge.com/support/solutions/articles/9000218572-minecraft-getting-started) |
| Dawn (früher Feather) | einmal `.mrpack` importieren | nichts gefunden | [Hilfe des Herstellers](https://dawn.gg/minecraft-modpacks), Ordner unter Windows unbekannt |

„Quellcode“ heißt: Ordner und Format dort nachgesehen, aber noch nicht im laufenden Launcher ausprobiert.

- **Feather** wurde übernommen und verweist auf [Dawn](https://feathermc.com). Dawn unterstützt laut [eigener Seite](https://dawn.gg/minecraft-mod-launcher) NeoForge, der Dawn-Client selbst läuft in NeoForge-Profilen aber noch nicht mit. Linux ist dort experimentell. Alte Feather-Installationen werden erkannt und bekommen einen Hinweis.
- **NoRisk** unterstützt NeoForge-Profile und importiert `.mrpack`. Das Pack zuerst ohne die NoRisk-Mods einrichten, das vermeidet Konflikte.
- **ATLauncher, GDLauncher und MultiMC** tauchen in den meisten Launcher-Vergleichen 2026 auf. Belastbare Nutzerzahlen gibt es laut [Vergleich](https://sekin.in/best-minecraft-launchers-for-modding-in-2026-prism-modrinth-curseforge-and-more) nicht, deshalb am besten in der Gruppe fragen.
- **Nicht geplant:** Lunar und Badlion (für PvP, keine freien NeoForge-Packs), FTB App (nur eigene Packs), Technic (kaum noch genutzt), PolyMC, TLauncher.

Die Import-Datei enthält nur die Minecraft- und NeoForge-Version. Der Updater erkennt die neue Instanz daran und lädt dann die Mods selbst. Wird ein Launcher nicht gefunden, lässt sich der Spielordner von Hand wählen. Ohne Update beim Start prüft die App im Hintergrund oder über den Knopf „Spielen“.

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
- **Tasten und Configs des Spielers bleiben immer erhalten**, beim Aktualisieren, Zurückrollen, Übernehmen und Umziehen. Hat der Spieler eine Config geändert, gewinnt seine Fassung. Vom Admin als Pflicht markierte Dateien gelten nur auf dem Server.
- Läuft Minecraft in dem Ordner, wird nichts verändert.
- Jeder Schritt wird als Text angezeigt, zum Beispiel „Lade Sodium, 12 von 48“.
- Beim Übernehmen einer alten Instanz wandern Mods, die es auch im Pack gibt, nach `.psychose/konflikte`.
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

- **Speicherort:** Beide Wege sind eingebaut, siehe [speicherort.md](speicherort.md). Offen ist nur, welchen ihr nutzt.
- **Mods außerhalb von Modrinth:** Die CurseForge-Schnittstelle braucht einen Schlüssel, der nicht in die Spieler-App gehört. Je Mod ist zu klären, ob sie verlinkt, mit Erlaubnis gehostet oder von Hand geladen wird.
- **Signierung der App:** Ohne Zertifikat warnt Windows beim ersten Öffnen (SmartScreen). Entweder ein Zertifikat kaufen oder den Spielern eine kurze Anleitung geben.

## Reihenfolge

1. Kern: packwiz lesen, vergleichen, laden, prüfen, zurückrollen, veröffentlichen, Server-Befehl. Mit Tests. **Fertig.**
2. Launcher erkennen, einrichten, umziehen. **Fertig, Test in echten Launchern steht aus.**
3. Oberfläche an den Kern anschließen.
4. Admin-Ansicht an Vergleich und Veröffentlichen anschließen.
5. Selbst-Update der App, Discord-Nachricht.

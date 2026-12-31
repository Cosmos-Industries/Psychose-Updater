# Konzept: Psychose Updater

Stand: Die App (`app/` und `ui/`) ist mit dem Kern (`core/`) verbunden. Unter Linux ist sie mit einem eigenen Pack-Server durchgespielt, die Tests des Kerns laufen auch unter Windows. Noch nicht ausprobiert: die App unter Windows, echte Launcher, das Laden von echtem GitHub, ein eigener Server mit echter Domain und ein echter Tunnel. Mit einem echten NeoForge-Server hinter einem nachgebauten Tunnel, der nur Minecraft durchlässt, laufen Einrichtung, Status und Feedback.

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

1. App öffnen und die Einladung des Admins einfügen. Mit eingebauter Config-Datei reicht ein kurzer Code. Ohne Einladung verrät die App nicht, wo das Modpack liegt.
2. Launcher werden gefunden. Bei genau einem geht es sofort los, bei mehreren fragt die App.
3. Sie legt eine eigene Instanz an, installiert NeoForge, lädt das Modpack von GitHub oder vom eigenen Server des Admins und die Mods meist von Modrinth, und trägt den Server in die Serverliste ein.
4. Danach passiert alles von selbst: Updates werden im Hintergrund geladen und installiert, anschließend kommt eine Benachrichtigung mit Link zum Changelog.

### Automatische Updates

- Die App startet auf Wunsch mit dem Computer und prüft regelmäßig. Ist sie aus, wird beim Öffnen oder beim Spielstart aktualisiert.
- Läuft Minecraft, wartet das Update bis nach dem Spielende. Vorher wird nichts geladen und nichts geändert.
- **Passt es zum Server?** Weicht eine Mod ab, die auch der Server braucht, kommt vor dem Spiel ein Hinweis mit den Namen. Das Spiel startet trotzdem.
- **Alles ist nachlesbar.** Eine Statuszeile zeigt immer, was gerade passiert, wann zuletzt geprüft wurde und wann wieder. Der „Verlauf“ listet jede Änderung an Dateien und Launchern.
- Es wird nichts gefragt. Nur bei einem Problem, das der Spieler lösen muss (zum Beispiel kein Speicherplatz), sagt die Benachrichtigung, was zu tun ist. Die alte Version bleibt dann spielbar.
- Die Benachrichtigung lässt sich abschalten, der Changelog bleibt immer lesbar.

### Start zusammen mit Minecraft

In jedem Launcher startet die **Starthilfe** den Updater, eine kleine Datei im Mods-Ordner (`core/helfer/`). NeoForge ruft sie auf, bevor es die Mods einliest. Neue Mods gelten deshalb noch im selben Start. Nur nach einer neuen NeoForge-Version muss Minecraft einmal neu gestartet werden.

Minecraft wartet solange und hat noch keine Welt und keine Mod geladen. Hält Windows trotzdem schon eine Datei offen, schließt sich Minecraft, und das Update läuft danach weiter. Läuft das Spiel bereits, wird nie etwas geändert.

Danach beendet sich der Updater. Nur wer „Im Hintergrund aktuell halten“ eingeschaltet lässt, behält die App im Infobereich.

### Wenn etwas nicht klappt

- Der Updater sucht die Ursache selbst: Netz, Speicherplatz, gesperrte Dateien, beschädigte Dateien, Absturzberichte und Ladefehler von Minecraft. Er sagt, was los ist, und bietet wenn möglich eine Lösung an, zum Beispiel eine eigene Mod ausschalten.
- Mit „Fehler melden“ geht ein Bericht mit Log an den Admin. Der Spieler sieht den Text vorher. Zugangsdaten, Benutzername und IP-Adressen werden entfernt. Von selbst wird nichts gesendet.
- Stürzt der Updater selbst ab, gilt dasselbe beim nächsten Start.

### Feedback

Unter Einstellungen kann jeder Spieler einen Wunsch, ein Lob oder ein Problem schicken, mit einer Kategorie: Server, Modpack, Updater, Launcher oder Sonstiges. Technische Angaben gehen nur bei „Problem“ mit, das Minecraft-Log nur auf Wunsch. Der Text ist vorher zu sehen. Der Admin filtert die Nachrichten unter „Berichte“ nach Kategorie.

Der Weg zum Admin führt über den Minecraft-Port. Die App beginnt wie eine Statusabfrage, die Mod `psychose-server.jar` erkennt die Nachricht und legt sie ab. Alles andere reicht sie unverändert an Minecraft weiter. So braucht der Tunnel keinen weiteren Port. Weil dieser Weg kein https hat, verschlüsselt die App jeden Bericht für den Admin.

### Neue Versionen der App

App und Server-Programm suchen sie an zwei Stellen: in den Releases dieses Repos, geprüft mit der Prüfsumme von GitHub (dafür muss es öffentlich sein), und neben dem Modpack am Speicherort, unterschrieben mit dem Schlüssel des Admins. Die neuere Version gewinnt, bei Gleichstand der eigene Server. Ist eine Stelle nicht erreichbar, reicht die andere. Der Admin kopiert die Versionen von GitHub dorthin oder verteilt eigene Pakete. Die App lädt neue Versionen im Hintergrund und installiert sie, sobald das Fenster zu ist, oder sofort auf Knopfdruck. Klappt das einmal nicht, versucht sie es nur noch auf Wunsch. Beim deb-Paket klickt der Spieler auf „Jetzt installieren“, weil Linux nach dem Passwort fragt. Das Server-Programm erneuert sich vor dem Abgleich der Mods.

### Server

- Die Übersicht zeigt, ob der Server online ist, wer spielt und wann er das nächste Mal neu startet. Der Status kommt direkt vom Server, wie in der Serverliste.
- Die Adresse steht in der Serverliste des Modpacks, tägliche Neustarts in den Regeln. Beides kommt mit der nächsten Version zu allen.
- Ändert sich die Adresse, wird der Eintrag ersetzt. Löscht ihn ein Spieler, bleibt er gelöscht.

### Launcher

Recherche-Stand: 30. Dezember 2026.

| Launcher | Einrichtung | Update vor dem Spielstart | Belegt durch |
|---|---|---|---|
| Prism Launcher | Instanz wird direkt angelegt | ja, Starthilfe | Quellcode, Datei mit Qt gelesen |
| MultiMC | Instanz wird direkt angelegt | ja, Starthilfe | gleiches Format wie Prism, ungeprüft |
| Minecraft Launcher | NeoForge und Profil werden angelegt | ja, Starthilfe | echter NeoForge-Installer |
| Modrinth App | einmal `.mrpack` importieren | ja, Starthilfe | Quellcode |
| NoRisk Client | einmal `.mrpack` importieren | ja, Starthilfe | Quellcode |
| ATLauncher, GDLauncher | einmal `.mrpack` importieren | ja, Starthilfe | Quellcode |
| CurseForge | einmal `.zip` importieren | ja, Starthilfe | [Hilfe des Herstellers](https://support.curseforge.com/support/solutions/articles/9000218572-minecraft-getting-started) |
| Dawn (früher Feather) | einmal `.mrpack` importieren | ja, Starthilfe | [Hilfe des Herstellers](https://dawn.gg/minecraft-modpacks), Ordner unter Windows unbekannt |

Die Starthilfe ist mit echtem NeoForge 21.1.200 geprüft, aber in keinem dieser Launcher. „Quellcode“ heißt: Ordner und Format dort nachgesehen, aber noch nicht im laufenden Launcher ausprobiert.

- **Feather** wurde übernommen und verweist auf [Dawn](https://feathermc.com). Dawn unterstützt laut [eigener Seite](https://dawn.gg/minecraft-mod-launcher) NeoForge, der Dawn-Client selbst läuft in NeoForge-Profilen aber noch nicht mit. Linux ist dort experimentell. Alte Feather-Installationen werden erkannt und bekommen einen Hinweis.
- **NoRisk** unterstützt NeoForge-Profile und importiert `.mrpack`. Das Pack zuerst ohne die NoRisk-Mods einrichten, das vermeidet Konflikte.
- **ATLauncher, GDLauncher und MultiMC** tauchen in den meisten Launcher-Vergleichen 2026 auf. Belastbare Nutzerzahlen gibt es laut [Vergleich](https://sekin.in/best-minecraft-launchers-for-modding-in-2026-prism-modrinth-curseforge-and-more) nicht, deshalb am besten in der Gruppe fragen.
- **Nicht geplant:** Lunar und Badlion (für PvP, keine freien NeoForge-Packs), FTB App (nur eigene Packs), Technic (kaum noch genutzt), PolyMC, TLauncher.

Die Import-Datei enthält nur die Minecraft- und NeoForge-Version. Der Updater erkennt die neue Instanz daran und lädt dann die Mods selbst. Wird ein Launcher nicht gefunden, lässt sich der Spielordner von Hand wählen.

### Mehrere Launcher und Umzug

- Bei der Einrichtung werden alle Launcher erkannt, der Spieler wählt einen oder mehrere. Einer ist der Standard für „Spielen“, weitere lassen sich später hinzufügen.
- Mods werden einmal in einen gemeinsamen Speicher geladen. Ein Update gilt für alle eingerichteten Launcher. Scheitert es in einem, bleibt dort die alte Version und die App zeigt es an.
- Welten und Einstellungen bleiben je Launcher getrennt. Ein automatischer Abgleich könnte Welten beschädigen.
- **Umzug:** Ziel wählen, dann Welten, Einstellungen, eigene Mods und Screenshots einzeln an- oder abwählen. Es wird nur kopiert, geprüft und erst dann umgestellt. Gleichnamige Welten werden nicht überschrieben, die alte Instanz wird nie automatisch gelöscht. Minecraft muss dafür geschlossen sein.
- Anmeldedaten werden nie kopiert. Der Spieler meldet sich im neuen Launcher selbst an.
- „Nicht mehr nutzen“ beendet nur die Updates, die Instanz bleibt liegen.

### Aussehen

Helligkeit (System, Hell, Dunkel) und Farbthema sind getrennt wählbar: Kupfer, Violett, Blau, Grün, Rot, Orange, Pink, Graphit. Ein Thema besteht nur aus Farbton und Farbstärke in `ui/app.js`. „Neu“, „Aktualisiert“ und „Entfernt“ behalten in jedem Thema ihre Farben.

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
- Kein Code und kein Schlüssel steht im Programm. Der Code 1234 gilt nur in der Vorschau im Browser.
- Nach drei falschen Versuchen folgt eine Wartezeit. Welche Schlüssel gelten, steht in der Einladung. Aus der Ferne sperren lässt sich ein Schlüssel nicht: Wird einer gestohlen, brauchen alle Spieler und der Server eine neue Einladung.

### Ablauf

Der Speicherort ist GitHub oder ein eigener Webserver, beide sind gleichwertig. Wie man sie einrichtet, steht in [speicherort.md](speicherort.md).

**Release auf GitHub.** Der Admin exportiert das Modpack als `.mrpack` und hängt es an ein Release. Das neueste gilt. Wird es gelöscht, gilt wieder das davor. Eine Unterschrift gibt es dabei nicht, der Schutz ist das GitHub-Konto.

**Eigener Server.** Ein beliebiger Webserver mit https, der nicht der Minecraft-Server sein muss. Der Admin wählt die `.mrpack` in der App, sie wird unterschrieben und hochgeladen (`psychose serve`) oder in einen Ordner für SFTP geschrieben.

**Oder aus einer Instanz**, mit Vergleich und Unterschrift:

1. Die App findet die lokale Instanz mit dem Modpack und merkt sie sich als Quelle.
2. Sie vergleicht den Ordner mit der letzten Version: neu, aktualisiert, entfernt.
3. Jede Mod wird über ihre Prüfsumme bei Modrinth gesucht. Treffer werden nur verlinkt.
4. Der Changelog wird aus dem Vergleich vorbereitet, der Admin ergänzt Text.
5. Veröffentlichen lädt Modliste, Configs und eigene Dateien hoch und signiert den Stand.
6. Der Server holt sich beim nächsten Neustart seine Mods. Ersetzte Mods und Configs hebt der Updater für ein Zurückrollen auf. Die Welt sichert er nicht.

Die Spieler laden vom veröffentlichten Stand, nicht direkt vom PC des Admins. Der darf also aus sein.

### Schutz vor schädlichen Inhalten

| Was von außen kommt | Schutz |
|---|---|
| Modpack | Nur bekannte Quellen, Prüfsummen, keine Programme oder Skripte, keine Pfade außerhalb des Ordners, Größengrenze |
| Mods | Nicht bei Modrinth veröffentlichte sind gekennzeichnet, beigelegte dürfen keine Programme enthalten |
| Feedback und Berichte | Längengrenzen in Oberfläche und Kern, Steuerzeichen entfernt, Anzeige nur als Text, verschlüsselt, Mengengrenze auf dem Server |
| Antworten des Minecraft-Servers | Größe und Textlänge begrenzt |

Eine schädliche Mod sicher erkennen kann das nicht. Mods sind Programme mit vollem Zugriff, entscheidend ist die Quelle.

## Offene Punkte

- **Speicherort:** GitHub oder eigener Server, siehe [speicherort.md](speicherort.md). Ein GitHub-Repo für das Pack oder ein Webserver muss noch eingerichtet werden.
- **Mods außerhalb von Modrinth:** Die CurseForge-Schnittstelle braucht einen Schlüssel, der nicht in die Spieler-App gehört. Je Mod ist zu klären, ob sie verlinkt, mit Erlaubnis gehostet oder von Hand geladen wird.
- **Signierung der App:** Ohne Zertifikat warnt Windows beim ersten Öffnen (SmartScreen). Entweder ein Zertifikat kaufen oder den Spielern eine kurze Anleitung geben.

## Reihenfolge

1. Kern: packwiz lesen, vergleichen, laden, prüfen, zurückrollen, veröffentlichen, Server-Befehl. Mit Tests. **Fertig.**
2. Launcher erkennen, einrichten, umziehen. **Fertig, Test in echten Launchern steht aus.**
3. Oberfläche und Admin-Ansicht an den Kern anschließen. **Fertig, Test unter Windows steht aus.**
4. Fehler erklären und an den Admin melden. **Fertig.**
5. Selbst-Update der App, Discord-Nachricht, Feedback. **Fertig, Selbst-Update unter Windows ungetestet.**

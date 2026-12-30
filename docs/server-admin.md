# Anleitung für den Server-Admin

Der Psychose Updater hält das Modpack bei allen Spielern und auf dem Server aktuell. Du exportierst das Modpack und lädst es auf GitHub als Release hoch, den Rest macht das Programm. Das hier ist eine **Alpha zum Testen**. Die Einrichtung dauert einmalig etwa 20 Minuten.

Du brauchst:

- die App `…-setup.exe` (Windows) oder `….AppImage` (Linux)
- das Programm für den Server: `psychose-server-linux-x64.tar.gz` oder `psychose-server-windows-x64.zip`
- ein GitHub-Konto
- einen Launcher, der `.mrpack` exportiert, zum Beispiel Prism oder die Modrinth App

**Vorher:** Teste auf einer Kopie des Serverordners, nicht auf dem echten Server. Der Updater sichert die Welt nicht.

## 1. Modpack auf GitHub legen

1. Auf GitHub ein neues, **öffentliches** Repo anlegen, zum Beispiel `psychose-pack`.
2. In der Instanz den Server in die Serverliste eintragen. Diese Adresse bekommen alle Spieler. Steht dort nur ein Server, ist es der richtige, sonst zählt der oberste. Läuft er nicht auf Port 25565, gehört der Port dazu.
3. Instanz als **Modrinth-Pack (`.mrpack`)** exportieren. Anhaken: `mods`, `config`, `servers.dat` und was sonst zum Modpack gehört, zum Beispiel `kubejs`.
4. Im Repo auf „Releases“, „Create a new release“: Version als Tag eintragen (zum Beispiel `v4.0-alpha`), die `.mrpack`-Datei anhängen, im Text die Änderungen beschreiben, veröffentlichen.

Alles im Modpack ist für jeden lesbar, auch Configs und die Serveradresse. **Sieh die Configs vorher auf Passwörter und Tokens durch, das prüft hier niemand für dich.**

## 2. App als Admin einrichten

1. App öffnen, **Strg+Umschalt+A** drücken und einen Code mit mindestens 8 Zeichen festlegen.
2. Unter „Speicherort“ bei „Adresse“ dein Repo eintragen, zum Beispiel `deinname/psychose-pack`, und speichern. Ein GitHub-Token ist nicht nötig.
3. Die **lange Einladung** kopieren und an die Spieler schicken. Sie fügen sie einmal in die App ein.
4. Die Schlüsseldatei sichern (ganz unten auf der Seite). Ohne sie und deinen Code kannst du Feedback nicht mehr lesen.

**Kurzer Einladungscode (später):** „Erzeugen“ macht einen kurzen Code und die verschlüsselte Datei `psychose-config.txt`. Der Code funktioniert nur in Apps, die diese Datei kennen. Schick die Datei an die Person, die die App baut, dann ist sie in der nächsten Version fest eingebaut. Zum Ausprobieren kannst du sie auch neben das Programm legen.

## 3. Minecraft-Server

1. Paket entpacken, zum Beispiel neben den Serverordner. NeoForge muss schon installiert sein, das Programm nennt nur die nötige Version.
2. Den „Befehl für den Minecraft-Server“ aus der App kopieren und den Pfad anpassen. Er gehört ins Startskript, vor den eigentlichen Start:

```bash
./psychose update --side server --dir /pfad/zum/server --einladung 'EINLADUNG' || echo "Update nicht möglich, starte mit der alten Version"
```

3. Server starten. Im Log steht: „Feedback und Fehlerberichte kommen auf dem Minecraft-Port an“.

Der Befehl erneuert zuerst sich selbst, wenn es auf GitHub eine neue Version des Programms gibt. Er tauscht sich nur aus, wenn Prüfsumme und Start klappen, sonst läuft die alte Version weiter. Abschalten geht mit `--no-self-update`. Danach holt er die Mods für den Server und legt die kleine Mod `psychose-server.jar` dazu. Sie nimmt Feedback an und nennt den Apps die Version des Servers. Das läuft über den normalen Minecraft-Port. Der Tunnel braucht **keine weitere Freigabe**. Der Server selbst muss aber GitHub und Modrinth erreichen können.

## 4. Bitte testen

| Nr. | Was | So sollte es sein |
|---|---|---|
| 1 | Einladung in der App einfügen, Launcher wählen | Modpack wird installiert, der Server steht in der Serverliste |
| 2 | Übersicht in der App | Server ist online, mit Spielerzahl |
| 3 | Aus dem Launcher spielen und auf den Server gehen | Klappt ohne weitere Handgriffe |
| 4 | Einstellungen, „Feedback geben“ | „Feedback gesendet“, **auch über den Tunnel** |
| 5 | Admin-Bereich, „Berichte“ | Die Nachricht ist da und lesbar |
| 6 | Taste und eine Config ändern, dann ein neues Release hochladen | Die App aktualisiert von selbst, deine Änderungen bleiben |
| 7 | Server neu starten | Er holt sich dieselbe Version |
| 8 | Eigene Client-Mod hinzufügen, dann Update | Die Mod bleibt |
| 9 | Neues Release hochladen, aber den Server noch nicht neu starten | Die App weist auf unterschiedliche Versionen hin, das Spiel startet trotzdem |

**Zurückmelden:** Nummer, was passiert ist, Windows oder Linux, welcher Launcher. Bei Fehlern in der App „Fehler melden“ benutzen oder die angebotene Datei schicken, beim Server die Ausgabe des Befehls und `logs/latest.log`.

Noch nie ausprobiert und deshalb besonders interessant: die App unter Windows, echte Launcher und euer echter Tunnel.

## 5. Neue Version herausgeben

Exportieren, Release anlegen, fertig. Es zählt immer das **neueste** Release mit einer `.mrpack`-Datei, auch Alpha und Beta. Entwürfe zählen nicht. Die Apps prüfen alle 30 Minuten und vor jedem Spielstart, der Server bei jedem Neustart.

- **Etwas ist kaputt?** Das Release löschen, dann gilt wieder das vorherige.
- **Entfernte Mods** verschwinden auch bei Spielern und Server. Bei Mods für die Weltgenerierung vorher ein Backup machen.
- **Nur Client oder nur Server:** Bei Mods von Modrinth erkennt das Programm es selbst.
- **Feineres** wie Neustartzeiten, Kategorien oder optionale Mods steht freiwillig in `config/psychose-regeln.toml`, siehe Beispiel im Server-Paket.

## Neue Versionen des Updaters

Kommen von selbst, solange das GitHub-Repo des Updaters öffentlich ist. Die App prüft alle 30 Minuten und installiert, sobald das Fenster zu ist. Beim `.deb` klickt man auf „Jetzt installieren“ und gibt das Passwort ein. Der Server prüft bei jedem Neustart.

## Sicherheit

- **Mods sind Programme.** Kein Updater erkennt sicher, ob eine Mod schädlich ist. Nimm nur Mods aus Quellen, denen du vertraust. Die App zeigt an, welche Mods nicht bei Modrinth veröffentlicht sind.
- Abgelehnt werden: Programme und Skripte wie `.exe`, `.bat` oder `.sh`, Mods aus anderen Quellen als Modrinth, CurseForge, GitHub und GitLab, unbekannte Mod-Dateien mit versteckten Programmen, veränderte Downloads und Dateien des Servers wie `server.properties`. Welten, Tasten und `options.txt` im Modpack werden übergangen.
- **Wer ins Pack-Repo schreiben darf, verteilt Mods an alle.** Schalte bei GitHub die Zwei-Faktor-Anmeldung ein und gib niemandem unnötig Zugriff.
- Dasselbe gilt für das Repo des Updaters: Von dort erneuern sich App und Server-Programm.
- Der Einladungscode gilt für alle und lässt sich weitergeben. Er versteckt nur, wo das Modpack liegt. Einzelne Personen sperrst du mit der Whitelist aus, die solltest du ohnehin einschalten.
- Feedback ist auf 2000 Zeichen begrenzt und wird nur als Text angezeigt. Es ist für dich verschlüsselt, auch der Server kann es nicht lesen. Der Server nimmt höchstens 40 Nachrichten pro Stunde an und bewahrt 200 auf. Lösche also erledigte.

## Wenn etwas klemmt

| Meldung | Ursache |
|---|---|
| „Es gibt noch kein Release mit einer .mrpack-Datei“ | Release ist ein Entwurf, oder die Datei fehlt |
| „… antwortet mit Fehler 404“ | Das Pack-Repo ist privat oder falsch geschrieben |
| „… antwortet mit Fehler 403“ oder 429 | GitHub erlaubt 60 Abfragen pro Stunde je Internetanschluss. Später geht es wieder, gespielt werden kann trotzdem |
| „… kommt nicht von Modrinth, CurseForge, GitHub oder GitLab“ | Die Mod-Datei beim Export selbst ins Modpack legen |
| „Der Server kennt deinen Admin-Schlüssel nicht“ | Im Startbefehl steht eine alte Einladung, oder der Server wurde seitdem nicht neu gestartet |
| Feedback wird nur als Datei angeboten | Der Server ist aus, `psychose-server.jar` fehlt, oder im Tunnel steckt ein Proxy wie Velocity oder BungeeCord. Ein reiner TCP-Tunnel ist in Ordnung |
| Server wird als „nicht erreichbar“ angezeigt | Der Port fehlt in der Adresse. SRV-Einträge der Domain löst die App nicht auf |

## Weitere Möglichkeiten

Das Modpack aus der App heraus hochladen, einen eigenen Webserver nutzen, Discord-Meldungen und eigene App-Pakete verteilen: siehe `speicherort.md` im Repo des Updaters.

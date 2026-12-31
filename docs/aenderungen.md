# Änderungen

Alle Versionen von App und Server-Programm, die neueste zuerst.

## App 0.2.0

- **Eigener Server statt GitHub:** Das Modpack kann jetzt auf jedem Webserver mit https liegen. Er muss nichts mit dem Minecraft-Server zu tun haben, ein einfacher Webspace reicht. GitHub geht weiter wie bisher.
- **`.mrpack` direkt veröffentlichen:** Datei im Admin-Bereich auswählen, Changelog schreiben, fertig. Jede Version auf dem eigenen Server ist unterschrieben.
- **Neue App-Versionen auch vom eigenen Server:** „Von GitHub übernehmen“ kopiert sie dorthin. Die Apps fragen beide Orte, es reicht, wenn einer erreichbar ist.
- „Verbindung testen“ sagt dem Admin, ob der Speicherort von außen erreichbar ist.
- Der Wechsel von GitHub zum eigenen Server und zurück klappt jetzt. Vorher hielt die App die neue Version für veraltet.

## Server 0.2.0

- **Holt Modpack und neue Programmversionen auch vom eigenen Server**, nicht mehr nur von GitHub.
- Neuer Befehl `psychose publish --mrpack`: veröffentlicht eine `.mrpack`-Datei auf dem eigenen Server.
- Neuer Befehl `psychose mirror`: kopiert neue Versionen von App und Server-Programm von GitHub auf den eigenen Server.
- `psychose setup --einladung` funktioniert jetzt. Vorher ging die Adresse aus der Einladung verloren.
- **Wichtig, wenn du schon `psychose serve` nutzt:** Zuerst dort das neue Programm einsetzen, dann mit der App 0.2.0 veröffentlichen. Die alte Fassung lehnt neue Versionen ab.

## App 0.1.0

- Erste Alpha: richtet das Modpack im Launcher ein, hält es aktuell, zeigt den Serverstatus und schickt Feedback an den Admin.

## Server 0.1.0

- Erste Alpha: gleicht die Mods auf dem Server ab und nimmt Feedback über den Minecraft-Port an.

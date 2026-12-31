"""Changelog für Releases. Ohne Eintrag in beiden Sprachen gibt es kein Release.
  changelog.py pruefen               Hat jede aktuelle Nummer einen Eintrag?
  changelog.py client-v0.2.0-alpha   Text für dieses Release"""
import pathlib, re, sys

WURZEL = pathlib.Path(__file__).resolve().parent.parent
DATEIEN = {"de": "docs/aenderungen.md", "en": "docs/en/changelog.md"}
TEILE = {"client": ("App", "app"), "server": ("Server", "core")}


def eintrag(sprache, teil, version):
    datei, titel = DATEIEN[sprache], f"{TEILE[teil][0]} {version}"
    text = (WURZEL / datei).read_text("utf-8")
    m = re.search(rf"^## {re.escape(titel)}[ \t]*\n(.*?)(?=^## |\Z)", text, re.M | re.S)
    if not m or not re.search(r"^[-*] +\S", m[1], re.M):
        sys.exit(f"In {datei} fehlt der Abschnitt „## {titel}“ mit mindestens einem Punkt. Ohne Changelog gibt es kein Release.")
    return m[1].strip()


def main(was):
    if was == "pruefen":
        for teil, (name, ordner) in TEILE.items():
            v = re.search(r'^version = "(.+)"$', (WURZEL / ordner / "Cargo.toml").read_text("utf-8"), re.M)[1]
            for sprache in DATEIEN:
                eintrag(sprache, teil, v)
            print(f"{name} {v}: Changelog ist da")
        return
    m = re.fullmatch(r"(client|server)-v(\d+\.\d+\.\d+)(?:-.+)?", was) or sys.exit(f"Unbekannter Tag: {was}")
    print(f"## Änderungen\n\n{eintrag('de', m[1], m[2])}\n\n## English\n\n{eintrag('en', m[1], m[2])}\n\n## Hinweise\n")
    print((WURZEL / f"docs/release-{m[1]}.md").read_text("utf-8").strip())


sys.stdout.reconfigure(encoding="utf-8")
sys.stderr.reconfigure(encoding="utf-8")
main(sys.argv[1] if len(sys.argv) == 2 else sys.exit(__doc__))

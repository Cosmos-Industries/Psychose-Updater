"""Baut die Webseite: python3 seite/bauen.py ZIELORDNER (braucht das Paket markdown).
Die Doku entsteht aus docs/, damit es sie nur einmal gibt. ui/ kommt als Vorschau mit Beispieldaten dazu."""
import html, pathlib, re, shutil, sys
import markdown

HIER = pathlib.Path(__file__).parent
WURZEL = HIER.parent
REPO = "Cosmos-Industries/Psychose-Updater"
DOKU = {"doku.html": ("spieler.md", "Für Spieler"), "doku-server.html": ("server-admin.md", "Für den Server")}


def bild(m):
    name, alt = m[1], html.escape(m[2])
    return (f'<figure><picture><source media="(prefers-color-scheme:dark)" srcset="bilder/{name}-dark.webp">'
            f'<img src="bilder/{name}-light.webp" width="2080" height="1400" alt="{alt}" draggable="false"></picture></figure>')


def seite(ziel, name, titel, text, inhalt):
    s = (HIER / "rahmen.html").read_text("utf-8")
    aktiv = ' aria-current="page"'
    werte = {"titel": html.escape(titel), "text": html.escape(text), "an-doku": aktiv if name in DOKU else "",
             "an-versionen": aktiv if name == "versionen.html" else "", "inhalt": inhalt, "repo": REPO}
    for k, v in werte.items():
        s = s.replace("{{%s}}" % k, v)
    assert "{{" not in s, f"Offener Platzhalter in {name}"
    (ziel / name).write_text(s, "utf-8")


def doku(datei, name):
    md = markdown.Markdown(extensions=["tables", "fenced_code", "toc", "sane_lists"], extension_configs={"toc": {"toc_depth": "2-2"}})
    inhalt = md.convert((WURZEL / "docs" / datei).read_text("utf-8"))
    inhalt = inhalt.replace("<table>", '<div class="table" tabindex="0"><table>').replace("</table>", "</table></div>")
    reiter = "".join(f'<a href="{n}"{" aria-current=\"page\"" if n == name else ""}>{t}</a>' for n, (_, t) in DOKU.items())
    punkte = "".join(f'<li><a href="#{t["id"]}">{t["name"]}</a></li>' for t in md.toc_tokens)
    return (f'<div class="wrap docs"><aside><div class="seg links">{reiter}</div><nav aria-label="Auf dieser Seite"><ul id="toc">{punkte}</ul></nav></aside>'
            f'<article class="prose">{inhalt}</article></div>')


def main(ziel):
    ziel.mkdir(parents=True)
    shutil.copytree(HIER / "bilder", ziel / "bilder")
    shutil.copytree(WURZEL / "ui", ziel / "vorschau")
    shutil.copy(WURZEL / "app/icons/128x128.png", ziel / "icon.png")
    for f in ("style.css", "seite.js"):
        shutil.copy(HIER / f, ziel)
    for name in ("index.html", "versionen.html"):
        roh = (HIER / name).read_text("utf-8")
        kopf, inhalt = roh.split("-->\n", 1)
        titel, text = kopf.removeprefix("<!--").split("|")
        seite(ziel, name, titel, text, re.sub(r"\{\{bild (\w+)\|(.+?)\}\}", bild, inhalt))
    for name, (datei, titel) in DOKU.items():
        seite(ziel, name, f"{titel}: Doku zum Psychose Updater", f"Anleitung zum Psychose Updater. {titel}.", doku(datei, name))


main(pathlib.Path(sys.argv[1]))

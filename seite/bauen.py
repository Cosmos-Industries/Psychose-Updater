"""Baut die Webseite: python3 seite/bauen.py ZIELORDNER (braucht das Paket markdown).
Die Doku entsteht aus docs/, damit es sie nur einmal gibt. ui/ kommt als Vorschau mit Beispieldaten dazu."""
import html, pathlib, re, shutil, sys
import markdown

HIER = pathlib.Path(__file__).parent
WURZEL = HIER.parent
REPO = "Cosmos-Industries/Psychose-Updater"
DOKU = {"de": {"doku.html": "spieler.md", "doku-server.html": "server-admin.md"},
        "en": {"doku.html": "en/players.md", "doku-server.html": "en/server-admin.md"}}
TEXTE = {
    "de": {"inhalt": "Zum Inhalt", "menue": "Hauptmenü", "doku": "Doku", "versionen": "Versionen", "andere": "English",
           "spieler": "Für Spieler", "server": "Für den Server", "quelltext": "Quelltext", "hier": "Auf dieser Seite",
           "titel": "Doku zum Psychose Updater", "text": "Anleitung zum Psychose Updater",
           "fuss": "Von uns für unseren Server gebaut. Das hier ist kein offizielles Minecraft-Produkt und hat nichts mit Mojang oder Microsoft zu tun."},
    "en": {"inhalt": "Skip to content", "menue": "Main menu", "doku": "Docs", "versionen": "Versions", "andere": "Deutsch",
           "spieler": "For players", "server": "For the server", "quelltext": "Source code", "hier": "On this page",
           "titel": "Psychose Updater docs", "text": "Guide to the Psychose Updater",
           "fuss": "Built by us for our server. This isn’t an official Minecraft product and has nothing to do with Mojang or Microsoft."},
}


def bild(m):
    name, alt = m[1], html.escape(m[2])
    return (f'<figure><picture><source media="(prefers-color-scheme:dark)" srcset="{{{{w}}}}bilder/{name}-dark.webp">'
            f'<img src="{{{{w}}}}bilder/{name}-light.webp" width="2080" height="1400" alt="{alt}" draggable="false"></picture></figure>')


def seite(ziel, sprache, name, titel, text, inhalt):
    s = (HIER / "rahmen.html").read_text("utf-8")
    aktiv = ' aria-current="page"'
    pfad = "" if name == "index.html" else name
    en = sprache == "en"
    werte = {f"t:{k}": v for k, v in TEXTE[sprache].items()} | {"sprache": sprache, "andere-sprache": "de" if en else "en",
             "andere": ("../" if en else "en/") + pfad, "datei": pfad, "inhalt": inhalt, "w": "../" if en else "",
             "titel": html.escape(titel), "text": html.escape(text), "an-doku": aktiv if name in DOKU["de"] else "",
             "an-versionen": aktiv if name == "versionen.html" else "", "repo": REPO}
    for k, v in werte.items():
        s = s.replace("{{%s}}" % k, v)
    assert "{{" not in s, f"Offener Platzhalter in {name}"
    (ziel / ("en" if en else "") / name).write_text(s, "utf-8")


def doku(sprache, name):
    t = TEXTE[sprache]
    md = markdown.Markdown(extensions=["tables", "fenced_code", "toc", "sane_lists"], extension_configs={"toc": {"toc_depth": "2-2"}})
    inhalt = md.convert((WURZEL / "docs" / DOKU[sprache][name]).read_text("utf-8"))
    inhalt = inhalt.replace("<table>", '<div class="table" tabindex="0"><table>').replace("</table>", "</table></div>")
    reiter = "".join(f'<a href="{n}"{" aria-current=\"page\"" if n == name else ""}>{r}</a>' for n, r in (("doku.html", t["spieler"]), ("doku-server.html", t["server"])))
    punkte = "".join(f'<li><a href="#{p["id"]}">{p["name"]}</a></li>' for p in md.toc_tokens)
    return (f'<div class="wrap docs"><aside><div class="seg links">{reiter}</div><nav aria-label="{t["hier"]}"><ul id="toc">{punkte}</ul></nav></aside>'
            f'<article class="prose">{inhalt}</article></div>')


def main(ziel):
    (ziel / "en").mkdir(parents=True)
    shutil.copytree(HIER / "bilder", ziel / "bilder")
    shutil.copytree(WURZEL / "ui", ziel / "vorschau")
    shutil.copy(WURZEL / "app/icons/128x128.png", ziel / "icon.png")
    for f in ("style.css", "seite.js", "sprache.js"):
        shutil.copy(HIER / f, ziel)
    for sprache, t in TEXTE.items():
        for name in ("index.html", "versionen.html"):
            roh = (HIER / ("en" if sprache == "en" else "") / name).read_text("utf-8")
            kopf, inhalt = roh.split("-->\n", 1)
            titel, text = kopf.removeprefix("<!--").split("|")
            seite(ziel, sprache, name, titel, text, re.sub(r"\{\{bild (\w+)\|(.+?)\}\}", bild, inhalt))
        for name, wer in (("doku.html", t["spieler"]), ("doku-server.html", t["server"])):
            seite(ziel, sprache, name, f"{wer}: {t['titel']}", f"{t['text']}. {wer}.", doku(sprache, name))


main(pathlib.Path(sys.argv[1]))

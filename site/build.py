"""Puts the website together: python site/build.py <folder>

Every file in pages/ is a page. Its first lines name what goes into the head, the rest is the content.
Pictures come from docs/, so the site and the readme always show the same app. Needs Pillow.
"""

import html
import json
import re
import shutil
import sys
from pathlib import Path

from PIL import Image

SITE = Path(__file__).resolve().parent
ROOT = SITE.parent
BASE = "https://flopsy2iqq.github.io/fidoo-app/"
REPO = "https://github.com/flopsy2iqq/fidoo-app"
GET = REPO + "/releases/latest/download/"

# Address, file, and the name in the menu. The first page of a language is its home page.
PAGES = {
    "ru": [
        ("", "home", None),
        ("podsvetka/", "podsvetka", "Подсветка"),
        ("goryachie-klavishi/", "goryachie-klavishi", "Горячие клавиши"),
        ("proshivka/", "proshivka", "Прошивка"),
        ("json-via/", "json-via", "JSON для VIA"),
    ],
    "en": [("en/", "home.en", None)],
}
WORDS = {
    "ru": {
        "source": "Исходный код",
        "other": ("English", "en/"),
        "support": "Поддержать автора:",
        "and": "или",
        "free": "Программа бесплатная, лицензия MIT. Независимый проект, с CIDOO не связан.",
        "menu": "Разделы",
    },
    "en": {
        "source": "Source code",
        "other": ("Русский", ""),
        "support": "Support the author:",
        "and": "or",
        "free": "The app is free, under the MIT licence. An independent project, not affiliated with CIDOO.",
        "menu": "Pages",
    },
}
PICTURES = ["light", "game", "keys", "presets", "install", "drawing"]


def read(name):
    head, body = (SITE / "pages" / f"{name}.html").read_text(encoding="utf-8").split("\n---\n", 1)
    return dict(line.split(": ", 1) for line in head.splitlines()), body


def picture(root, name, alt, first=False):
    width, height = Image.open(ROOT / "docs" / f"{name}.png").size
    when = "" if first else ' loading="lazy"'
    return f'<img src="{root}img/{name}.webp" width="{width}" height="{height}" alt="{html.escape(alt)}"{when}>'


def page(language, address, name):
    facts, body = read(name)
    words = WORDS[language]
    root = "../" * address.count("/") or "./"
    home = root + PAGES[language][0][0]
    body = re.sub(r"\[\[picture (\S+) \| (.+?)\]\]", lambda m: picture(root, m[1], m[2]), body)
    # A shortcut stays on one line.
    body = body.replace("</kbd> + ", "</kbd>&nbsp;+&nbsp;").replace("</kbd> и <kbd>", "</kbd>&nbsp;и&nbsp;<kbd>")
    body = body.replace("{root}", root).replace("{get}", GET).replace("{repo}", REPO)
    menu = "".join(
        f'<a href="{root}{to}"{" aria-current=page" if to == address else ""}>{title}</a>'
        for to, _, title in PAGES[language]
        if title
    )
    title, about, url = html.escape(facts["title"]), html.escape(facts["about"]), BASE + address
    twins = ""
    if not facts.get("alone"):
        twins = "".join(
            f'<link rel="alternate" hreflang="{code}" href="{BASE}{to}">\n'
            for code, to in [("ru", ""), ("en", "en/"), ("x-default", "en/")]
        )
    data = {"@context": "https://schema.org"}
    if facts.get("alone"):
        data |= {"@type": "Article", "headline": facts["title"], "description": facts["about"], "inLanguage": language}
        data |= {"author": {"@type": "Person", "name": "flopsy2iqq", "url": "https://github.com/flopsy2iqq"}, "url": url}
    else:
        data |= {"@type": "SoftwareApplication", "name": "Fidoo App", "description": facts["about"], "url": url}
        data |= {"applicationCategory": "UtilitiesApplication", "operatingSystem": "Windows 10, Windows 11, Linux"}
        data |= {"offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}, "inLanguage": ["ru", "en"]}
        data |= {"downloadUrl": REPO + "/releases/latest", "license": REPO + "/blob/main/LICENSE"}
    shown = "light" if language == "ru" else "light.en"
    return f"""<!DOCTYPE html>
<html lang="{language}">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>{title}</title>
<meta name="description" content="{about}">
<link rel="canonical" href="{url}">
{twins}<meta property="og:type" content="website">
<meta property="og:site_name" content="Fidoo App">
<meta property="og:title" content="{title}">
<meta property="og:description" content="{about}">
<meta property="og:url" content="{url}">
<meta property="og:image" content="{BASE}img/{shown}.png">
<meta name="twitter:card" content="summary_large_image">
<meta name="theme-color" content="#17181B">
<link rel="icon" href="{root}favicon.ico" sizes="any">
<link rel="icon" href="{root}logo.svg" type="image/svg+xml">
<link rel="preload" href="{root}onest.ttf" as="font" type="font/ttf" crossorigin>
<link rel="stylesheet" href="{root}style.css">
<script type="application/ld+json">{json.dumps(data, ensure_ascii=False)}</script>
</head>
<body>
<header class="top">
<a class="brand" href="{home}"><img src="{root}logo.svg" width="32" height="32" alt="">Fidoo App</a>
<nav aria-label="{words['menu']}">{menu}<a href="{REPO}">GitHub</a><a href="{root}{words['other'][1]}" lang="{'en' if language == 'ru' else 'ru'}">{words['other'][0]}</a></nav>
</header>
<main>
{body.strip()}
</main>
<footer>
<p>{words['free']}</p>
<p><a href="{REPO}">{words['source']}</a></p>
<p>{words['support']} <a href="https://ko-fi.com/flopsy2iq">Ko-fi</a> {words['and']} <a href="https://www.patreon.com/c/flopsy2iq">Patreon</a></p>
</footer>
</body>
</html>
"""


def main(out):
    out.mkdir(parents=True, exist_ok=True)
    (out / "img").mkdir(exist_ok=True)
    addresses = []
    for language, pages in PAGES.items():
        for address, name, _ in pages:
            (out / address).mkdir(parents=True, exist_ok=True)
            (out / address / "index.html").write_text(page(language, address, name), encoding="utf-8", newline="\n")
            addresses.append(BASE + address)
    places = "".join(f"<url><loc>{a}</loc></url>\n" for a in addresses)
    head = '<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n'
    (out / "sitemap.xml").write_text(f"{head}{places}</urlset>\n", encoding="utf-8", newline="\n")
    for name in PICTURES:
        for ending in ["", ".en"]:
            Image.open(ROOT / "docs" / f"{name}{ending}.png").convert("RGB").save(out / "img" / f"{name}{ending}.webp", quality=88, method=6)
    for name in ["light.png", "light.en.png"]:
        shutil.copy(ROOT / "docs" / name, out / "img" / name)
    for name in ["style.css", "lights.js", "lights.png"]:
        shutil.copy(SITE / name, out / name)
    shutil.copy(ROOT / "assets/fonts/Onest.ttf", out / "onest.ttf")
    shutil.copy(ROOT / "assets/fonts/OFL.txt", out / "onest-licence.txt")
    logo = next(p for p in [ROOT / "assets/logo.svg", ROOT / "docs/logo.svg"] if p.exists())
    shutil.copy(logo, out / "logo.svg")
    shutil.copy(next(ROOT.glob("**/icon.ico")), out / "favicon.ico")


if __name__ == "__main__":
    main(Path(sys.argv[1]))

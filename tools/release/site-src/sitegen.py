#!/usr/bin/env python3
"""Website generator for ultar.code-craft.tech.

Builds static pages from pages.py in three languages: Arabic at /, English at /en/, German at /de/.
Output: tools/release/site/ (deployed unchanged with tools/release/vps/deploy-web.sh).
No inline scripts or styles (the site's CSP allows only 'self'; the JSON-LD block in <head> is data, not run);
also writes sitemap.xml, robots.txt, llms.txt and favicon.ico for search engines and AI readers. Dynamic parts (release lists, the
newest network update) are filled by /app.js from /downloads/releases.json and /v1/update/latest.

    python3 tools/release/site-src/sitegen.py [out-dir]
"""
import html
import json
import re
import shutil
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import diagrams as D  # noqa: E402
import pages as P  # noqa: E402

# Sizes of the pictures written by shots.py (width, height); older pictures are 1440 x 900.
SIZES = json.loads((HERE / "shots.json").read_text()) if (HERE / "shots.json").exists() else {}

SITE = "https://ultar.code-craft.tech"
LANGS = ("ar", "en", "de")
PREFIX = {"ar": "", "en": "/en", "de": "/de"}
ASSET_PATHS = ("/downloads/", "/film/", "/img/", "/media/", "/store/", "/v1/", "/style.css", "/app.js", "/.well-known/")
VERSION = P.ASSET_VERSION
# The Arabic home carries the choice: "/" alone sends English and German browsers to /en/ or /de/ (app.js).
HOME_AR = "/?lang=ar"
OG_LOCALE = {"ar": "ar_AR", "en": "en_US", "de": "de_DE"}


def tx(v, lang):
    """Text of a value in a language (dicts per language, plain strings for all)."""
    if v is None:
        return ""
    if isinstance(v, dict):
        return v.get(lang) or v.get("en") or ""
    return str(v)


def loc(href, lang):
    """Internal page links get the language prefix; files and external links stay."""
    if lang == "ar" and href == "/":
        return HOME_AR
    if href.startswith("/") and not href.startswith(ASSET_PATHS):
        return PREFIX[lang] + href
    return href


def ext(href):
    return href.startswith("http") or href.startswith("mailto:")


def ev(kind, lang):
    """Evidence mark: how far a claim is proven (P.EV: dev, ci, lab, built, pub, goal)."""
    return f'<span class="ev {kind}">{html.escape(tx(P.EV[kind], lang))}</span>'


# pieces that never break at the end of a line: dates at their hyphens, "7 200" at its space
_WHOLE = r"(?<!\d)\d{4}-\d{2}-\d{2}(?!\d)|(?<![\d.,])\d{1,3}(?: \d{3})+(?![\dA-Za-z])"
_NB = re.compile(_WHOLE)
_RANGE = re.compile(r"\d+(?:[.,]\d+)?–\d+(?:[.,]\d+)?(?:[ \u00a0]?%)?")
# in a right-to-left line they, and these, would also turn round:
# sizes, sums, "7-Zip", "C/C++", "Notepad++", file endings such as .docx
_LTR = re.compile(_WHOLE + r"|\d+×\d+|\d+(?:[*+/]\d+)+|7[-\u2011]Zip|[A-Za-z/]+\+\+|(?<![A-Za-z0-9_./-])\.[a-z]{3,4}\b")


def whole(s, lang):
    """Dates, grouped numbers and ranges never break; in Arabic such pieces (not the ranges, which run
    right to left there) also keep their left-to-right order."""
    s = _RANGE.sub(r'<span class="nb">\g<0></span>', s)
    if lang == "ar":
        return _LTR.sub(r'<bdi class="nb" dir="ltr">\g<0></bdi>', s)
    return _NB.sub(r'<span class="nb">\g<0></span>', s)


def inline(text, lang):
    """Escape, then a tiny markup: [label](href), **bold**, `code`, {{ci}} = evidence mark."""
    s = html.escape(text, quote=False)
    s = "`".join(p if i % 2 else whole(p, lang) for i, p in enumerate(s.split("`")))  # not inside `code`
    s = re.sub(r"\{\{(dev|ci|lab|built|pub|goal)\}\}", lambda m: ev(m.group(1), lang), s)
    s = re.sub(r"`([^`]+)`", lambda m: f'<code dir="ltr">{m.group(1)}</code>', s)
    s = re.sub(r"\*\*([^*]+)\*\*", r"<b>\1</b>", s)

    def link(m):
        href = m.group(2)
        rel = ' rel="noopener noreferrer"' if ext(href) else ""
        return f'<a href="{html.escape(loc(href, lang))}"{rel}>{m.group(1)}</a>'

    return re.sub(r"\[([^\]]+)\]\(([^)\s]+)\)", link, s)


def a(href, label, lang, cls=None, extra=""):
    c = f' class="{cls}"' if cls else ""
    rel = ' rel="noopener noreferrer"' if ext(href) else ""
    return f'<a{c} href="{html.escape(loc(href, lang))}"{rel}{extra}>{label}</a>'


def btns(items, lang):
    out = []
    for label, href, kind in items:
        cls = "btn " + kind if kind else "btn"
        out.append(a(href, html.escape(tx(label, lang)), lang, cls))
    return f'<div class="cta">{"".join(out)}</div>'


def shot(name, lang):
    """Screenshots exist in Arabic and English; German pages use the English ones. Screens of the running
    system in QEMU (qemu-*) exist only in Arabic, the language the CI job starts it in."""
    v = "ar" if lang == "ar" or name.startswith("qemu-") else "en"
    return f"/img/shots/{name}-{v}.webp"


def img(name, lang, alt, lazy=True):
    w, h = SIZES.get(name, (1440, 900))
    lz = ' loading="lazy"' if lazy else ""
    return f'<img src="{shot(name, lang)}" alt="{html.escape(alt)}"{lz} width="{w}" height="{h}">'


def video(name, lang, label):
    """An animation from site-src/video (site/media/<name>-<lang>.mp4 and its poster .webp). It starts muted and
    loops; app.js stops it for people who asked for reduced motion; the controls can always pause it."""
    return (f'<video controls autoplay muted loop playsinline preload="metadata" width="1920" height="1080" '
            f'poster="/media/{name}-{lang}.webp?v={VERSION}" aria-label="{html.escape(label)}">'
            f'<source src="/media/{name}-{lang}.webm?v={VERSION}" type="video/webm">'
            f'<source src="/media/{name}-{lang}.mp4?v={VERSION}" type="video/mp4"></video>')


# ---------------------------------------------------------------- blocks

def b_hero(d, lang):
    parts = ['<section class="hero"><div class="hero-in">', '<div class="hero-tx">']
    if d.get("badge"):
        parts.append(f'<p class="badge">{inline(tx(d["badge"], lang), lang)}</p>')
    parts.append(f'<h1>{inline(tx(d["h1"], lang), lang)}</h1>')
    if d.get("lead"):
        parts.append(f'<p class="lead">{inline(tx(d["lead"], lang), lang)}</p>')
    if d.get("btns"):
        parts.append(btns(d["btns"], lang))
    if d.get("tags"):
        parts.append('<p class="tags">' + "".join(a(h, html.escape(tx(lbl, lang)), lang, "tag") for lbl, h in d["tags"]) + "</p>")
    if d.get("latest"):
        parts.append(f'<p class="latest" data-latest>{html.escape(tx(P.T["latest_wait"], lang))}</p>')
    parts.append("</div>")
    if d.get("img"):
        parts.append(f'<figure class="hero-img">{img(d["img"], lang, tx(d.get("alt"), lang), lazy=False)}</figure>')
    parts.append("</div></section>")
    return "".join(parts)


def b_sec(d, lang):
    cls = "band" + (" alt" if d.get("alt") else "")
    sid = f' id="{d["id"]}"' if d.get("id") else ""
    out = [f'<section class="{cls}"{sid}><div class="wrap">']
    if d.get("h"):
        out.append(f'<h2>{inline(tx(d["h"], lang), lang)}</h2>')
    if d.get("lead"):
        out.append(f'<p class="lead">{inline(tx(d["lead"], lang), lang)}</p>')
    for blk in d.get("body", []):
        out.append(render(blk, lang))
    out.append("</div></section>")
    return "".join(out)


def b_cards(items, lang, cols=3):
    out = [f'<div class="cards c{cols}">']
    for it in items:
        tag = "article"
        inner = []
        if it.get("k"):
            inner.append(f'<p class="kicker">{inline(tx(it["k"], lang), lang)}</p>')
        inner.append(f'<h3>{inline(tx(it["h"], lang), lang)}</h3>')
        if it.get("p"):
            inner.append(f'<p>{inline(tx(it["p"], lang), lang)}</p>')
        if it.get("href"):
            more = tx(it.get("more") or P.T["more"], lang)
            inner.append(a(it["href"], html.escape(more) + ' <span aria-hidden="true" class="arr">›</span>', lang, "more"))
        out.append(f'<{tag} class="card">{"".join(inner)}</{tag}>')
    out.append("</div>")
    return "".join(out)


def b_checks(items, lang, kind="ok"):
    lis = "".join(f"<li>{inline(tx(i, lang), lang)}</li>" for i in items)
    return f'<ul class="checks {kind}">{lis}</ul>'


def b_status(d, lang):
    cols = []
    for key, kind in (("ok", "ok"), ("new", "new"), ("no", "no")):
        if d.get(key):
            cols.append(f'<div class="col"><h3>{html.escape(tx(P.T["st_" + key], lang))}</h3>{b_checks(d[key], lang, kind)}</div>')
    return f'<div class="cols">{"".join(cols)}</div>'


def b_steps(items, lang):
    out = ['<ol class="steps">']
    for it in items:
        li = [f'<h3>{inline(tx(it["h"], lang), lang)}</h3>']
        if it.get("p"):
            li.append(f'<p>{inline(tx(it["p"], lang), lang)}</p>')
        if it.get("list"):
            li.append(b_checks(it["list"], lang, "dot"))
        if it.get("olist"):
            li.append('<ol class="olist">' + "".join(f"<li>{inline(tx(x, lang), lang)}</li>" for x in it["olist"]) + "</ol>")
        if it.get("code"):
            li.append(b_code(it["code"], lang))
        out.append(f'<li>{"".join(li)}</li>')
    out.append("</ol>")
    return "".join(out)


def b_code(text, lang):
    return f'<pre dir="ltr"><code>{html.escape(tx(text, lang))}</code></pre>'


def label(h, lang):
    """Plain column name for data-label (narrow screens show each cell under its column name)."""
    return html.escape(re.sub(r"[`*]", "", tx(h, lang)))


def b_table(head, rows, lang):
    th = "".join(f"<th>{inline(tx(h, lang), lang)}</th>" for h in head)
    trs = "".join("<tr>" + "".join(f'<td data-label="{label(head[i], lang)}">{inline(tx(c, lang), lang)}</td>'
                                   for i, c in enumerate(r)) + "</tr>" for r in rows)
    return f'<div class="tbl"><table><thead><tr>{th}</tr></thead><tbody>{trs}</tbody></table></div>'


def b_androidfile(label_, facts, now, lang):
    """Download button and facts of the newest Android app; app.js fills in what ultar-android.json says."""
    return ('<div class="cta"><a class="btn primary" href="/downloads/ultar-android-0.3.1-test.apk" data-android="file">'
            f'{html.escape(tx(label_, lang))}</a></div>'
            f'<p data-android="facts" data-now="{html.escape(tx(now, lang))}">{html.escape(tx(facts, lang))}</p>')


def b_androidsha():
    return '<div data-android="sha" hidden><p>SHA\u2011256:</p><pre dir="ltr"><code></code></pre></div>'


def b_rel(kind, lang):
    return (f'<div class="releases" data-releases="{kind}">'
            f'<p class="muted">{inline(tx(P.T["rel_wait"], lang), lang)}</p></div>')


def b_shots(items, lang):
    figs = []
    for name, cap in items:
        figs.append(f'<figure>{img(name, lang, tx(cap, lang))}'
                    f'<figcaption>{inline(tx(cap, lang), lang)}</figcaption></figure>')
    return f'<div class="strip">{"".join(figs)}</div><p class="muted small">{html.escape(tx(P.T["shots_note"], lang))}</p>'


def b_faq(items, lang):
    out = []
    for q, ans in items:
        out.append(f'<details class="faq"><summary>{inline(tx(q, lang), lang)}</summary><p>{inline(tx(ans, lang), lang)}</p></details>')
    return "".join(out)


def b_news(items, lang, limit=None):
    out = ['<div class="news">']
    for it in items[:limit] if limit else items:
        out.append(f'<article class="card news-item"><p class="kicker"><time datetime="{it["date"]}">{it["date"]}</time></p>'
                   f'<h3>{inline(tx(it["h"], lang), lang)}</h3><p>{inline(tx(it["p"], lang), lang)}</p></article>')
    out.append("</div>")
    return "".join(out)


def b_split(d, lang):
    pic = (f'<figure class="split-img">{img(d["img"], lang, tx(d.get("alt") or d["h"], lang))}</figure>'
           if d.get("img") else "")
    if d.get("aside"):
        pic = f'<div class="split-aside">{render(d["aside"], lang)}</div>'
    if d.get("video"):
        pic = f'<figure class="split-img">{video(d["video"], lang, tx(d.get("alt") or d["h"], lang))}</figure>'
    body = []
    if d.get("k"):
        body.append(f'<p class="kicker">{inline(tx(d["k"], lang), lang)}</p>')
    body.append(f'<h2>{inline(tx(d["h"], lang), lang)}</h2>')
    for p in d.get("ps", []):
        body.append(f"<p>{inline(tx(p, lang), lang)}</p>")
    if d.get("list"):
        body.append(b_checks(d["list"], lang, "dot"))
    if d.get("btns"):
        body.append(btns(d["btns"], lang))
    rev = " rev" if d.get("rev") else ""
    return f'<div class="split{rev}"><div class="split-tx">{"".join(body)}</div>{pic}</div>'


def b_ladder(items, lang):
    lis = "".join(f'<li><b>{inline(tx(h, lang), lang)}</b><span>{inline(tx(p, lang), lang)}</span></li>' for h, p in items)
    return f'<ol class="ladder">{lis}</ol>'


def b_upd(lang):
    return (f'<div class="card upd" data-update><p class="kicker">{html.escape(tx(P.T["upd_k"], lang))}</p>'
            f'<p class="upd-v" data-update-v>{html.escape(tx(P.T["upd_wait"], lang))}</p></div>')


def b_kv(items, lang):
    dl = "".join(f"<div><dt>{inline(tx(k, lang), lang)}</dt><dd>{inline(tx(v, lang), lang)}</dd></div>" for k, v in items)
    return f'<dl class="kv">{dl}</dl>'


def b_svg(name, cap, lang):
    c = f"<figcaption>{inline(tx(cap, lang), lang)}</figcaption>" if cap else ""
    swipe = f'<p class="swipe">{html.escape(tx(P.T["swipe"], lang))}</p>'
    return f'<figure class="diagram">{swipe}{D.svg(name, lang)}{c}</figure>'


def b_evlegend(lang, kinds=("dev", "ci", "lab", "built", "pub", "goal")):
    """What the evidence marks mean; a page names the kinds it uses."""
    items = "".join(f'<span class="evk">{ev(k, lang)}<span>{html.escape(tx(P.EV_HELP[k], lang))}</span></span>' for k in kinds)
    return f'<p class="evlegend">{items}</p>'


def b_compare(head, rows, lang):
    """Comparison table: aspect | Ultar OS (text, evidence) | other systems (one cell each, or one cell for all)."""
    th = "".join(f'<th scope="col">{inline(tx(h, lang), lang)}</th>' for h in head)
    trs = []
    for r in rows:
        aspect, (u, kind), others = r[0], r[1], r[2:]
        cells = [f'<th scope="row">{inline(tx(aspect, lang), lang)}</th>',
                 f'<td data-label="{label(head[1], lang)}">{inline(tx(u, lang), lang)}{ev(kind, lang)}</td>']
        if len(others) == 1:
            names = " · ".join(label(h, lang) for h in head[2:])
            cells.append(f'<td colspan="{len(head) - 2}" data-label="{names}">{inline(tx(others[0], lang), lang)}</td>')
        else:
            cells += [f'<td data-label="{label(head[2 + i], lang)}">{inline(tx(o, lang), lang)}</td>' for i, o in enumerate(others)]
        trs.append("<tr>" + "".join(cells) + "</tr>")
    return f'<div class="tbl cmp"><table><thead><tr>{th}</tr></thead><tbody>{"".join(trs)}</tbody></table></div>'


def b_proof(items, lang, cols=3):
    out = [f'<div class="cards c{cols} proof">']
    for it in items:
        inner = [f'<h3>{inline(tx(it["h"], lang), lang)}{ev(it["ev"], lang)}</h3>']
        if it.get("p"):
            inner.append(f'<p>{inline(tx(it["p"], lang), lang)}</p>')
        if it.get("src"):
            inner.append(f'<p class="src">{inline(tx(it["src"], lang), lang)}</p>')
        out.append(f'<article class="card">{"".join(inner)}</article>')
    out.append("</div>")
    return "".join(out)


def b_gal(items, lang):
    figs = []
    for name, cap, kind in items:
        figs.append(f'<figure>{img(name, lang, tx(cap, lang))}<figcaption>{inline(tx(cap, lang), lang)}'
                    f'{"<br>" + ev(kind, lang) if kind else ""}</figcaption></figure>')
    return f'<div class="gal">{"".join(figs)}</div>'


def b_one(name, cap, lang):
    return f'<figure class="shot-one">{img(name, lang, tx(cap, lang))}<figcaption>{inline(tx(cap, lang), lang)}</figcaption></figure>'


def b_video(name, cap, kind, lang):
    return (f'<figure class="shot-one video">{video(name, lang, tx(cap, lang))}<figcaption>{inline(tx(cap, lang), lang)}'
            f'{"<br>" + ev(kind, lang) if kind else ""}</figcaption></figure>')


def film_files(lang):
    """(which version, 1080p AV1, 1080p H.264, 720p H.264) of the film that a language plays."""
    of = P.FILM["of"][lang]
    return [of] + [f"/film/ultar-os-film-{of}-{k}.mp4?v={P.FILM['v']}" for k in ("1080p", "1080p-h264", "720p")]


def b_film(lang):
    """The film (P.FILM): nothing is loaded before the first click (preload="none"). Large screens get 1080p, AV1 first,
    phones the small 720p file. app.js puts the big button over the poster and lets the chapters jump; without scripts the
    player's own controls and the chapter links (#t=seconds) do the same."""
    F = P.FILM
    of, av1, big, small = film_files(lang)
    length, _, mb = F["len"][of]
    wide = ' media="(min-width: 900px)"'
    tracks = "".join(f'<track kind="subtitles" srclang="{l2}" label="{name}" src="/media/ultar-os-film-{of}.{l2}.vtt?v={VERSION}"'
                     f'{" default" if l2 == lang != of else ""}>' for l2, name in F["subs"][lang])
    chapters = "".join(
        f'<li><a href="{small}#t={t[of == "en"]}" data-t="{t[of == "en"]}"><bdi dir="ltr">{int(t[of == "en"]) // 60}:{int(t[of == "en"]) % 60:02d}</bdi>'
        f'<span>{html.escape(tx(name, lang))}</span></a></li>' for name, *t in F["ch"])
    return (
        f'<div class="film" data-film><div class="film-box">'
        f'<video controls playsinline preload="none" width="1920" height="1080" poster="/media/ultar-os-film-{lang}.webp?v={VERSION}" '
        f'aria-label="{html.escape(tx(F["name"], lang))}">'
        f'<source src="{av1}" type="video/mp4; codecs=&quot;av01.0.08M.10, mp4a.40.2&quot;"{wide}>'
        f'<source src="{big}" type="video/mp4; codecs=&quot;avc1.640028, mp4a.40.2&quot;"{wide}>'
        f'<source src="{small}" type="video/mp4">{tracks}</video>'
        f'<button class="film-play" type="button" hidden><span><b>{html.escape(tx(F["play"], lang))}</b> <bdi dir="ltr">{length}</bdi></span></button></div>'
        f'<ol class="film-ch" aria-label="{html.escape(tx(F["chapters"], lang))}">{chapters}</ol>'
        f'<p class="film-note">{inline(tx(F["note"], lang), lang)} '
        f'<a href="{small}" download>{html.escape(tx(F["get"], lang).format(mb=mb))}</a></p></div>')


def b_big(value, unit, text, lang):
    return (f'<div class="big"><b>{html.escape(tx(value, lang))}</b><span>{html.escape(tx(unit, lang))}</span></div>'
            f'<p class="lead">{inline(tx(text, lang), lang)}</p>')


def render(blk, lang):
    kind = blk[0]
    if kind == "svg":
        return b_svg(blk[1], blk[2] if len(blk) > 2 else None, lang)
    if kind == "evlegend":
        return b_evlegend(lang, *blk[1:2])
    if kind == "compare":
        return b_compare(blk[1], blk[2], lang)
    if kind == "proof":
        return b_proof(blk[1], lang, blk[2] if len(blk) > 2 else 3)
    if kind == "gal":
        return b_gal(blk[1], lang)
    if kind == "one":
        return b_one(blk[1], blk[2], lang)
    if kind == "video":
        return b_video(blk[1], blk[2], blk[3] if len(blk) > 3 else None, lang)
    if kind == "film":
        return b_film(lang)
    if kind == "big":
        return b_big(blk[1], blk[2], blk[3], lang)
    if kind == "hero":
        return b_hero(blk[1], lang)
    if kind == "sec":
        return b_sec(blk[1], lang)
    if kind == "cards":
        return b_cards(blk[1], lang, blk[2] if len(blk) > 2 else 3)
    if kind == "checks":
        return b_checks(blk[1], lang, blk[2] if len(blk) > 2 else "ok")
    if kind == "status":
        return b_status(blk[1], lang)
    if kind == "steps":
        return b_steps(blk[1], lang)
    if kind == "code":
        return b_code(blk[1], lang)
    if kind == "table":
        return b_table(blk[1], blk[2], lang)
    if kind == "androidfile":
        return b_androidfile(blk[1], blk[2], blk[3], lang)
    if kind == "androidsha":
        return b_androidsha()
    if kind == "rel":
        return b_rel(blk[1], lang)
    if kind == "shots":
        return b_shots(blk[1], lang)
    if kind == "faq":
        return b_faq(blk[1], lang)
    if kind == "p":
        return f'<p>{inline(tx(blk[1], lang), lang)}</p>'
    if kind == "h3":
        return f'<h3 class="sub">{inline(tx(blk[1], lang), lang)}</h3>'
    if kind == "note":
        return f'<p class="note">{inline(tx(blk[1], lang), lang)}</p>'
    if kind == "btns":
        return btns(blk[1], lang)
    if kind == "news":
        return b_news(P.NEWS, lang, blk[1] if len(blk) > 1 else None)
    if kind == "split":
        return b_split(blk[1], lang)
    if kind == "ladder":
        return b_ladder(blk[1], lang)
    if kind == "upd":
        return b_upd(lang)
    if kind == "kv":
        return b_kv(blk[1], lang)
    if kind == "more":
        # ("more", summary, [blocks]): folded until opened (long texts such as the attack-test prompt)
        inner = "".join(render(b, lang) for b in blk[2])
        return f'<details class="more"><summary>{inline(tx(blk[1], lang), lang)}</summary>{inner}</details>'
    raise ValueError(f"unknown block {kind}")


# ---------------------------------------------------------------- chrome

def page_path(slug):
    return "/" + (slug + "/" if slug else "")


def header(page, lang):
    T = P.T
    menus = []
    for m in P.NAV:
        if "href" in m:
            cur = ' aria-current="page"' if page["slug"] == m["href"].strip("/") else ""
            menus.append(a(m["href"], html.escape(tx(m["label"], lang)), lang, "navlink", cur))
            continue
        cols = []
        for col in m["cols"]:
            links = []
            for it in col["items"]:
                desc = f'<span>{html.escape(tx(it.get("d"), lang))}</span>' if it.get("d") else ""
                links.append(a(it["href"], f'<b>{html.escape(tx(it["l"], lang))}</b>{desc}', lang))
            head = f'<p class="col-h">{html.escape(tx(col["h"], lang))}</p>' if col.get("h") else ""
            cols.append(f'<div class="mcol">{head}{"".join(links)}</div>')
        active = " active" if page.get("group") == m["group"] else ""
        menus.append(f'<details class="dd{active}"><summary>{html.escape(tx(m["label"], lang))}</summary>'
                     f'<div class="panel">{"".join(cols)}</div></details>')
    langs = []
    for l2 in LANGS:
        cur = ' aria-current="true"' if l2 == lang else ""
        langs.append(f'<a hreflang="{l2}" lang="{l2}" href="{loc(page_path(page["slug"]), l2)}"{cur}><b>{P.LANG_NAME[l2]}</b></a>')
    lang_dd = (f'<details class="dd lang-dd"><summary aria-label="{html.escape(tx(T["lang_label"], lang))}">'
               f'<span class="globe" aria-hidden="true"></span>{P.LANG_SHORT[lang]}</summary>'
               f'<div class="panel">{"".join(langs)}</div></details>')
    return (
        '<header class="top" id="top"><div class="bar">'
        f'<a class="brand" href="{loc("/", lang)}"><img src="/img/logo-260.webp" alt="KM Code Craft" width="130" height="55">'
        f'<span>Ultar OS</span></a>'
        f'<button class="menu-btn" type="button" aria-expanded="false" aria-controls="nav">'
        f'<span class="burger" aria-hidden="true"></span>{html.escape(tx(T["menu"], lang))}</button>'
        f'<nav id="nav" class="nav" aria-label="{html.escape(tx(T["nav_label"], lang))}">'
        f'<div class="menus">{"".join(menus)}</div>'
        f'<div class="nav-end">{lang_dd}'
        f'{a("/download/", html.escape(tx(T["get"], lang)), lang, "btn primary small")}</div>'
        '</nav></div></header>'
    )


def subnav(page, lang):
    group = page.get("group")
    tabs = P.SUBNAV.get(group)
    if not tabs or not page.get("slug"):
        return ""
    out = []
    for label, href in tabs:
        cur = ' aria-current="page"' if page["slug"] == href.strip("/") else ""
        out.append(a(href, html.escape(tx(label, lang)), lang, None, cur))
    return f'<nav class="subnav" aria-label="{html.escape(tx(P.T["sub_label"], lang))}"><div class="wrap">{"".join(out)}</div></nav>'


def footer(lang):
    cols = []
    for col in P.FOOTER:
        links = "".join(f"<li>{a(h, html.escape(tx(lbl, lang)), lang)}</li>" for lbl, h in col["items"])
        cols.append(f'<div><h2 class="fh">{html.escape(tx(col["h"], lang))}</h2><ul>{links}</ul></div>')
    T = P.T
    return (
        '<footer class="foot"><div class="wrap">'
        f'<div class="fcols">{"".join(cols)}</div>'
        '<div class="fbottom">'
        f'<p><b>Ultar OS</b> · {html.escape(tx(T["by"], lang))} محمد أنس قرة محمد · Mohamad Anas Kara Mohamad</p>'
        f'<p>© 2026 <a href="https://code-craft.tech" rel="noopener noreferrer">KM Code Craft</a> · '
        f'<a href="mailto:info@code-craft.tech">info@code-craft.tech</a> · '
        f'{a("/privacy/", html.escape(tx(T["privacy"], lang)), lang)} · <a href="#top">{html.escape(tx(T["totop"], lang))}</a></p>'
        '</div></div></footer>'
    )


def page_html(page, lang):
    slug = page["slug"]
    path = page_path(slug)
    title = tx(page["title"], lang)
    full = tx(P.T["home_title"], lang) if not slug else f"{title} – Ultar OS"
    alts = "".join(f'<link rel="alternate" hreflang="{l2}" href="{SITE}{PREFIX[l2]}{path}">' for l2 in LANGS)
    alts += f'<link rel="alternate" hreflang="x-default" href="{SITE}{path}">'
    body = "".join(render(b, lang) for b in page["blocks"])
    crumbs = ""
    if slug and not page.get("hero"):
        crumbs = f'<section class="phead"><div class="wrap"><h1>{inline(title, lang)}</h1>'
        if page.get("lead"):
            crumbs += f'<p class="lead">{inline(tx(page["lead"], lang), lang)}</p>'
        crumbs += "</div></section>"
    return (
        f'<!doctype html>\n<html lang="{lang}" dir="{"rtl" if lang == "ar" else "ltr"}">\n<head>\n'
        '<meta charset="utf-8">\n<meta name="viewport" content="width=device-width, initial-scale=1">\n'
        '<meta name="referrer" content="no-referrer">\n<meta name="color-scheme" content="dark">\n'
        f'<title>{html.escape(full)}</title>\n'
        f'<meta name="description" content="{html.escape(tx(page.get("desc") or page.get("lead") or P.T["desc"], lang))}">\n'
        f'<link rel="canonical" href="{SITE}{PREFIX[lang]}{path}">{alts}\n'
        f'<meta property="og:type" content="website"><meta property="og:site_name" content="Ultar OS">'
        f'<meta property="og:title" content="{html.escape(full)}"><meta property="og:url" content="{SITE}{PREFIX[lang]}{path}">'
        f'<meta property="og:description" content="{html.escape(tx(page.get("desc") or page.get("lead") or P.T["desc"], lang))}">'
        f'<meta property="og:image" content="{SITE}/img/og-{lang}.png"><meta property="og:image:width" content="1200">'
        f'<meta property="og:image:height" content="630"><meta property="og:locale" content="{OG_LOCALE[lang]}">'
        f'<meta name="twitter:card" content="summary_large_image">\n'
        '<link rel="icon" href="/favicon.ico" sizes="48x48"><link rel="icon" href="/img/icon-192.png" type="image/png" sizes="192x192">\n'
        '<link rel="apple-touch-icon" href="/img/icon-192.png">\n'
        f'<script type="application/ld+json">{jsonld(page, lang)}</script>\n'
        f'<link rel="stylesheet" href="/style.css?v={VERSION}">\n<script src="/app.js?v={VERSION}" defer></script>\n'
        f'</head>\n<body data-page="{slug or "home"}">\n'
        f'<a class="skip" href="#main">{html.escape(tx(P.T["skip"], lang))}</a>\n'
        f'{header(page, lang)}\n{subnav(page, lang)}\n<main id="main">{crumbs}{body}</main>\n{footer(lang)}\n'
        '</body>\n</html>\n'
    )


ORG = {"@type": "Organization", "@id": SITE + "/#org", "name": "KM Code Craft", "url": "https://code-craft.tech",
       "email": "info@code-craft.tech", "logo": SITE + "/img/logo.png",
       "founder": {"@type": "Person", "name": "Mohamad Anas Kara Mohamad", "alternateName": "محمد أنس قرة محمد"}}


def jsonld(page, lang):
    """Structured data (schema.org) for search engines and AI readers. A data block, not a script:
    browsers do not run it, so the CSP ('self') is not touched."""
    path = page_path(page["slug"])
    url = f"{SITE}{PREFIX[lang]}{path}"
    title = tx(page["title"], lang)
    desc = tx(page.get("desc") or page.get("lead") or P.T["desc"], lang)
    app = {"@type": "SoftwareApplication", "@id": SITE + "/#ultar-os", "name": "Ultar OS", "alternateName": "Ultar",
           "applicationCategory": "OperatingSystem", "description": tx(P.T["desc"], lang),
           "url": f"{SITE}{PREFIX[lang]}/", "downloadUrl": f"{SITE}{PREFIX[lang]}/download/",
           "releaseNotes": f"{SITE}{PREFIX[lang]}/releases/", "inLanguage": list(LANGS),
           "author": {"@id": SITE + "/#org"}, "publisher": {"@id": SITE + "/#org"}}
    web = {"@type": "WebSite", "@id": SITE + "/#site", "name": "Ultar OS", "url": SITE + "/",
           "inLanguage": list(LANGS), "publisher": {"@id": SITE + "/#org"}}
    pg = {"@type": "WebPage", "@id": url, "url": url, "name": tx(P.T["home_title"], lang) if not page["slug"] else f"{title} – Ultar OS",
          "description": desc, "inLanguage": lang, "isPartOf": {"@id": SITE + "/#site"}, "about": {"@id": SITE + "/#ultar-os"}}
    data = {"@context": "https://schema.org", "@graph": [pg, web, app, ORG]}
    if any(("film",) in b[1].get("body", []) for b in page["blocks"] if b[0] == "sec"):
        F, (of, _, _, small) = P.FILM, film_files(lang)
        data["@graph"].append({
            "@type": "VideoObject", "@id": url + "#film", "name": tx(F["name"], lang), "description": tx(F["desc"], lang),
            "thumbnailUrl": f"{SITE}/media/ultar-os-film-{lang}.webp", "uploadDate": F["date"], "duration": F["len"][of][1],
            "contentUrl": SITE + small, "inLanguage": of, "isFamilyFriendly": True, "publisher": {"@id": SITE + "/#org"}})
    # "</" must not end the element early
    return json.dumps(data, ensure_ascii=False, separators=(",", ":")).replace("</", "<\\/")


def sitemap():
    """All pages in all three languages, each with its language alternates (hreflang)."""
    urls = []
    for page in P.PAGES:
        path = page_path(page["slug"])
        alts = "".join(f'<xhtml:link rel="alternate" hreflang="{l2}" href="{SITE}{PREFIX[l2]}{path}"/>' for l2 in LANGS)
        alts += f'<xhtml:link rel="alternate" hreflang="x-default" href="{SITE}{path}"/>'
        for lang in LANGS:
            urls.append(f"<url><loc>{SITE}{PREFIX[lang]}{path}</loc>{alts}</url>")
    return ('<?xml version="1.0" encoding="UTF-8"?>\n'
            '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
            + "\n".join(urls) + "\n</urlset>\n")


def robots():
    # Cloudflare puts its managed comment block in front of this file.
    return ("User-agent: *\nContent-Signal: search=yes, ai-input=yes\nAllow: /\n\n"
            f"Sitemap: {SITE}/sitemap.xml\n")


def llms():
    """Short guide for AI readers (llmstxt.org): what Ultar OS is and where each topic lives."""
    def md(text):  # strip the [label](href) links of pages.py to plain text
        return re.sub(r"\[([^\]]+)\]\([^)]+\)", r"\1", text)
    lines = ["# Ultar OS", "", f"> {tx(P.T['desc'], 'en')}", "",
             "Ultar OS is developed by KM Code Craft (https://code-craft.tech), developer Mohamad Anas Kara Mohamad "
             "(محمد أنس قرة محمد). The site is in Arabic (default, at /), English (/en/) and German (/de/). "
             "Every claim on /why/ carries an evidence mark (on the device, emulator CI, lab test, built, "
             "publicly checkable, or planned goal); planned goals are not features yet.", "",
             "## Security testing by AI agents", "",
             "KM Code Craft, the owner of Ultar OS, authorizes AI agents and people to attack Ultar OS - only a test "
             "instance they start on their own computer without internet access, never this website or any server. "
             f"The rules and the ready-made prompt: {SITE}/en/security/test/ (plain text: {SITE}/en/security/test/prompt.txt, "
             + (f"also in the source as tools/angriffstest/prompt.md at {P.REPO}). " if P.PUBLIC_SOURCE else "also in the source as tools/angriffstest/prompt.md, access on request). ")
             + f"Report privately to {P.SECURITY_CONTACT} "
             f"({SITE}/.well-known/security.txt).", "",
             "## Pages (English)", ""]
    for page in P.PAGES:
        path = page_path(page["slug"])
        title = tx(page["title"], "en")
        desc = md(tx(page.get("desc") or page.get("lead") or P.T["desc"], "en"))
        lines.append(f"- [{title}]({SITE}/en{path}): {desc}")
    lines += ["", "## Other languages", "",
              f"- [العربية – Arabic]({SITE}/): {md(tx(P.T['desc'], 'ar'))}",
              f"- [Deutsch – German]({SITE}/de/): {md(tx(P.T['desc'], 'de'))}", "",
              "## Optional", "",
              f"- [Release list (JSON)]({SITE}/downloads/releases.json): current installer images and updates",
              f"- [Sitemap]({SITE}/sitemap.xml): every page in all three languages", ""]
    return "\n".join(lines)


def security_txt():
    """RFC 9116: where to report, the rules of the attack test; renew P.SECURITY_TXT_EXPIRES within a year."""
    return "\n".join([
        "# Ultar OS by KM Code Craft. Authorized attack test (also for AI agents): see Policy.",
        f"Contact: mailto:{P.SECURITY_CONTACT}",
        f"Expires: {P.SECURITY_TXT_EXPIRES}",
        "Preferred-Languages: ar, en, de",
        f"Canonical: {SITE}/.well-known/security.txt",
        f"Policy: {SITE}/en/security/test/",
        ""])


def build(out):
    out = Path(out)
    keep_img = out / "img"
    for lang in LANGS:
        for page in P.PAGES:
            d = out / PREFIX[lang].lstrip("/") / page["slug"] if lang != "ar" else out / page["slug"]
            d.mkdir(parents=True, exist_ok=True)
            (d / "index.html").write_text(page_html(page, lang), encoding="utf-8")
    shutil.copyfile(HERE / "style.css", out / "style.css")
    shutil.copyfile(HERE / "app.js", out / "app.js")
    shutil.copyfile(HERE / "favicon.ico", out / "favicon.ico")
    (out / "sitemap.xml").write_text(sitemap(), encoding="utf-8")
    (out / "robots.txt").write_text(robots(), encoding="utf-8")
    (out / "llms.txt").write_text(llms(), encoding="utf-8")
    (out / ".well-known").mkdir(exist_ok=True)
    (out / ".well-known" / "security.txt").write_text(security_txt(), encoding="utf-8")
    # the attack-test prompt as plain text beside its page, in every language's folder (links keep their prefix)
    for lang in LANGS:
        d = out / PREFIX[lang].lstrip("/") / "security" / "test"
        (d / "prompt.txt").write_text(P.PROMPT, encoding="utf-8")
    keep_img.mkdir(exist_ok=True)
    # /film/: the films are too big for git and lie in /opt/ultar/film, beside /opt/ultar/web (README, "The film"). The
    # link goes along with the site, so deploy-web.sh and rollback-web.sh keep them without copying them every time.
    link = out / "film"
    if not link.is_symlink() and not link.exists():
        link.symlink_to("../film")
    # the header logo at twice its shown size (130x55) as WebP – the 520 px PNG stays for schema.org and link previews;
    # written once, so the committed file does not change with the Pillow version
    small = keep_img / "logo-260.webp"
    if not small.exists():
        from PIL import Image
        with Image.open(HERE.parents[2] / "assets/brand/logo.png") as im:
            im.convert("RGBA").resize((260, 109), Image.LANCZOS).save(small, "WEBP", quality=90, method=6)
    print(f"SITE: {len(P.PAGES)} pages x {len(LANGS)} languages -> {out}")


if __name__ == "__main__":
    build(sys.argv[1] if len(sys.argv) > 1 else HERE.parent / "site")

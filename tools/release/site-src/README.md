# Website ultar.code-craft.tech

Structure (like a product site): Products (Desktop, Server, Kernel, Mesh, Helper, Store, Security architecture,
Hardware, Developers; Phone only as experimental) · Why Ultar (`/why/`) · Organizations (`/enterprise/`) · Get Ultar (`/download/…`, `/releases/`) · Guides
(`/install/…`, `/update/`) · Help (`/support/`, `/account/`) · News · About. Arabic at `/`, English at `/en/`, German
at `/de/`. `docs/archiv/homepage/ultar-os.{ar,en,de}.md` is an older short template; since WEB-12 the site says it differently.

* Texts: `pages.py` (Arabic first, then English and German; only what is true today).
* Evidence marks: every claim on `/why/` and the strength cards carries one – `{{dev}}` on the device,
  `{{ci}}` emulator CI, `{{lab}}` unit tests/Linux, `{{built}}`, `{{pub}}` publicly checkable, `{{goal}}` planned.
* Comparisons with other systems (owner decision 2026-12-10): only on `/why/`, only with evidence for the Ultar
  side and a fair column for the others (say where they are equal or ahead); what is not measured is a goal.
  Sizes or speeds of other systems only when checked from the vendor's own source, with the date.
* Voice (owner, 2026-12-25, WEB-12): the reader's everyday life first, technology and evidence below it. Slogan
  "حاسوب يقف في صفّك." / "A computer that is on your side." / "Ein Computer, der auf Ihrer Seite steht." Short sentences,
  one thought each; full stop, then the evidence mark. Names of buttons and menus exactly as the system shows them.
  Arabic speaks to one person, on `/enterprise/` to several; German says "Sie". A mark `{{dev}}` needs the date, and
  "laboratory image" when it was one. Never "free of charge": the owner has not decided on a price.
  Before a feature goes on the site, look it up in the code of the published **desktop** edition: which apps are in it
  (`tools/vm/system-apps.sh`; documents and workbooks are Ultar Office there, the small apps `doc` and `sheet` are the
  phone's) and what is on or off by default (`system/core/ultar-settingsd/src/seed`).
* Release 1 (owner decision 2026-12-19): no maturity page and no lists of what is missing; the end of `pages.py` drops
  those sections, the beta note and the goals. Since WEB-12 it rewrites nothing any more: write a text the way it should
  appear. The newest entries of `NEWS` stand after that filter. Open items stay in `docs/OFFEN-PLAN.md`.
* `("evlegend", kinds)` explains the evidence marks; name the kinds the page uses.
* `whole()` in `sitegen.py` keeps dates, "7 200" and ranges on one line. In Arabic it also keeps dates, sizes, "7-Zip",
  "C/C++" and file endings such as `.docx` in left-to-right order; paths and commands go into backticks.
* Three-column cards (`.cards.c3`) fill the row: a single last card takes the full width.
* Build: `python3 tools/release/site-src/sitegen.py` → `tools/release/site/` (commit the output).
* Diagrams: `diagrams.py` writes inline SVG (layers, chain, mesh, helper, maturity, road) per language; Arabic is
  mirrored. Styles are classes in `style.css` (`.dg …`), no inline styles.
* Dynamic parts (`app.js`): release lists from `/downloads/releases.json` (files sorted into desktop/server, phone,
  VM by name), newest network update from `/v1/update/latest`. No inline scripts or styles (CSP `'self'`).
* Pictures: `python3 tools/release/site-src/shots.py [--qemu DIR]` → `site/img/shots/*.webp`, `shots.json` (sizes)
  and the link previews `site/img/og-{ar,en,de}.png` (1200×630; slogan and start menu). Test renders come from
  `platform/ultar-desktop/tests/snapshots` and `apps/ultar-settings/tests/snapshots`. `--qemu DIR` adds real
  screens of the system in QEMU (`qemu-*`): DIR is `out/vmware` of the CI artifact `vmware-input-logs-1` or `-2`
  (uploaded only when that job is not green; current pictures: `tools/vm/vmware-input-e2e.sh` with `INPUT_RUNS=usb` on the build machine "server" from `main` f27261d, 2026-12-20, `VMWARE-INPUT-E2E: ALLES OK`).
* Animations: `video/<name>.html` with `window.render(t)`, `window.DUR` and `window.POSTER`; shared look and
  parts (laptop, captions, end card) in `video/common.css` and `video/common.js`. `verbund` (device mesh: pair,
  hand on, the target asks, relay; 28 s) and `werkstatt` (helper builds: a flow from one sentence, a spreadsheet
  becomes the plan of an app, goals; 33 s). UI texts are the system's own strings.
  `node tools/release/site-src/video/render.js <name> [ar en de]` draws every frame (Playwright) and encodes
  `site/media/<name>-<lang>.{webm,mp4}` (1080p) and the poster `.webp` (~1.5 min per language). Block
  `("video", name, caption, ev)` or `"video"` in a split; muted, looping, with controls; `app.js` stops it for
  reduced motion.
* The film (start page, block `("film",)`, data in `FILM` of `pages.py`): spoken in Arabic and in English; German shows
  the English film with subtitles switched on. Nothing is loaded before the first click. Posters
  `site/media/ultar-os-film-{ar,en,de}.webp` and subtitles `ultar-os-film-<version>.<language>.vtt` are in git, the films
  are not (six files, about 300 MB): they lie on the VPS in `/opt/ultar/film/` and come from
  `https://code-craft.tech/ultar-film/`, which points straight to the VPS. `ultar.code-craft.tech` runs through Cloudflare,
  whose cache is not meant for videos. On the VPS: snippet `ultar-film.conf` (in the server block of `code-craft.tech`,
  `sites-available/codecraft.conf`; `…/ultar-film/download/` sends the same files as a download) and
  `media-src 'self' https://code-craft.tech` in `ultar-headers.conf`; `.vtt` goes out as `text/vtt` (`ultar.conf`). Per
  version (`ar`, `en`): `ultar-os-film-<version>-1080p.mp4` (AV1, 10 bit), `-1080p-h264.mp4` (large screens without AV1),
  `-720p.mp4` (phones, download). New film: copy the files, raise `FILM["v"]` (caches), correct length, size and chapter starts.
* Search engines and AI readers: every page carries schema.org JSON-LD (WebPage, WebSite, SoftwareApplication
  `#ultar-os`, Organization `#org`; the start page also VideoObject `#film`); `sitemap.xml` (all pages × 3 languages with hreflang), `robots.txt` (sitemap,
  `Content-Signal: search=yes, ai-input=yes`; Cloudflare puts its managed comment block in front) and `llms.txt`
  are written by `sitegen.py`. `app.js` never redirects crawlers from `/` to `/en/` or `/de/`, so the Arabic home
  is indexed too. Bump `ASSET_VERSION` in `pages.py` when `app.js` or `style.css` change.
* Phones: every page must fit 360 px without sideways scrolling. Grids that hold `pre` need `minmax(0,1fr)`;
  under 640 px tables turn into one card per row (each cell shows its column name from `data-label`), diagrams
  keep their width and show a "swipe" hint, `pre` wraps. In Arabic texts write `VT‑d`, `Wi‑Fi`, `USB‑C`,
  `SHA‑256` with U+2011 so they do not break at the hyphen. Check with Playwright at 360 and 390 px.
* Android app (WEB-10, WEB-11): `/download/phone/#android` always offers the newest version. `app.js` reads version, size
  and SHA-256 from `/downloads/ultar-android.json`, the list installed apps look at as well; without scripts the button
  leads to 0.3.1, which updates itself (keep that file). List and files lie only in `downloads/` on the VPS and are written
  by `tools/veroeffentlichen.py` of the repository `ultar-android-app`: a new version needs no change here.
* Deploy: unchanged – `tools/release/vps/deploy-web.sh tools/release/site` on the VPS (keeps `downloads/` and `store/`; the
  films lie outside the site).
* Account/portal: no link to the customer portal yet.
* Attack test (OFFEN-PLAN AT-1, `docs/archiv/integration/angriffstest.md`): `/security/test/` shows the prompt of
  `tools/angriffstest/prompt.md`; `sitegen.py` writes it as `prompt.txt` into each language's `security/test/` and
  writes `/.well-known/security.txt` (RFC 9116; renew `SECURITY_TXT_EXPIRES` in `pages.py` before it expires).
  `/why/#vergleich` appears only when `vergleich.json` (from the artifact `vergleich` of `.github/workflows/vergleich.yml`)
  lies here – nothing on the page without a measurement behind it.
* Positioning (owner, master prompt 2026-12-20, WEB-9): independent OS, desktop and server first, secure local AI as
  the third product line; the phone page offers the Android app and labels the phone interface experimental. Opening
  message since WEB-12: the slogan above. No invented customers, certifications, audits or partners.
* `/security/` is the security architecture: boot, kernel, isolation, drivers (diagram `drivers`), updates, keys,
  data, communication, evidence matrix. Every line has its evidence mark; limits stand under the function
  ("Limits/Grenzen" notes), not on a list of open items. The Release 1 filter at the end of `pages.py` drops German
  texts that contain "noch nicht", "geplant", "in Arbeit" and the like – write limits as "nicht belegt",
  "nicht geprüft" or "ausstehend", or they vanish in all three languages.
* `/enterprise/`: three questions, architecture in brief, evaluation (demo, evaluation build, security contact –
  `mailto:` with subject, only `info@code-craft.tech`), evidence on request, tested hardware, buyer questions.
* `app.js` lists stable releases before test channels, hides empty notes (`-`), shows sizes in decimal MB (as the
  texts do) and links each release to `/install/verify/`.
* Header: the menu folds into the menu button below 1320 px (German labels need the room).
* Colours (WEB-9, 2026-12-20): the site uses the system's own dark theme "Noir" from `design/tokens.toml`
  (`ground` #0B0D11, `surface` #14171D, `raised` #1B1F27, `line` #262B35, `text` #ECEEF2, `accent` #D4A72C, `info`, `success`,
  `warning`, `danger`), so pages and screenshots look alike; the link previews in `shots.py` and the animations in `video/` use the same values. Change
  them together with the tokens.
* Source access (owner, 2026-12-20): access to the repository is given on request. `PUBLIC_SOURCE` at the end of
  `pages.py` is `False`: GitHub links become text, GitHub buttons a mail request, and `_GH_TEXT` rewrites the sentences
  about a public repository (keyed by the exact German text, so change both together).

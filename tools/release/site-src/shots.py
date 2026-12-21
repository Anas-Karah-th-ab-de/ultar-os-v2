#!/usr/bin/env python3
"""Pictures for ultar.code-craft.tech: screenshots and the preview images for sharing.

Two kinds of screenshots, both real, none drawn by hand:
* renders of the interface software (its automatic test images, Arabic and English) from
  platform/ultar-desktop, apps/ultar-settings – cropped to the part a page talks about;
* screens of the running system in QEMU, taken by the CI job `vmware-input` (Arabic only; the job
  uploads its PNGs in the artifacts `vmware-input-logs-1` and `-2` when it does not finish green). Pass the
  unpacked `out/vmware` folder of such an artifact with --qemu; without it those pictures are kept.

Writes tools/release/site/img/shots/*.webp, the sizes into site-src/shots.json (sitegen.py reads
them for width/height) and tools/release/site/img/og-{ar,en,de}.png (1200 x 630, for link previews).

    python3 tools/release/site-src/shots.py [--qemu DIR]
"""
import argparse
import json
from pathlib import Path

from PIL import Image, ImageDraw, ImageFilter, ImageFont

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
OUT = HERE.parent / "site" / "img"
SHOTS = OUT / "shots"
SIZES = HERE / "shots.json"

DESK = ROOT / "platform/ultar-desktop/tests/snapshots"
SETS = ROOT / "apps/ultar-settings/tests/snapshots"

# name -> (folder, file pattern with {l} = ar|en, crop box or None)
RENDERS = {
    "helper": (DESK, "helper-steps-{l}-dark.png", (900, 232, 1440, 852)),
    "handoff-dlg": (DESK, "dialog-handoff-{l}-dark.png", (480, 307, 960, 668)),
    "mesh-set": (SETS, "mesh-cards-{l}-dark.png", None),
    "assistant-set": (SETS, "area-assistant-{l}-dark.png", None),
    "drivers-set": (SETS, "area-drivers-{l}-dark.png", None),
}

# name -> file in the CI folder (input-usb-1-*.png: 1280 x 800, Arabic)
QEMU = {
    "qemu-lock": "input-usb-1-relocked.png",
    "qemu-signin": "input-usb-1-lang-after.png",
    "qemu-settings": "input-usb-1-app-settings.png",
    "qemu-privacy": "input-usb-1-settings-page-privacy.png",
    "qemu-drivers": "input-usb-1-settings-page-drivers.png",
    "qemu-files": "input-usb-1-list-grid.png",
    "qemu-phone": "input-usb-1-app-phone.png",
    "qemu-a11y": "input-usb-1-a11y-large.png",
}

FONTS = ROOT / "assets/fonts"


def webp(im, path):
    im.convert("RGB").save(path, "WEBP", quality=86, method=6)
    return list(im.size)


def font(name, size):
    return ImageFont.truetype(str(FONTS / name), size)


def og_image(lang, shot, out):
    """Link preview: logo, name, one line, a real screen of the system."""
    W, H = 1200, 630
    im = Image.new("RGB", (W, H), (11, 13, 17))
    glow = Image.new("L", (W, H), 0)
    ImageDraw.Draw(glow).ellipse((-200, -420, 900, 380), fill=70)
    glow = glow.filter(ImageFilter.GaussianBlur(120))
    im.paste(Image.new("RGB", (W, H), (212, 167, 44)), (0, 0), glow)
    d = ImageDraw.Draw(im)
    rtl = lang == "ar"  # the Arabic fonts have no Latin letters: Arabic lines stay in Arabic script
    texts = {
        "ar": ("نظام تشغيل مستقل، وأمان قابل للتحقق", "نواة خاصة، وتطبيقات وتعريفات معزولة، وإقلاع وتحديثات موقّعة", "الإصدار 1، 0.9.9"),
        "en": ("Independent operating system. Verifiable security.", "Own kernel in Rust · isolated apps and drivers · signed boot and updates", "Release 1 · 0.9.9"),
        "de": ("Unabhängiges Betriebssystem. Nachprüfbare Sicherheit.", "Eigener Kern in Rust · abgeschottete Apps und Treiber · signierter Start und Updates", "Release 1 · 0.9.9"),
    }[lang]
    head = font("NotoKufiArabic-Bold.ttf" if rtl else "NotoSans-Bold.ttf", 38 if rtl else 32)
    body = font("NotoSansArabic-Regular.ttf" if rtl else "NotoSans-Regular.ttf", 24)
    name = font("NotoSans-Bold.ttf", 64)
    small = font("NotoSansArabic-Bold.ttf" if rtl else "NotoSans-SemiBold.ttf", 22)
    direction = {"direction": "rtl", "language": "ar"} if rtl else {}

    # screen on the far side, text on the start side
    pic = Image.open(shot).convert("RGB")
    pw = 600
    pic = pic.resize((pw, int(pic.height * pw / pic.width)), Image.LANCZOS)
    px = 40 if rtl else W - pw - 40
    py = (H - pic.height) // 2 + 40
    mask = Image.new("L", pic.size, 0)
    ImageDraw.Draw(mask).rounded_rectangle((0, 0, pic.width - 1, pic.height - 1), 16, fill=255)
    im.paste(pic, (px, py), mask)
    d.rounded_rectangle((px - 1, py - 1, px + pic.width, py + pic.height), 16, outline=(38, 43, 53), width=2)

    logo = Image.open(ROOT / "assets/brand/logo.png")
    logo = logo.resize((208, int(logo.height * 208 / logo.width)), Image.LANCZOS)
    tx0, tx1 = (W - 60, 680) if rtl else (60, 540)  # start edge, end edge of the text column
    lx = tx0 - logo.width if rtl else tx0
    im.paste(logo, (lx, 58), logo)

    def line(y, text, f, fill, width):
        words, rows, cur = text.split(" "), [], ""
        for w in words:
            t = (cur + " " + w).strip()
            if d.textlength(t, font=f, **direction) <= width:
                cur = t
            else:
                rows.append(cur)
                cur = w
        rows.append(cur)
        for r in rows:
            w = d.textlength(r, font=f, **direction)
            x = tx0 - w if rtl else tx0
            d.text((x, y), r, font=f, fill=fill, **direction)
            y += int(f.size * 1.45)
        return y

    colw = abs(tx0 - tx1)
    y = line(170, "Ultar OS", name, (236, 238, 242), colw)
    y = line(y + 6, texts[0], head, (221, 181, 74), colw)
    y = line(y + 10, texts[1], body, (154, 161, 173), colw)
    tag = texts[2]
    tw = d.textlength(tag, font=small, **direction)
    bx = tx0 - tw - 36 if rtl else tx0
    by = H - 92
    d.rounded_rectangle((bx, by, bx + tw + 36, by + 44), 22, outline=(212, 167, 44), width=2)
    d.text((bx + 18, by + 7), tag, font=small, fill=(221, 181, 74), **direction)
    im.save(out, "PNG", optimize=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--qemu", help="unpacked out/vmware folder of a vmware-input-logs-<n> artifact")
    args = ap.parse_args()
    SHOTS.mkdir(parents=True, exist_ok=True)
    sizes = json.loads(SIZES.read_text()) if SIZES.exists() else {}
    for name, (folder, pat, box) in RENDERS.items():
        for lang in ("ar", "en"):
            box = RENDERS[name][2]
            im = Image.open(folder / pat.format(l=lang))
            if box:
                if lang == "ar":  # the Arabic interface is mirrored: the same part sits on the other side
                    box = (im.width - box[2], box[1], im.width - box[0], box[3])
                im = im.crop(box)
            sizes[name] = webp(im, SHOTS / f"{name}-{lang}.webp")
    if args.qemu:
        src = Path(args.qemu)
        for name, f in QEMU.items():
            sizes[name] = webp(Image.open(src / f), SHOTS / f"{name}-ar.webp")
    for lang in ("ar", "en", "de"):
        og_image(lang, SHOTS / "qemu-settings-ar.webp", OUT / f"og-{lang}.png")
    SIZES.write_text(json.dumps(dict(sorted(sizes.items())), indent=1) + "\n")
    print(f"SHOTS: {len(sizes)} pictures, 3 previews -> {OUT}")


if __name__ == "__main__":
    main()

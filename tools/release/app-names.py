#!/usr/bin/env python3
"""The names of an app for its signed manifest (docs/archiv/APP-RULES.md §3): the `name` of a manifest is a text key of the
app's own catalogues (locales/<language>.ftl), which nobody but the app reads. The launcher names an app in its
questions (install, remove, back to the version before) with the words this tool puts beside the key.

  app-names.py <app directory>    reads a manifest from standard input and writes it with
                                  `names = { ar = "…", en = "…" }` in its table [form]; a manifest that has
                                  names, and an app whose catalogues do not know the key, pass as they are
  app-names.py --selbsttest
"""
import json
import pathlib
import re
import sys
import tempfile

TABLE = re.compile(r"^\s*\[")


def head(lines):
    """The number of lines before the first table."""
    return next((i for i, line in enumerate(lines) if TABLE.match(line)), len(lines))


def key_of(text):
    """The text key in the head of a manifest."""
    lines = text.split("\n")
    for line in lines[:head(lines)]:
        m = re.match(r'^\s*name\s*=\s*"([^"]*)"', line)
        if m:
            return m.group(1)
    return None


def names_of(app, keys):
    """{language: name} from the catalogues of the app directory `app`, by the first key each one knows."""
    names = {}
    for catalogue in sorted((app / "locales").glob("*.ftl")):
        texts = dict(line.split(" = ", 1) for line in catalogue.read_text(encoding="utf-8").split("\n")
                     if " = " in line and not line.startswith(("#", " ")))
        name = next((texts[k].strip() for k in keys if k in texts), "")
        if name and "{" not in name:
            names[catalogue.stem] = name
    return names


def with_names(text, app):
    """The manifest `text` with the names of the app directory `app`."""
    own = app / "ultar-app.toml"
    keys = [key_of(text), key_of(own.read_text(encoding="utf-8")) if own.is_file() else None]
    names = names_of(app, [k for k in keys if k])
    lines = text.rstrip("\n").split("\n")
    form = next((i for i, line in enumerate(lines) if re.match(r"^\s*\[form\]\s*(#.*)?$", line)), None)
    if form is not None:
        inside = lines[form + 1:form + 1 + head(lines[form + 1:])]
        if any(re.match(r"^\s*names\s*=", line) for line in inside):
            return text
    if not names or re.search(r"^\s*\[form\.names\]", text, re.M):
        return text
    pairs = ", ".join(f"{json.dumps(k) if '-' in k else k} = {json.dumps(v, ensure_ascii=False)}"
                      for k, v in sorted(names.items()))
    line = f"names       = {{ {pairs} }}"
    if form is None:
        lines += ["", "[form]", line]
    else:
        lines.insert(form + 1, line)
    return "\n".join(lines) + "\n"


def selbsttest():
    """A manifest with and without [form], names that are there, an unknown key, and the apps of this repository."""
    import tomllib
    with tempfile.TemporaryDirectory() as t:
        app = pathlib.Path(t)
        (app / "locales").mkdir()
        (app / "locales/ar.ftl").write_text("app.x.name = محرر\n", encoding="utf-8")
        (app / "locales/en.ftl").write_text('# app.x.name = No\napp.x.name = An "Editor"\n', encoding="utf-8")
        (app / "locales/pt-BR.ftl").write_text("app.x.name = Editor\napp.x.desc = x\n", encoding="utf-8")
        want = {"ar": "محرر", "en": 'An "Editor"', "pt-BR": "Editor"}
        plain = 'id = "x"\nname = "app.x.name"  # key\n\n[limits]\nmemory_mb = 1\n'
        assert tomllib.loads(with_names(plain, app)) == {**tomllib.loads(plain), "form": {"names": want}}
        form = plain + '[form]   # where\nmodes = ["mobile"]\n[open]\nschemes = ["x"]\n'
        done = with_names(form, app)
        assert tomllib.loads(done)["form"] == {"modes": ["mobile"], "names": want}, done
        assert with_names(done, app) == done
        other = plain.replace("app.x.name", "app.y.name")
        assert with_names(other, app) == other
        # the image's manifests name a key of their own making: then the app's own counts
        (app / "ultar-app.toml").write_text(plain, encoding="utf-8")
        assert tomllib.loads(with_names(other, app))["form"]["names"] == want
    root = pathlib.Path(__file__).resolve().parents[2]
    apps = sorted(root.glob("apps/*/ultar-app.toml")) + [root / "external/ibis-office/host/ultar-app.toml"]
    assert len(apps) > 15
    for manifest in apps:
        done = tomllib.loads(with_names(manifest.read_text(encoding="utf-8"), manifest.parent))
        missing = {"ar", "de", "en"} - done.get("form", {}).get("names", {}).keys()
        assert not missing, f"{manifest}: no name in {sorted(missing)}"
    print(f"APP-NAMEN: ALLES OK ({len(apps)} apps)")


if __name__ == "__main__":
    if sys.argv[1:] == ["--selbsttest"]:
        selbsttest()
    elif len(sys.argv) == 2 and pathlib.Path(sys.argv[1]).is_dir():
        sys.stdout.write(with_names(sys.stdin.read(), pathlib.Path(sys.argv[1])))
    else:
        sys.exit(__doc__)

#!/usr/bin/env python3
"""Helper of make-rust-toolchain.sh: the app SDK of the Code-Werkstatt.

  sdk-crates.py <crate>...            reads `cargo metadata` on stdin, prints the repository
                                      folders of the crates and of their path dependencies
  sdk-crates.py --copy <dir> <dest>   copies a crate without target/, tests/, benches/, examples/
                                      and drops its dev-dependencies, tests, benches, examples; the
                                      catalogs of other crates that it shows too come along
  sdk-crates.py --workspace <file> <dir>...   writes the SDK's workspace manifest
  sdk-crates.py --app <file>          writes the manifest of the template app (for `cargo vendor`)
"""
import json
import os
import re
import shutil
import sys

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), '..', '..'))
# `ultar_i18n::part!("ultar-settingsd", "../ultar-settingsd/locales")`: texts of a crate that need not be in the SDK itself
CATALOG = re.compile(r'\bpart!\(\s*"[^"]*",\s*"(\.\./[^"]+)"\s*\)')
DROP = re.compile(r'^\[(dev-dependencies|target\..*\.dev-dependencies|\[test\]|\[bench\]|\[example\])\]')


def crates(names):
    meta = json.load(sys.stdin)
    by_name = {p['name']: p for p in meta['packages']}
    seen, todo = {}, list(names)
    while todo:
        name = todo.pop()
        if name in seen:
            continue
        pkg = by_name[name]
        seen[name] = os.path.relpath(os.path.dirname(pkg['manifest_path']), ROOT)
        todo += [d['name'] for d in pkg['dependencies'] if d.get('path') and d['kind'] in (None, 'build')]
    print('\n'.join(sorted(seen.values())))


def strip(manifest):
    out, skipping = [], False
    for line in open(manifest, encoding='utf-8'):
        if line.startswith('['):
            skipping = bool(DROP.match(line.strip()))
        if not skipping:
            out.append(line)
    open(manifest, 'w', encoding='utf-8').write(''.join(out))


def copy(src, dest):
    skip = shutil.ignore_patterns('target', 'tests', 'benches', 'examples')
    # (the folder may be there already, with the catalogs that another crate shows)
    shutil.copytree(os.path.join(ROOT, src), dest, ignore=skip, dirs_exist_ok=True)
    strip(os.path.join(dest, 'Cargo.toml'))
    for folder, _, files in os.walk(os.path.join(dest, 'src')):
        for name in files:
            text = open(os.path.join(folder, name), encoding='utf-8').read() if name.endswith('.rs') else ''
            for at in CATALOG.findall(text):
                there = os.path.normpath(os.path.join(dest, at))
                shutil.copytree(os.path.join(ROOT, src, at), there, dirs_exist_ok=True)


def workspace(path, members):
    root = open(os.path.join(ROOT, 'Cargo.toml'), encoding='utf-8').read()
    package = re.search(r'^\[workspace\.package\]\n(.*?)(?=^\[)', root, re.S | re.M).group(1)
    body = '# The app SDK of the Code-Werkstatt (tools/werkstatt/make-rust-toolchain.sh).\n'
    body += '[workspace]\nresolver = "2"\nmembers = [\n' + ''.join('  "%s",\n' % m for m in members) + ']\n\n'
    body += '[workspace.package]\n' + package
    open(path, 'w', encoding='utf-8').write(body)


APP = '''[package]
name = "werkstatt-app"
version = "0.0.0"
edition = "2021"
publish = false

[lib]
name = "logik"
path = "src/lib.rs"

[[bin]]
name = "app"
path = "src/main.rs"

[dependencies]
serde = { version = "1", features = ["derive"] }
serde_json = "1"
ultar-i18n = { path = "../system/core/ultar-i18n" }
ultar-ui = { path = "../platform/ultar-ui", default-features = false }
ultar-surface = { path = "../platform/ultar-surface" }
'''

if __name__ == '__main__':
    args = sys.argv[1:]
    if args[0] == '--copy':
        copy(args[1], args[2])
    elif args[0] == '--strip':
        strip(args[1])
    elif args[0] == '--workspace':
        workspace(args[1], args[2:])
    elif args[0] == '--app':
        open(args[1], 'w', encoding='utf-8').write(APP)
    else:
        crates(args)

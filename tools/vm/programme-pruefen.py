#!/usr/bin/env python3
"""Every program that something in the finished system image names is in the image, and it trusts nobody else's key.

  programme-pruefen.py <tree | system.ext4> [--ohne <program>]… [--schluessel <file>]
                                                exit code 1 and one line for each that is missing or does not belong there
  programme-pruefen.py --selbsttest

Files starts `ultar-unrar` beside itself, and until 25.12.2026 no image had it: on every device each .rar was "not there",
while the gate APPS had put the program there by hand. So tools/vm/make-vmware.sh looks at what it built:

  configuration   the paths below /bin, /sbin, /usr/bin, /usr/sbin and /usr/lib/ultar in etc/ultar/**/*.toml and in the
                  manifests of the system apps (usr/lib/ultar/apps/*.uap)
  programs        the names of this repository's own programs (every binary of the workspace) inside the programs of the image:
                  one that is named there and is not in the image is missing, unless NOT_STARTED says why it only is a word

--ohne: a program this image leaves out on purpose (make-vmware.sh: OHNE_VERBUND, TREE_ONLY).

Whoever signs with a key that lies in etc/ultar/trusted-keys or etc/ultar/update-keys installs programs, model packs or updates on
every device. So only the repository's own keys lie there; the throw-away keys of a test stay in what the test makes for itself
(tools/geraet-lebenszyklus/paket.sh). --schluessel: the system key this build was given (make-vmware.sh, SYSTEM_KEY_PUB)."""
import json
import os
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
PLACES = ('bin', 'sbin', 'usr/bin', 'usr/sbin', 'usr/lib/ultar')
PATH = re.compile(rb'(?<![\w/.-])/(?:usr/)?(?:s?bin|lib/ultar)/[\w./+-]*[\w+-]')
# named by a program of the image that does not start it, or only where it is there
NOT_STARTED = {
    'uapp': 'part of other words',
    'zelle': 'a German word, and part of others',
    'udrv': 'usage line of the driver signing tool, in the catalogue all programs share',
    'uupdate-sign': 'usage line of the update signing tool, in the same catalogue',
    'ultar-check': 'comment of that catalogue: a check of the CI',
    'ultar-i18n': 'usage line of the language pack tool, in the same catalogue',
    'ultar-i18n-check': 'comment of that catalogue: a check of the CI',
    'ultar-modelpack': 'ultar-modeld: who made a pack of a model',
    'ultar-infer': 'ultar-llm: its own way of computing, a library of the same name as the tool, and its help is its source',
    'ultar-compat': 'ultar-init starts it where the old Linux base has it (start.rs, COMPAT_BIN)',
    'ultar-ctl': 'ultar-init, ultar-sshd: the control tool of the old Linux base',
    'ultar-shell': 'ultar-init, rescue.rs: a program of the old Linux base it ends when it hangs',
}
KEY_FOLDERS = ('etc/ultar/trusted-keys', 'etc/ultar/update-keys')
KEYS = {'README.md', 'km-code-craft.ed25519', 'revoked.list', 'system/km-code-craft.ed25519'}, \
    {'README', 'km-code-craft.ed25519', 'wurzel/ultar.ed25519'}
# the shells of the two editions: an image has one of them
SHELLS = ('ultar-desktop', 'ultar-mobile')


def own_programs():
    """The names of the programs this workspace builds, those of its crates, and the programs of each shell."""
    said = subprocess.run(['cargo', 'metadata', '--no-deps', '--format-version', '1', '--offline'], cwd=ROOT, check=True,
                          capture_output=True).stdout
    bins = {p['name']: {t['name'] for t in p['targets'] if 'bin' in t['kind']} for p in json.loads(said)['packages']}
    return set().union(*bins.values()), set(bins), [bins.get(shell, set()) for shell in SHELLS]


def read(path):
    with open(path, 'rb') as f:
        return f.read()


def files(tree, below):
    for folder, _, names in os.walk(os.path.join(tree, below)):
        for name in names:
            path = os.path.join(folder, name)
            if os.path.isfile(path) and not os.path.islink(path):
                yield path


def configuration(tree):
    """(who names it, the path) for each path of a program in the configuration."""
    said = [(p, read(p)) for p in files(tree, 'etc/ultar') if p.endswith('.toml')]
    for package in files(tree, 'usr/lib/ultar/apps'):
        with tarfile.open(package) as t:
            said += [(package, t.extractfile(m).read()) for m in t if m.name.endswith('ultar-manifest.toml')]
    for who, text in said:
        for path in PATH.findall(re.sub(rb'(?m)^\s*#.*$', b'', text)):
            yield os.path.relpath(who, tree), path.decode()


def missing(tree, own, crates, shells=(), left_out=()):
    out = []
    # the longest name first (`ultar-netd` is not `ultar-net`); a name before a slash is the folder of a source file
    word = re.compile(b'(%s)(/?)' % b'|'.join(re.escape(n.encode()) for n in sorted(own | crates, key=len, reverse=True)))
    for who, path in configuration(tree):
        if not os.path.lexists(tree + path) and os.path.basename(path) not in left_out:
            out.append(f'{path}: named in {who}')
    programs = [p for place in PLACES for p in files(tree, place) if read(p)[:4] == b'\x7fELF' or os.access(p, os.X_OK)]
    there = {os.path.basename(p) for p in programs}
    gone = own - there - set(NOT_STARTED) - set(left_out)
    if any(shell & there for shell in shells):
        gone -= set().union(*(shell for shell in shells if not shell & there))
    for path in programs:
        named = {name.decode() for name, folder in word.findall(read(path)) if not folder}
        out += [f'{name}: named in {os.path.relpath(path, tree)}' for name in gone & named]
    return sorted(set(out))


def strange_keys(tree, given=()):
    """The files of the key folders that are not the repository's own, by name and content (`given`: contents that may stand
    for a key of that name)."""
    out = []
    for folder, names in zip(KEY_FOLDERS, KEYS):
        for path in files(tree, folder):
            name = os.path.relpath(path, os.path.join(tree, folder))
            if name not in names or read(path) not in (read(os.path.join(ROOT, 'rootfs', folder, name)), *given):
                out.append(f'{folder}/{name}')
    return sorted(out)


def unpacked(image, to):
    """The parts of an ext4 image that are looked at, as a tree."""
    for part in ('etc', 'usr/lib', 'usr'):
        os.makedirs(os.path.join(to, part), exist_ok=True)
    for path, place in (('/etc/ultar', 'etc'), ('/usr/bin', 'usr'), ('/usr/lib/ultar', 'usr/lib'), ('/sbin', ''), ('/bin', '')):
        subprocess.run(['debugfs', '-R', f'rdump {path} {os.path.join(to, place)}', image], capture_output=True, check=True)


def main():
    if sys.argv[1:] == ['--selbsttest']:
        return selbsttest()
    what, options = sys.argv[1], list(zip(sys.argv[2::2], sys.argv[3::2]))
    left_out = {value for name, value in options if name == '--ohne'}
    given = [read(value) for name, value in options if name == '--schluessel']
    with tempfile.TemporaryDirectory() as to:
        if os.path.isfile(what):
            unpacked(what, to)
            what = to
        found = ['missing in the image: ' + line for line in missing(what, *own_programs(), left_out)]
        found += ['trusted, but no key of this repository: ' + line for line in strange_keys(what, given)]
    print('\n'.join(found) or 'every program the image names is in it, and it trusts only the keys of this repository')
    return 1 if found else 0


def selbsttest():
    """A small tree: whole, without a service's program, without a helper of a program."""
    names = {'ultar-files', 'ultar-unrar', 'ultar-busd', 'ultar-bus', 'ultar-extra'}, {'ultar-look', 'ultar-files'}
    with tempfile.TemporaryDirectory() as tree:
        def put(path, text):
            os.makedirs(os.path.dirname(os.path.join(tree, path)), exist_ok=True)
            with open(os.path.join(tree, path), 'wb') as f:
                f.write(text)
        put('etc/ultar/services/bus.toml', b'# not /usr/bin/ultar-none\nexec = "/usr/bin/ultar-busd"\n')
        put('usr/bin/ultar-busd', b'\x7fELF core/ultar-extra/src/lib.rs, beside ultar-busd')
        put('usr/bin/ultar-files', b'\x7fELF...listultar-unrarextract...')
        put('usr/bin/ultar-unrar', b'\x7fELF')
        good = missing(tree, *names)
        os.remove(os.path.join(tree, 'usr/bin/ultar-unrar'))
        helper = missing(tree, *names)
        os.remove(os.path.join(tree, 'usr/bin/ultar-busd'))
        service = missing(tree, *names, left_out={'ultar-unrar'})
        for folder in KEY_FOLDERS:
            shutil.copytree(os.path.join(ROOT, 'rootfs', folder), os.path.join(tree, folder))
        keys = [strange_keys(tree), strange_keys(os.path.join(ROOT, 'rootfs'))]
        put('etc/ultar/trusted-keys/lebenszyklus.ed25519', b'0' * 64)
        put('etc/ultar/trusted-keys/system/km-code-craft.ed25519', b'1' * 64)
        keys += [strange_keys(tree), strange_keys(tree, [b'1' * 64])]
    ok = good == [] and helper == ['ultar-unrar: named in usr/bin/ultar-files'] \
        and service == ['/usr/bin/ultar-busd: named in etc/ultar/services/bus.toml']
    test = 'etc/ultar/trusted-keys/lebenszyklus.ed25519'
    ok = ok and keys == [[], [], [test, 'etc/ultar/trusted-keys/system/km-code-craft.ed25519'], [test]]
    print('PROGRAMME-PRUEFEN: ' + ('ALLES OK' if ok else f'FEHLER {good} {helper} {service} {keys}'))
    return 0 if ok else 1


if __name__ == '__main__':
    sys.exit(main())

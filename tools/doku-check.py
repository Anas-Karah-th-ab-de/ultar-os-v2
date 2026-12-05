#!/usr/bin/env python3
"""Checks the rules for documents (docs/README.md, "Regeln fuer alle, die hier arbeiten").

Run from anywhere: python3 tools/doku-check.py   - exit code 1 when a rule is broken, one line per finding.
  1 index     every .md below docs/ (without legacy/, ui/audit/) is named in docs/README.md
  2 form      every file in docs/integration/ has its head line in line 3 and only the fixed sections, in order
  3 names     no file below docs/ is named like a report (dated status, test log, notes, hand-over ...)
  4 numbers   no number twice in docs/OFFEN-PLAN.md; every "OFFEN-PLAN <nr>" in a document names an existing number
  5 claims    every row of "In Arbeit" has a number, who, a branch and a date
  6 leftovers no CHANGES.patch, FIX1.patch, /home/claude/, TODO, "Next:" in docs/integration/ and docs/*.md
"""
import os, re, sys

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
DOCS = os.path.join(ROOT, 'docs')
SKIP_DIRS = ('legacy', os.path.join('ui', 'audit'))
# written by a generator, not by hand (form and leftovers are not checked)
GENERATED = {'integration/desktop-shell-matrix.md', 'ui/CLICKS.md', 'ui/ICONS.md'}
# files that may break one rule, each with its reason
EXCEPT_NAMES = {
    'review/OFFENE-BEFUNDE.md': 'kept record of the independent reviews of 23.11.2026; open items are in OFFEN-PLAN',
}
EXCEPT_LEFTOVERS = {
    'README.md': 'names the words as a rule',
}
DE = ['Zweck', 'Aufbau', 'Verhalten und Grenzen', 'Prüfung', 'Offen', 'Verlauf']
EN = ['Purpose', 'Structure', 'Behaviour and limits', 'Verification', 'Open', 'History']
REPORT = re.compile(r'STAND-|LIVETEST|BEFUND|PRUEFUNG|-20[0-9][0-9]-|NOTIZ|UEBERGABE|HANDOVER|REPORT|SESSION')
LEFT = re.compile(r'CHANGES\.patch|FIX1\.patch|/home/claude/|\bTODO\b|\bNext:')
NUM = r'(?:\d+\.\d+[a-z]?|B\d+)'
found = []


def say(rule, text):
    found.append('%s: %s' % (rule, text))


def read(path):
    with open(path, encoding='utf-8') as f:
        return f.read().replace('\r', '')


def md_files():
    out = []
    for d, _, names in os.walk(DOCS):
        rel = os.path.relpath(d, DOCS)
        if any(rel == s or rel.startswith(s + os.sep) for s in SKIP_DIRS):
            continue
        for n in sorted(names):
            if n.endswith('.md'):
                out.append(os.path.normpath(os.path.join(rel, n)).replace(os.sep, '/'))
    return sorted(out)


def check_index(files):
    named = set(re.findall(r'`([\w./-]+\.md)`', read(os.path.join(DOCS, 'README.md'))))
    for f in files:
        if f == 'README.md':
            continue
        base = os.path.basename(f)
        ok = f in named or (f.startswith('integration/') and base in named) or ('/' not in f and base in named)
        if not ok:
            say('index', 'docs/%s is not in the index of docs/README.md' % f)


def check_form(files):
    for f in files:
        if not f.startswith('integration/') or f in GENERATED:
            continue
        lines = read(os.path.join(DOCS, f)).split('\n')
        if len(lines) < 3 or not lines[0].startswith('# ') or not re.match(r'(Stand|Status): ', lines[2]):
            say('form', 'docs/%s: line 3 is not the head line (Stand: / Status:)' % f)
        secs = [l[3:].strip() for l in lines if l.startswith('## ')]
        for allowed in (DE, EN):
            if all(s in allowed for s in secs):
                order = [allowed.index(s) for s in secs]
                if order != sorted(order) or len(set(order)) != len(order):
                    say('form', 'docs/%s: sections out of order or twice: %s' % (f, ', '.join(secs)))
                if 'Offen' not in secs and 'Open' not in secs:
                    say('form', 'docs/%s: no section Offen/Open' % f)
                break
        else:
            odd = [s for s in secs if s not in DE and s not in EN]
            say('form', 'docs/%s: sections outside the fixed set or two languages mixed: %s' % (f, ', '.join(odd or secs)))


def check_names(files):
    for f in files:
        if f in EXCEPT_NAMES:
            continue
        if REPORT.search(os.path.basename(f).upper()) or REPORT.search(os.path.basename(f)):
            say('names', 'docs/%s is named like a report; results belong in STAND.md, OFFEN-PLAN.md or the technical document' % f)


def plan_numbers():
    ids, done, claims, sec = [], [], [], ''
    for l in read(os.path.join(DOCS, 'OFFEN-PLAN.md')).split('\n'):
        if l.startswith('#'):
            sec = l.strip('# ')
        if not l.startswith('| ') or l.startswith('| #') or l.startswith('| Nr ') or l.startswith('|--'):
            continue
        cells = [c.strip() for c in l.strip()[1:-1].split(' | ')]
        if sec.startswith('In Arbeit'):
            claims.append(cells)
        elif sec.startswith('Erledigt'):
            done.append(cells[0])
        elif re.match(NUM + '$', cells[0]):
            ids.append(cells[0])
    return ids, done, claims


def check_numbers(files):
    ids, done, _ = plan_numbers()
    for group, name in ((ids, 'open'), (done, 'done')):
        for x in sorted(set(group)):
            if group.count(x) > 1:
                say('numbers', 'OFFEN-PLAN: %s is there %d times (%s)' % (x, group.count(x), name))
    known = set(ids)
    for x in ids + done:
        m = re.match(r'(\d+\.\d+)', x)
        if m:
            known.add(m.group(1))
    for x in done:
        m = re.match(NUM, x)
        if m:
            known.add(m.group(0))
    ref = re.compile(r'OFFEN-PLAN(?:\.md)?`?,? (?:Nr\. |Punkt |item )?(' + NUM + r'(?:(?:, | und | and |/|–|-)' + NUM + r')*)')
    for f in files:
        if f in GENERATED:
            continue
        for i, l in enumerate(read(os.path.join(DOCS, f)).split('\n'), 1):
            for m in ref.finditer(l):
                for x in re.findall(NUM, m.group(1)):
                    if x not in known:
                        say('numbers', 'docs/%s:%d names OFFEN-PLAN %s, which does not exist' % (f, i, x))


def check_claims():
    _, _, claims = plan_numbers()
    for c in claims:
        if len(c) != 5:
            say('claims', 'In Arbeit: row with %d cells instead of 5: %s' % (len(c), ' | '.join(c)[:60]))
            continue
        nr, what, who, branch, since = c
        if nr in ('–', '-', '') and what in ('–', '-', ''):
            continue                                  # the empty row "nobody works on anything"
        if not who or not branch or branch in ('–', '-') or not re.match(r'\d\d\.\d\d\.\d{4}$', since):
            say('claims', 'In Arbeit: row "%s" needs who, a branch and a date TT.MM.JJJJ' % nr)


def check_leftovers(files):
    for f in files:
        if f in GENERATED or f in EXCEPT_LEFTOVERS or not (f.startswith('integration/') or '/' not in f):
            continue
        for i, l in enumerate(read(os.path.join(DOCS, f)).split('\n'), 1):
            m = LEFT.search(l)
            if m:
                say('leftovers', 'docs/%s:%d: %s' % (f, i, m.group(0)))


def main():
    files = md_files()
    check_index(files)
    check_form(files)
    check_names(files)
    check_numbers(files)
    check_claims()
    check_leftovers(files)
    for line in found:
        print(line)
    print('doku-check: %d file(s), %d finding(s)' % (len(files), len(found)))
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())

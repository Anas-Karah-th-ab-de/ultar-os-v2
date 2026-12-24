#!/usr/bin/env python3
"""Checks the maintained documents (rules: docs/README.md, "Regeln fuer alle, die hier arbeiten").

  doku-check.py                 exit code 1 when a rule is broken, one line per finding
  doku-check.py --selbsttest    every rule fires on a broken example and stays quiet on a good one

  index     every maintained .md is linked in docs/README.md
  head      line 3 is "Stand: TT.MM.JJJJ · Grundlage: ... · Für: ..." ("Status: ..." for other languages,
            "Erzeugt von ..." for generated lists)
  links     every relative link and picture of the maintained documents, README.md, AGENTS.md and the archive's
            README leads to something, and so does every heading anchor
  names     no dated reports, session notes or test logs as files
  numbers   no number twice in OFFEN-PLAN.md; "OFFEN-PLAN <nr>" names a number of the plan or of the archived plan
  claims    every row of "In Arbeit" has a number, who, a branch and a date
  length    at most 400 lines, OFFEN-PLAN.md 600
  private   no address of the internal network, no private key
  lists     docs/referenz/DIENSTE.md and APPS.md match the code (tools/doku-generieren.py --pruefen)
docs/archiv/ is not maintained and not checked, except its README.
"""
import os
import re
import subprocess
import sys
import tempfile

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
# written by design/boards, checked by tools/design-conformance
BOARD_LISTS = {'referenz/CLICKS.md', 'referenz/ICONS.md'}
MAX_LINES = 400
MAX_PLAN = 600
HEAD = re.compile(r'(Stand: \d\d\.\d\d\.\d{4} · Grundlage: .+ · Für: .+|Status: \d{4}-\d\d-\d\d · Based on: .+ · For: .+'
                  r'|Erzeugt von `tools/.+)$')
REPORT = re.compile(r'BEFUND|LIVETEST|NOTIZ|SITZUNG|SESSION|PROTOKOLL|REPORT|20\d\d-?\d\d', re.I)
PRIVATE = re.compile(r'\b(?:192\.168|10\.\d{1,3})\.\d{1,3}\.\d{1,3}\b|\b172\.(?:1[6-9]|2\d|3[01])\.\d{1,3}\.\d{1,3}\b'
                     r'|BEGIN [A-Z ]*PRIVATE KEY')
LINK = re.compile(r'!?\[[^\]]*\]\(([^)\s]+)\)')
NUM = r'(?:\d+\.\d+[a-z]?|B\d+)'
REF = re.compile(r'OFFEN-PLAN(?:\.md)?`?,? (?:Nr\. |Punkt )?(' + NUM + r'(?:(?:, | und |/|–)' + NUM + r')*)')


def read(path):
    with open(path, encoding='utf-8') as f:
        return f.read().replace('\r', '')


def without_code(text):
    return re.sub(r'`[^`\n]*`', '', re.sub(r'^ *```.*?^ *```', '', text, flags=re.S | re.M))


def anchors(text):
    out = set()
    for line in re.sub(r'^ *```.*?^ *```', '', text, flags=re.S | re.M).split('\n'):
        m = re.match(r'#{1,6} (.+)', line)
        if m:
            out.add(re.sub(r'[^\w\- ]', '', m.group(1).strip().lower()).replace(' ', '-'))
    return out


class Check:
    def __init__(self, root):
        self.root, self.docs, self.found = root, os.path.join(root, 'docs'), []
        self.files = []
        for d, dirs, names in os.walk(self.docs):
            dirs[:] = sorted(x for x in dirs if not (d == self.docs and x == 'archiv'))
            self.files += [os.path.relpath(os.path.join(d, n), self.docs).replace(os.sep, '/')
                           for n in sorted(names) if n.endswith('.md')]

    def say(self, rule, text):
        self.found.append('%s: %s' % (rule, text))

    def text(self, name):
        return read(os.path.join(self.docs, name))

    def index(self):
        linked = set(LINK.findall(self.text('README.md')))
        for f in self.files:
            if f != 'README.md' and f not in linked:
                self.say('index', 'docs/%s is not linked in docs/README.md' % f)

    def form(self):
        for f in self.files:
            if REPORT.search(os.path.basename(f)):
                self.say('names', 'docs/%s is named like a report; results belong in STAND.md or OFFEN-PLAN.md' % f)
            if f in BOARD_LISTS:
                continue
            lines = self.text(f).rstrip('\n').split('\n')
            if len(lines) < 3 or not lines[0].startswith('# ') or lines[1] or not HEAD.match(lines[2]):
                self.say('head', 'docs/%s: line 3 is not the head line' % f)
            limit = MAX_PLAN if f == 'OFFEN-PLAN.md' else MAX_LINES
            if len(lines) > limit:
                self.say('length', 'docs/%s has %d lines, at most %d' % (f, len(lines), limit))
            for i, line in enumerate(lines, 1):
                if PRIVATE.search(line):
                    self.say('private', 'docs/%s:%d names something internal' % (f, i))

    def links(self):
        pages = ['docs/' + f for f in self.files if f not in BOARD_LISTS]
        pages += [p for p in ('README.md', 'AGENTS.md', 'docs/archiv/README.md') if os.path.exists(os.path.join(self.root, p))]
        for page in pages:
            path = os.path.join(self.root, page)
            for target in LINK.findall(without_code(read(path)) + '\n'.join(re.findall(r'\[`[^\n]*?\]\([^)\s]+\)', read(path)))):
                if re.match(r'[a-z]+:', target):
                    continue
                name, _, anchor = target.partition('#')
                goal = os.path.normpath(os.path.join(os.path.dirname(path), name)) if name else path
                if not os.path.exists(goal):
                    self.say('links', '%s: %s does not exist' % (page, target))
                elif anchor and goal.endswith('.md') and anchor not in anchors(read(goal)):
                    self.say('links', '%s: %s has no such heading' % (page, target))

    def plan(self):
        known, claims, section = [], [], ''
        for line in self.text('OFFEN-PLAN.md').split('\n'):
            if line.startswith('## '):
                section = line[3:].strip()
            if not line.startswith('| ') or line.startswith('| Nr '):
                continue
            cells = [c.strip() for c in line.strip().strip('|').split(' | ')]
            if section == 'In Arbeit':
                claims.append(cells)
            elif re.match(NUM + '$', cells[0]):
                known.append(cells[0])
        for x in sorted(set(known)):
            if known.count(x) > 1:
                self.say('numbers', 'OFFEN-PLAN: %s is there %d times' % (x, known.count(x)))
        for c in claims:
            if len(c) != 5 or not all(c[:4]) or not re.match(r'\d\d\.\d\d\.\d{4}$', c[4]):
                self.say('claims', 'In Arbeit: row "%s" needs number, what, who, branch and a date TT.MM.JJJJ' % c[0])
        old = os.path.join(self.docs, 'archiv', 'OFFEN-PLAN.md')
        known = set(known) | (set(re.findall(r'^\| (?:~~)?(' + NUM + r')\b', read(old), re.M)) if os.path.exists(old) else set())
        known |= {re.sub(r'[a-z]$', '', x) for x in known}
        for f in self.files:
            for m in REF.finditer(self.text(f)):
                for x in re.findall(NUM, m.group(1)):
                    if x not in known:
                        self.say('numbers', 'docs/%s names OFFEN-PLAN %s, which does not exist' % (f, x))

    def lists(self):
        tool = os.path.join(self.root, 'tools', 'doku-generieren.py')
        if os.path.exists(tool):
            r = subprocess.run([sys.executable, tool, '--pruefen'], capture_output=True, text=True)
            if r.returncode:
                self.say('lists', (r.stdout + r.stderr).strip().split('\n')[-1])

    def run(self):
        for rule in (self.index, self.form, self.links, self.plan, self.lists):
            rule()
        return self.found


def selftest():
    head = '\n\nStand: 24.12.2026 · Grundlage: `main` abc · Für: alle\n\n'
    plan = '# P' + head + ('## In Arbeit\n\n| Nr | Was | Wer | Zweig | seit |\n|---|---|---|---|---|\n| 1.1 | x | ich | `z` | 24.12.2026 |\n\n'
                           '## Offen\n\n| Nr | Offen |\n|---|---|\n| 1.1 | x |\n')
    good = {'README.md': '# R' + head + '[p](OFFEN-PLAN.md) [a](A.md)\n', 'OFFEN-PLAN.md': plan,
            'A.md': '# A' + head + '## Ein Teil\n\n[hier](#ein-teil), OFFEN-PLAN 1.1\n'}
    cases = [('', {}), ('index', {'B.md': '# B' + head}), ('head', {'A.md': '# A\n\nohne Kopf\n'}),
             ('links', {'A.md': good['A.md'] + '[x](fehlt.md)\n'}), ('links', {'A.md': good['A.md'] + '[x](#fehlt)\n'}),
             ('links', {'A.md': good['A.md'] + '[`x`](fehlt.md)\n'}),
             ('names', {'TEST-REPORT.md': '# T' + head, 'README.md': good['README.md'] + '[t](TEST-REPORT.md)\n'}),
             ('numbers', {'A.md': good['A.md'] + 'OFFEN-PLAN 9.9\n'}), ('numbers', {'OFFEN-PLAN.md': plan + '| 1.1 | y |\n'}),
             ('claims', {'OFFEN-PLAN.md': plan.replace('24.12.2026 |', 'gestern |')}),
             ('length', {'A.md': good['A.md'] + 'x\n' * MAX_LINES}), ('private', {'A.md': good['A.md'] + '192.168.' + '1.2\n'})]
    bad = 0
    for rule, change in cases:
        with tempfile.TemporaryDirectory() as d:
            os.mkdir(os.path.join(d, 'docs'))
            for name, text in {**good, **change}.items():
                with open(os.path.join(d, 'docs', name), 'w', encoding='utf-8') as f:
                    f.write(text)
            fired = {x.split(':')[0] for x in Check(d).run()}
        if fired != ({rule} if rule else set()):
            bad += 1
            print('FAIL  expected %s, got %s' % (rule or 'nothing', sorted(fired)))
    print('doku-check selbsttest: %d case(s), %d failure(s)' % (len(cases), bad))
    return 1 if bad else 0


def main():
    if '--selbsttest' in sys.argv[1:]:
        return selftest()
    check = Check(ROOT)
    for line in check.run():
        print(line)
    print('doku-check: %d file(s), %d finding(s)' % (len(check.files), len(check.found)))
    return 1 if check.found else 0


if __name__ == '__main__':
    sys.exit(main())

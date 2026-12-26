# The words of the boards that say what the built surface says (b28, b29): `said('web', 'web.library.title')`. words.json keeps
# them as the owner approved them: a catalog (.ftl) that changes later does not change an approved picture. A key that is not
# kept yet comes from its catalog, and build.py keeps it from then on; for a new wording he approved, delete its line there.
#
# Call:  python3 design/boards/words.py      -> where the catalogs say something else by now
import json, os, re
from gen import cx

HERE = os.path.dirname(os.path.abspath(__file__))
FILE = os.path.join(HERE, 'words.json')
KEPT = json.load(open(FILE, encoding='utf-8')) if os.path.exists(FILE) else {}   # 'web/en' -> key -> text, or form -> text for a number
USED = {}
FOLDERS = {'settings': 'apps/ultar-settings/locales', 'keys': 'system/core/ultar-settingsd/locales', 'web': 'apps/ultar-web/locales',
           'calendar': 'apps/ultar-calendar/locales', 'desk': 'platform/ultar-desktop/locales', 'files': 'apps/ultar-files/locales',
           'launcher': 'system/core/ultar-bus/locales/launcher'}
_built = {}


def built(at):
    """What the catalog `at` ('web/en') says now: key -> text, or form -> text for a number."""
    if at not in _built:
        found, forms = {}, None
        home, lang = at.split('/')
        for line in open(os.path.join(HERE, '..', '..', FOLDERS[home], lang + '.ftl'), encoding='utf-8'):
            if forms is not None and (m := re.match(r'\s+\*?\[(\w+)\] (.*)', line)):
                forms[m.group(1)] = m.group(2).strip()
            elif m := re.match(r'([a-z][\w.-]*) = (.*)', line):
                forms = {} if m.group(2).endswith('->') else None
                found[m.group(1)] = m.group(2).strip() if forms is None else forms
        _built[at] = found
    return _built[at]


def form(forms, n):
    """The form of the number n (the numbers of the boards: 0 to 99)."""
    if cx.rtl:
        word = {0: 'zero', 1: 'one', 2: 'two'}.get(n) or ('few' if 3 <= n <= 10 else 'many')
    else:
        word = 'one' if n == 1 else 'other'
    return forms.get(str(n)) or forms.get(word) or forms['other']


def said(home, key, **values):
    """What the surface says at `key`, in the language of the board."""
    at = '%s/%s' % (home, cx.lang)
    text = KEPT[at][key] if key in KEPT.get(at, {}) else built(at)[key]
    USED.setdefault(at, {})[key] = text
    if isinstance(text, dict):
        text = form(text, values['count'])
    for name, value in values.items():
        text = re.sub(r'\{\s*\$?' + name + r'\s*\}', lambda _, value=value: str(value), text)
    assert '{' not in text, (key, text)
    return text


def keep():
    """Keeps what the boards drawn so far say; what no board says any more goes."""
    kept = {at: dict(sorted(words.items())) for at, words in sorted(USED.items())}
    json.dump(kept, open(FILE, 'w', encoding='utf-8'), ensure_ascii=False, indent=1)


def changed():
    """The words an approved board says and its catalog does not say any more: (catalog, key, kept, now)."""
    return [(at, key, text, built(at).get(key)) for at, words in KEPT.items() for key, text in words.items() if built(at).get(key) != text]


if __name__ == '__main__':
    for at, key, text, now in changed():
        print('%s %s\n   board:   %s\n   catalog: %s' % (at, key, text, now))
    print('words: %d kept, %d changed since' % (sum(map(len, KEPT.values())), len(changed())))

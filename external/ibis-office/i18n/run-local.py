#!/usr/bin/env python3
"""Translates the missing or refused lines with a local model (an OpenAI-compatible endpoint such as Ollama's).

  run-local.py <upstream i18n/en> <work> [--url http://127.0.0.1:11434/v1] [--model qwen3.5:35b] [--batch 30] [--only shell]

Nothing leaves the build server. Lines are sent in small batches with their numbers; what comes back is checked by
translate.py's rules, line by line; a refused line is asked again once on its own. Run it again to fill what is left.
"""
import json, pathlib, sys, urllib.request
sys.path.insert(0, str(pathlib.Path(__file__).parent))
import translate

RULES = (pathlib.Path(__file__).parent / "AUFGABE.md").read_text(encoding="utf-8").split("Regeln", 1)[1]
SYSTEM = ("Du übersetzt Oberflächentexte einer Office-Anwendung (Textverarbeitung, Tabellenkalkulation, Präsentation) "
          "vom Englischen ins Arabische. Antworte NUR mit den Zeilen `Nummer<TAB>arabischer Text`, dieselben Nummern, "
          "dieselbe Reihenfolge, nichts sonst.\n\nRegeln" + RULES)


def ask(url, model, lines):
    body = {"model": model, "temperature": 0.1, "stream": False,
            "messages": [{"role": "system", "content": SYSTEM},
                         {"role": "user", "content": "/no_think\n" + "\n".join(f"{n}\t{t}" for n, t in lines)}]}
    req = urllib.request.Request(url + "/chat/completions", json.dumps(body).encode(), {"Content-Type": "application/json"})
    with urllib.request.urlopen(req, timeout=900) as r:
        text = json.load(r)["choices"][0]["message"]["content"]
    if "</think>" in text:
        text = text.split("</think>", 1)[1]
    got = {}
    for line in text.splitlines():
        number, tab, ar = line.strip().partition("\t")
        if not tab:  # a model that wrote spaces for the tab
            number, _, ar = line.strip().partition(" ")
        if number.strip().isdigit() and ar.strip():
            got[int(number)] = ar.strip()
    return got


def main():
    args = sys.argv[1:]
    opt = {"--url": "http://127.0.0.1:11434/v1", "--model": "qwen3.5:35b", "--batch": "30", "--only": ""}
    while len(args) > 2:
        opt[args[-2]] = args[-1]
        args = args[:-2]
    en_dir, work = args
    work = pathlib.Path(work)
    work.mkdir(parents=True, exist_ok=True)
    batch = int(opt["--batch"])
    for owner, index, start, part in translate.pieces(en_dir):
        if opt["--only"] and owner != opt["--only"]:
            continue
        path = work / f"{owner}.{index:03}.ar.txt"
        have = translate.read_piece(path) or {}
        english = {start + i: en for i, (_, en) in enumerate(part)}
        todo = [(n, en) for n, en in english.items() if n not in have or translate.refusal(en, have[n])]
        for at in range(0, len(todo), batch):
            chunk = todo[at:at + batch]
            try:
                got = ask(opt["--url"], opt["--model"], chunk)
            except Exception as e:  # the endpoint is busy or gone: keep what there is, go on
                print(f"{owner}.{index:03}: {e}", flush=True)
                continue
            for n, en in chunk:
                ar = got.get(n)
                if ar is None or translate.refusal(en, ar):
                    try:
                        ar = ask(opt["--url"], opt["--model"], [(n, en)]).get(n)
                    except Exception:
                        ar = None
                if ar is not None and not translate.refusal(en, ar):
                    have[n] = ar
            path.write_text("".join(f"{n}\t{have[n]}\n" for n in sorted(have)), encoding="utf-8")
        ok = sum(1 for n, en in english.items() if n in have and not translate.refusal(en, have[n]))
        print(f"{owner}.{index:03}: {ok}/{len(english)}", flush=True)


if __name__ == "__main__":
    main()

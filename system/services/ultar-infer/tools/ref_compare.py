#!/usr/bin/env python3
"""Vergleicht llama-server-Antwort (/completion, n_probs) mit der CPU-Referenz (cpu-gen + Logit-Datei)."""
import json
import math
import re
import struct
import sys

llama_path, tok_path, cpu_txt, cpu_logits, name = sys.argv[1:6]
resp = json.load(open(llama_path, encoding="utf-8"))
ltok = json.load(open(tok_path, encoding="utf-8")).get("tokens", [])
probs = resp.get("completion_probabilities", [])

cpu_prompt = None
cpu_ids = []
forced_ids = []
zeit = ""
for line in open(cpu_txt, encoding="utf-8"):
    if line.startswith("prompt_tokens="):
        cpu_prompt = json.loads(line.split("=", 1)[1])
    m = re.match(r"step=(\d+) id=(\d+) argmax=(\d+)", line)
    if m:
        cpu_ids.append(int(m.group(3)))  # eigenes Argmax (auch bei --force)
        forced_ids.append(int(m.group(2)))
    if line.startswith("zeit:"):
        zeit = line.strip()

raw = open(cpu_logits, "rb").read()
n_steps = len(cpu_ids)
n_vocab = len(raw) // 4 // max(n_steps, 1)


def step_probs(s):
    v = struct.unpack_from("<%df" % n_vocab, raw, s * n_vocab * 4)
    mx = max(v)
    e = [math.exp(x - mx) for x in v]
    z = sum(e)
    return [x / z for x in e]


def entry_prob(d):
    if "prob" in d:
        return d["prob"]
    return math.exp(d["logprob"])


teacher = len(forced_ids) > 0 and forced_ids == [p["id"] for p in probs][: len(forced_ids)]
print(f"== {name}: Folge=llama-Folge:{teacher} Prompt-Token llama={len(ltok)} cpu={len(cpu_prompt or [])} gleich={ltok == cpu_prompt}")
top1_ok = 0
step_maxes = []
max_d = 0.0
first_div = None
worst = None
for s, step in enumerate(probs):
    lid = step["id"]
    tops = step.get("top_logprobs") or step.get("top_probs") or []
    if s >= n_steps:
        break
    cid = cpu_ids[s]
    if lid == cid:
        top1_ok += 1
    elif first_div is None:
        first_div = s
    if first_div is not None and s > first_div and not teacher:
        continue  # nach Abweichung laufen die Folgen auseinander (ohne --force)
    p = step_probs(s)
    step_max = max([abs(entry_prob(t) - p[t["id"]]) for t in tops] or [0.0])
    step_maxes.append(step_max)
    if "-v" in sys.argv:
        print(f"   s={s:2d} llama={lid}:{entry_prob(tops[0]) if tops else 0:.4f} cpu={cid}:{p[cid]:.4f} max|dp|={step_max:.4f}")
    for t in tops:
        d = abs(entry_prob(t) - p[t["id"]])
        if d > max_d:
            max_d = d
            worst = (s, t["id"], entry_prob(t), p[t["id"]])
n = min(len(probs), n_steps)
print(f"   Top-1 gleich: {top1_ok}/{n}  erste Abweichung: {first_div}")
print(f"   max |dp| Top-10 (bis zur ersten Abweichung): {max_d:.4f}  bei (Schritt, id, llama, cpu) = {worst}")
if step_maxes:
    print(f"   mittel max|dp| je Schritt: {sum(step_maxes) / len(step_maxes):.4f}  Schritte < 0,02: "
          f"{sum(1 for v in step_maxes if v < 0.02)}/{len(step_maxes)}")
print(f"   llama-Text: {resp.get('content', '')!r}")
print(f"   {zeit}")
ok = (top1_ok == n and n > 0 and max_d < 0.02 and ltok == cpu_prompt)
print(f"   ABNAHME: {'OK' if ok else 'NICHT ERFUELLT'}")

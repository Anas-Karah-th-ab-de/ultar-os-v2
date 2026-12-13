#!/usr/bin/env python3
"""Uebersetzt ein Whisper-Modell (OpenVINO-IR, z. B. `OpenVINO/whisper-small-fp16-ov`) fuer die NPU (Intel NPU 37xx)
in drei Netze mit festen Formen, die `ultar-voiced` ueber `system/hal/ultar-hal-npu` rechnet – ohne OpenVINO am Geraet:

Schluessel, Werte und der Zustand des Encoders sind f16 (wie in openvino.genai fuer die NPU), Log-Mel, Maske und
Logits f32.

* `whisper-<name>-enc.blob`: Log-Mel 1×<mel>×3000 → Zustand des Encoders 1×1500×<d>
* `whisper-<name>-kv.blob`:  Zustand des Encoders → Schluessel/Werte der Kreuz-Aufmerksamkeit je Schicht
  (`k<l>`, `v<l>`, je 1×<h>×1500×64); einmal je 30-s-Stueck
* `whisper-<name>-dec.blob`: ein Token je Lauf – Eingaenge `input_ids` 1×1, `pos` 1×1 (Position), `mask` 1×1×1×448
  (additiv: 0 erlaubt, -65504 gesperrt), `pk<l>`/`pv<l>` 1×<h>×447×64 (eigene Schluessel/Werte der Plaetze 0..446),
  `ck<l>`/`cv<l>` (aus dem kv-Netz); Eingaenge in der Reihenfolge `input_ids`, je Schicht `pk`/`pv`, je Schicht `ck`/`cv`, `mask`, `pos`;
  Ausgaenge in der Reihenfolge `logits` 1×1×<vocab>, dann je Schicht `nk<l>`, `nv<l>` 1×<h>×1×64 (nur das
  neue Token); die Ausgaenge des kv-Netzes ebenso je Schicht `k<l>`, `v<l>`

Dazu `whisper-<name>.json` (Sondertokens, Sprachen, unterdrueckte Tokens, Formen) und `whisper-<name>-vocab.json`.
Der Decoder ist die zustandslose Fassung des Decoders (`stateful_to_stateless`) mit eigener Maske, eigener Position
und nur dem neuen Schluessel/Wert als Ausgang – dieselbe Rechnung wie in `openvino.genai` (StaticWhisperPipeline).

    python3 tools/npu/whisper.py <ir-ordner> <ziel-ordner>/npu --name small
"""
import argparse, hashlib, io, json, pathlib, re, shutil, sys
import openvino as ov
import openvino.opset13 as ops
from openvino._offline_transformations import stateful_to_stateless_transformation

FRAMES = 3000  # 30 s Log-Mel
ENC_T = 1500
SLOTS = 447  # eigene Schluessel/Werte vor dem neuen Token; mit ihm 448 = Positionen des Modells


def layer_of(name):
    return int(re.search(r'layers\.(\d+)\.', name).group(1))


def cross_states(m):
    """(Schicht, 'k'|'v', ReadValue) der Kreuz-Aufmerksamkeit."""
    out = []
    for rv in m.get_ops():
        if rv.get_type_name() != 'ReadValue':
            continue
        for t in rv.output(0).get_target_inputs():
            n = t.get_node()
            if n.get_type_name() == 'ScaledDotProductAttention':
                out.append((layer_of(n.get_friendly_name()), 'k' if t.get_index() == 1 else 'v', rv))
    return sorted(out, key=lambda x: (x[0], x[1]))


def set_name(port, name):
    """Name des Tensors (der Blob behaelt die Knotennamen des Originalmodells, daher zaehlt `ultar-voiced` die
    Argumente nach ihrer Reihenfolge ab, siehe `ordered`)."""
    port.get_tensor().set_names({name})


def ordered(m, ins, outs):
    """Dasselbe Netz mit Ein- und Ausgaengen genau in der Reihenfolge `ins`/`outs` (Namen der Tensoren)."""
    params = {p.get_output_tensor(0).get_any_name(): p for p in m.get_parameters()}
    results = {r.output(0).get_any_name(): r for r in m.get_results()}
    assert sorted(params) == sorted(ins), (sorted(params), sorted(ins))
    assert sorted(results) == sorted(outs), (sorted(results), sorted(outs))
    o = ov.Model([results[n] for n in outs], [params[n] for n in ins], m.get_friendly_name())
    assert [i.get_any_name() for i in o.inputs] == ins and [x.get_any_name() for x in o.outputs] == outs
    return o


def half(m, ins=(), outs=()):
    """Ein-/Ausgaenge als f16 (wie openvino.genai fuer die NPU): halbiert die Kopien und erspart der NPU das Wandeln."""
    ppp = ov.preprocess.PrePostProcessor(m)
    for n in ins:
        ppp.input(n).tensor().set_element_type(ov.Type.f16)
    for n in outs:
        ppp.output(n).tensor().set_element_type(ov.Type.f16)
    return ppp.build()


def param(m, name):
    return [p for p in m.get_parameters() if p.get_output_tensor(0).get_any_name() == name][0]


def kv_model(src, d):
    m = ov.Core().read_model(str(src / 'openvino_decoder_model.xml'))
    ehs = param(m, 'encoder_hidden_states')
    res = []
    for l, kind, rv in cross_states(m):
        r = ops.result(rv.input_value(0))
        set_name(r.output(0), f'{kind}{l}')
        res.append(r)
    kv = ov.Model(res, [ehs], 'whisper_cross_kv')
    kv.reshape({ehs.output(0): [1, ENC_T, d]})
    outs = [f'{c}{l}' for l in range(len(res) // 2) for c in 'kv']
    kv = ordered(kv, ['encoder_hidden_states'], outs)
    return half(kv, ['encoder_hidden_states'], outs)


def dec_model(src):
    m = ov.Core().read_model(str(src / 'openvino_decoder_model.xml'))
    stateful_to_stateless_transformation(m)
    cs = cross_states(m)
    shp = cs[0][2].get_output_partial_shape(0)
    heads, hd = shp[1].get_length(), shp[3].get_length()
    new_params = []
    for l, kind, rv in cs:  # Kreuz-Aufmerksamkeit: Zustaende werden Eingaenge
        p = ops.parameter([1, heads, ENC_T, hd], ov.Type.f32, name=f'c{kind}{l}')
        set_name(p.output(0), f'c{kind}{l}')
        for t in list(rv.output(0).get_target_inputs()):
            if t.get_node().get_type_name() == 'Assign':
                m.remove_sink(t.get_node())
            else:
                t.replace_source_output(p.output(0))
        new_params.append(p)
    mask = ops.parameter([1, 1, 1, SLOTS + 1], ov.Type.f32, name='mask')
    set_name(mask.output(0), 'mask')
    for n in m.get_ops():
        if n.get_type_name() == 'ScaledDotProductAttention' and 'self_attn' in n.get_friendly_name():
            n.input(3).replace_source_output(mask.output(0))
    pos = ops.parameter([1, 1], ov.Type.i32, name='pos')
    set_name(pos.output(0), 'pos')
    g = [n for n in m.get_ops() if n.get_type_name() == 'Gather' and 'embed_positions' in n.get_friendly_name()]
    assert len(g) == 1, 'Positions-Gather nicht eindeutig'
    g[0].input(1).replace_source_output(pos.output(0))
    for o in m.outputs[1:]:  # Ausgaenge: nur Schluessel/Wert des neuen Tokens
        mm = re.search(r'present\.(\d+)\.decoder\.(key|value)', o.get_any_name())
        cat = o.get_node().input(0).get_source_output().get_node()
        assert cat.get_type_name() == 'Concat'
        o.get_node().input(0).replace_source_output(cat.input_value(1))
        set_name(o.get_node().output(0), f'n{mm.group(2)[0]}{mm.group(1)}')
    set_name(m.outputs[0].get_node().output(0), 'logits')
    for p in m.get_parameters():
        mm = re.search(r'past_key_values\.(\d+)\.decoder\.(key|value)', p.get_output_tensor(0).get_any_name())
        if mm:
            set_name(p.output(0), f'p{mm.group(2)[0]}{mm.group(1)}')
    set_name(param(m, 'input_ids').output(0), 'input_ids')
    m.remove_parameter(param(m, 'encoder_hidden_states'))
    m.add_parameters(new_params + [mask, pos])
    m.validate_nodes_and_infer_types()
    shapes = {}
    for p in m.get_parameters():
        n = p.get_output_tensor(0).get_any_name()
        if n == 'input_ids':
            shapes[p.output(0)] = [1, 1]
        elif n[0] == 'p' and n[1] in 'kv':
            shapes[p.output(0)] = [1, heads, SLOTS, hd]
    m.reshape(shapes)
    layers = range(len(cs) // 2)
    m = ordered(m, ['input_ids'] + [f'p{c}{l}' for l in layers for c in 'kv'] + [f'c{c}{l}' for l in layers for c in 'kv']
                + ['mask', 'pos'], ['logits'] + [f'n{c}{l}' for l in layers for c in 'kv'])
    m = half(m, [f'{p}{c}{l}' for p in 'pc' for l in layers for c in 'kv'], [f'n{c}{l}' for l in layers for c in 'kv'])
    return m, heads, hd


def export(core, m, dst):
    cm = core.compile_model(m, 'NPU', {'PERFORMANCE_HINT': 'LATENCY'})
    buf = io.BytesIO(); cm.export_model(buf); data = buf.getvalue()
    dst.write_bytes(data)
    tag = re.search(rb'compiler=[^\x00]*', data[-512:])
    line = f'{dst.name} {len(data)} {hashlib.sha256(data).hexdigest()} {tag.group().decode() if tag else "?"}'
    print(line, flush=True)
    return line


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('src', type=pathlib.Path)
    ap.add_argument('dst', type=pathlib.Path)
    ap.add_argument('--name', required=True)
    a = ap.parse_args()
    core = ov.Core()
    if 'NPU' not in core.available_devices:
        sys.exit('keine NPU am Bau-Rechner (NPU-Treiber mit Compiler noetig)')
    cfg = json.loads((a.src / 'config.json').read_text())
    gen = json.loads((a.src / 'generation_config.json').read_text())
    pre = json.loads((a.src / 'preprocessor_config.json').read_text())
    d, nmel = cfg['d_model'], pre['feature_size']
    a.dst.mkdir(parents=True, exist_ok=True)
    base = f'whisper-{a.name}'
    lines = []
    enc = core.read_model(str(a.src / 'openvino_encoder_model.xml'))
    enc.reshape({enc.inputs[0]: [1, nmel, FRAMES]})
    enc = half(enc, [], [enc.outputs[0].get_any_name()])
    lines.append(export(core, enc, a.dst / f'{base}-enc.blob'))
    lines.append(export(core, kv_model(a.src, d), a.dst / f'{base}-kv.blob'))
    dec, heads, hd = dec_model(a.src)
    lines.append(export(core, dec, a.dst / f'{base}-dec.blob'))
    meta = {
        'layers': cfg['decoder_layers'], 'heads': heads, 'head_dim': hd, 'd_model': d, 'mel': nmel,
        'vocab': cfg['vocab_size'], 'slots': SLOTS,
        'sot': gen['decoder_start_token_id'], 'eot': gen['eos_token_id'],
        'transcribe': gen['task_to_id']['transcribe'], 'no_timestamps': gen['no_timestamps_token_id'],
        'languages': {k.strip('<|>'): v for k, v in gen['lang_to_id'].items()},
        'suppress': gen.get('suppress_tokens', []), 'begin_suppress': gen.get('begin_suppress_tokens', []),
    }
    (a.dst / f'{base}.json').write_text(json.dumps(meta))
    shutil.copy(a.src / 'vocab.json', a.dst / f'{base}-vocab.json')
    man = a.dst / 'manifest.txt'
    old = [l for l in man.read_text().splitlines()[1:] if not l.startswith(base + '-')] if man.exists() else []
    man.write_text(f'# NPU-Blobs, OpenVINO {ov.__version__}\n' + '\n'.join(old + lines) + '\n')


if __name__ == '__main__':
    main()


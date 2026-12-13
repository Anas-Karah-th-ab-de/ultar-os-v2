#!/usr/bin/env python3
"""Kleines Testmodell `qwen35moe` mit Zufallsgewichten für Prüfungen ohne das echte Modell.

Gleiche Breiten wie Qwen3.6-35B-A3B (die Grafik-Rechnung hat sie fest: 2048, 16 Köpfe, DeltaNet 32×128),
aber nur `--layers` Hauptschichten (jede vierte voll), ein MTP-Block, `--experts` Experten (Top-8) und ein
Vokabular aus den 256 Bytes, einigen Zusammenfassungen und den Sondertoken. Ausgabe ist Unsinn, aber
deterministisch – genug, um Rechenwege gegeneinander zu prüfen (CPU-Referenz, Grafik, MTP, Dienst).

Mit `--echo` tragen Mixer und FFN nichts bei (Ausgangsmatrizen 0) und der MTP-Block sieht nur das Embedding:
das nächste Token hängt dann nur vom aktuellen ab, und der Entwurf trifft fast immer – so lassen sich angenommene
Entwürfe, Rücksprünge und Wächter mitten in einer Runde prüfen.

Aufruf: python3 mini-model.py <ziel.gguf> [--layers 4] [--experts 16] [--seed 1] [--echo]
Braucht das Python-Paket `gguf` (pip install gguf numpy).
"""
import argparse

import numpy as np
from gguf import GGMLQuantizationType as T
from gguf import GGUFWriter
from gguf.quants import quantize

ARCH = "qwen35moe"
D, NH, NKV, HD = 2048, 16, 2, 256
QKV, ZD, NV, SK = 8192, 4096, 32, 128
FF = 512


def byte_chars():
    """GPT-2-Zuordnung Byte -> Zeichen (wie tokenizer.rs byte_map)."""
    bs = list(range(ord("!"), ord("~") + 1)) + list(range(0xA1, 0xAD)) + list(range(0xAE, 0x100))
    cs = bs[:]
    n = 0
    for b in range(256):
        if b not in bs:
            bs.append(b)
            cs.append(256 + n)
            n += 1
    return {b: chr(c) for b, c in zip(bs, cs)}


def vocab():
    m = byte_chars()
    toks = [m[b] for b in range(256)]
    merges = []
    # ein paar Zusammenfassungen, damit BPE etwas zu tun hat
    for a, b in [("Ġ", "t"), ("h", "e"), ("Ġt", "he"), ("i", "n"), ("Ġ", "a"), ("e", "r"), ("o", "n")]:
        merges.append(f"{a} {b}")
        toks.append(a + b)
    types = [1] * len(toks)
    for s in ["<|endoftext|>", "<|im_start|>", "<|im_end|>"]:
        toks.append(s)
        types.append(3)
    for s in ["<think>", "</think>"]:
        toks.append(s)
        types.append(4)
    return toks, types, merges


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("out")
    ap.add_argument("--layers", type=int, default=4)
    ap.add_argument("--experts", type=int, default=16)
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--echo", action="store_true")
    a = ap.parse_args()
    rng = np.random.default_rng(a.seed)
    toks, types, merges = vocab()
    nv = len(toks)

    w = GGUFWriter(a.out, ARCH)
    w.add_block_count(a.layers + 1)
    w.add_uint32(f"{ARCH}.nextn_predict_layers", 1)
    w.add_context_length(4096)
    w.add_embedding_length(D)
    w.add_head_count(NH)
    w.add_head_count_kv(NKV)
    w.add_key_length(HD)
    w.add_value_length(HD)
    w.add_uint32(f"{ARCH}.full_attention_interval", 4)
    w.add_layer_norm_rms_eps(1e-6)
    w.add_rope_dimension_count(64)
    w.add_rope_freq_base(1e7)
    w.add_array(f"{ARCH}.rope.dimension_sections", [11, 11, 10, 0])
    w.add_uint32(f"{ARCH}.ssm.conv_kernel", 4)
    w.add_uint32(f"{ARCH}.ssm.state_size", SK)
    w.add_uint32(f"{ARCH}.ssm.group_count", 16)
    w.add_uint32(f"{ARCH}.ssm.time_step_rank", NV)
    w.add_uint32(f"{ARCH}.ssm.inner_size", ZD)
    w.add_expert_count(a.experts)
    w.add_expert_used_count(8)
    w.add_uint32(f"{ARCH}.expert_feed_forward_length", FF)
    w.add_uint32(f"{ARCH}.expert_shared_feed_forward_length", FF)
    w.add_tokenizer_model("gpt2")
    w.add_tokenizer_pre("qwen35")
    w.add_token_list(toks)
    w.add_token_types(types)
    w.add_token_merges(merges)
    w.add_eos_token_id(toks.index("<|im_end|>"))
    w.add_bos_token_id(toks.index("<|endoftext|>"))
    w.add_add_bos_token(False)

    def q8(name, shape, s=0.02, x=None):
        # shape in numpy-Reihenfolge (äußere zuerst), letzte Achse = Eingang (zusammenhängend)
        if x is None:
            x = rng.standard_normal(shape) * s
        w.add_tensor(name, quantize(np.asarray(x, dtype=np.float32), T.Q8_0), raw_dtype=T.Q8_0)

    def q8out(name, shape):
        # Ausgang eines Mixers/FFN: mit --echo 0 (die Schicht trägt nichts bei)
        q8(name, shape, x=np.zeros(shape) if a.echo else None)

    def f32(name, x):
        w.add_tensor(name, np.asarray(x, dtype=np.float32))

    def norm(name, n):
        f32(name, 1.0 + 0.05 * rng.standard_normal(n))

    def ffn(p):
        f32(p + "ffn_gate_inp.weight", rng.standard_normal((a.experts, D)) * 0.05)
        q8(p + "ffn_gate_exps.weight", (a.experts, FF, D))
        q8(p + "ffn_up_exps.weight", (a.experts, FF, D))
        q8out(p + "ffn_down_exps.weight", (a.experts, D, FF))
        f32(p + "ffn_gate_inp_shexp.weight", rng.standard_normal(D) * 0.05)
        q8(p + "ffn_gate_shexp.weight", (FF, D))
        q8(p + "ffn_up_shexp.weight", (FF, D))
        q8out(p + "ffn_down_shexp.weight", (D, FF))

    def full(p):
        q8(p + "attn_q.weight", (NH * HD * 2, D))
        q8(p + "attn_k.weight", (NKV * HD, D))
        q8(p + "attn_v.weight", (NKV * HD, D))
        q8out(p + "attn_output.weight", (D, NH * HD))
        norm(p + "attn_q_norm.weight", HD)
        norm(p + "attn_k_norm.weight", HD)

    q8("token_embd.weight", (nv, D), 0.5)
    out_norm = 1.0 + 0.05 * rng.standard_normal(D)
    f32("output_norm.weight", out_norm)
    q8("output.weight", (nv, D), 0.05)
    for il in range(a.layers):
        p = f"blk.{il}."
        norm(p + "attn_norm.weight", D)
        norm(p + "post_attention_norm.weight", D)
        if (il + 1) % 4 == 0:
            full(p)
        else:
            q8(p + "attn_qkv.weight", (QKV, D))
            q8(p + "attn_gate.weight", (ZD, D))
            f32(p + "ssm_conv1d.weight", rng.standard_normal((QKV, 4)) * 0.3)
            f32(p + "ssm_dt.bias", rng.standard_normal(NV) * 0.1)
            f32(p + "ssm_a", -np.exp(rng.standard_normal(NV) * 0.3))
            f32(p + "ssm_beta.weight", rng.standard_normal((NV, D)) * 0.02)
            f32(p + "ssm_alpha.weight", rng.standard_normal((NV, D)) * 0.02)
            norm(p + "ssm_norm.weight", SK)
            q8out(p + "ssm_out.weight", (D, ZD))
        ffn(p)
    p = f"blk.{a.layers}."
    norm(p + "attn_norm.weight", D)
    norm(p + "post_attention_norm.weight", D)
    full(p)
    ffn(p)
    if a.echo:
        # x = enorm(emb) (Einheitsmatrix auf der Embedding-Hälfte), Kopf-Norm wie die Endnorm
        q8(p + "nextn.eh_proj.weight", (D, 2 * D), x=np.hstack([np.eye(D), np.zeros((D, D))]))
        f32(p + "nextn.enorm.weight", np.ones(D))
        norm(p + "nextn.hnorm.weight", D)
        f32(p + "nextn.shared_head_norm.weight", out_norm)
    else:
        q8(p + "nextn.eh_proj.weight", (D, 2 * D))
        norm(p + "nextn.enorm.weight", D)
        norm(p + "nextn.hnorm.weight", D)
        norm(p + "nextn.shared_head_norm.weight", D)

    w.write_header_to_file()
    w.write_kv_data_to_file()
    w.write_tensors_to_file()
    w.close()


if __name__ == "__main__":
    main()

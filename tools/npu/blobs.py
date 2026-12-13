#!/usr/bin/env python3
"""Uebersetzt die ONNX-Modelle der Texterkennung und der Gesichtserkennung fuer die NPU (Intel NPU 37xx) und legt
die Blobs als `npu/<name>.blob` neben die Modelle (Rust-Lader: `system/hal/ultar-hal-npu`).

Braucht OpenVINO (gleiche Version wie der NPU-Compiler des Zielgeraets, getestet 2026.4.1 mit NPU-Treiber
1.39.1) und eine NPU am Bau-Rechner (der Compiler steckt im NPU-Treiber):

    python3 tools/npu/blobs.py --ocr ocr/ --face <ordner mit den Gesichtsmodellen>

Die Eingangsformen sind fest (wie in `ultar-ocr` und `ultar-face`): Zeilen finden 1×3×960×960, Lesen
1×3×48×{160,320,640,1280}, YuNet 1×3×320×320 und 640×640, SFace 1×3×112×112. `manifest.txt` nennt je Blob Groesse,
SHA-256 und die Compiler-Kennung aus dem Blob.
"""
import argparse, hashlib, io, pathlib, re, sys
import openvino as ov

READ_WIDTHS = [160, 320, 640, 1280]


def jobs(ocr, face):
    if ocr:
        yield ocr / 'find.onnx', ocr / 'npu' / 'find.blob', [1, 3, 960, 960]
        for lang in ['ar', 'la']:
            for w in READ_WIDTHS:
                yield ocr / f'read-{lang}.onnx', ocr / 'npu' / f'read-{lang}-{w}.blob', [1, 3, 48, w]
    if face:
        for side in [320, 640]:  # ultar-face: FACE_DET, Vorgabe 640
            yield face / 'face_detection_yunet_2023mar.onnx', face / 'npu' / f'yunet-{side}.blob', [1, 3, side, side]
        yield face / 'face_recognition_sface_2021dec.onnx', face / 'npu' / 'sface-112.blob', [1, 3, 112, 112]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--ocr', type=pathlib.Path)
    ap.add_argument('--face', type=pathlib.Path)
    a = ap.parse_args()
    core = ov.Core()
    if 'NPU' not in core.available_devices:
        sys.exit('keine NPU am Bau-Rechner (NPU-Treiber mit Compiler noetig)')
    manifests = {}
    for src, dst, shape in jobs(a.ocr, a.face):
        if not src.exists():
            print('fehlt', src); continue
        m = core.read_model(str(src))
        m.reshape({m.inputs[0].get_any_name(): shape})
        cm = core.compile_model(m, 'NPU', {'PERFORMANCE_HINT': 'LATENCY'})
        buf = io.BytesIO(); cm.export_model(buf); data = buf.getvalue()
        dst.parent.mkdir(parents=True, exist_ok=True)
        dst.write_bytes(data)
        tag = re.search(rb'compiler=[^\x00]*', data[-512:])
        line = f'{dst.name} {len(data)} {hashlib.sha256(data).hexdigest()} {tag.group().decode() if tag else "?"}'
        manifests.setdefault(dst.parent, []).append(line)
        print(line)
    for d, lines in manifests.items():
        (d / 'manifest.txt').write_text(f'# NPU-Blobs, OpenVINO {ov.__version__}\n' + '\n'.join(lines) + '\n')


if __name__ == '__main__':
    main()


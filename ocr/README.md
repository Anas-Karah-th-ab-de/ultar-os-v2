# Modelle der Texterkennung

Diese Dateien kommen ins Abbild nach `/usr/lib/ultar/ocr/` (Dienst `ultar-ocrd`, `docs/archiv/integration/texterkennung.md`).

| Datei | Herkunft (PP-OCRv5 „mobile“, PaddleOCR; ONNX aus `GreatV/oar-ocr` v0.3.0 auf GitHub) |
|---|---|
| `find.onnx` | `pp-ocrv5_mobile_det.onnx` – Zeilen finden |
| `read-ar.onnx`, `read-ar.txt` | `arabic_pp-ocrv5_mobile_rec.onnx`, `ppocrv5_arabic_dict.txt` – Arabisch, Latein, Ziffern |
| `read-la.onnx`, `read-la.txt` | `latin_pp-ocrv5_mobile_rec.onnx`, `ppocrv5_latin_dict.txt` – lateinische Schriften (ß, Akzente) |

Lizenz der Modelle: laut PaddleOCR Apache-2.0 (vor einer Veröffentlichung an der Quelle gegenprüfen).
Prüfen: `ULTAR_OCR_MODELS=$PWD/ocr cargo test --release -p ocr-e2e -- --nocapture`.

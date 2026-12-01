#!/usr/bin/env python3
"""Makes the Photos "AI tags" model files from Google's own SigLIP 2 release (Apache-2.0).

In:  google/siglip2-base-patch16-256 at one pinned revision (downloaded from Hugging Face),
     tag-words.txt (one tag per line), and a folder of at least 5 test pictures.
Out: siglip2_base_patch16_256_vision.onnx            picture model, standard
     siglip2_base_patch16_256_vision_quantized.onnx  picture model, light (8-bit weights)
     siglip2_base_patch16_256_text.onnx              text model (used here and for search later)
     tag_words.bin                                   the word-fingerprint file
     manifest.json                                   sizes, SHA-256s, versions and the checks

The run stops with an error unless the standard picture model and the text model give the same
fingerprints as the PyTorch original (cosine above 0.999) on every test picture and every word.
See README.md next to this file for the exact commands.
"""
import argparse
import hashlib
import json
import pathlib
import struct
import sys

import numpy as np
import onnx
import onnxruntime as ort
import torch
import transformers
from onnxruntime.quantization import QuantType, quantize_dynamic
from PIL import Image
from transformers import AutoModel, AutoTokenizer

REPO = "google/siglip2-base-patch16-256"
REVISION = "3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab"
SIZE = 256  # the picture model's input square
TEXT_LEN = 64  # tokens per text, padded
DIM = 768  # numbers per fingerprint
PROMPT = "this is a photo of {}."
OPSET = 17
MIN_COSINE = 0.999

VISION = "siglip2_base_patch16_256_vision.onnx"
VISION_LIGHT = "siglip2_base_patch16_256_vision_quantized.onnx"
TEXT = "siglip2_base_patch16_256_text.onnx"
WORDS = "tag_words.bin"


class Vision(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.tower = model.vision_model

    def forward(self, pixel_values):
        return self.tower(pixel_values=pixel_values).pooler_output


class Text(torch.nn.Module):
    def __init__(self, model):
        super().__init__()
        self.tower = model.text_model

    def forward(self, input_ids):
        return self.tower(input_ids=input_ids).pooler_output


def picture_input(path):
    """The same steps as the server (tag_worker.rs `siglip_input`): squeeze to a square, -1..1."""
    img = Image.open(path).convert("RGB").resize((SIZE, SIZE), Image.BILINEAR)
    a = (np.asarray(img, dtype=np.float32) / 255.0 - 0.5) / 0.5
    return a.transpose(2, 0, 1)


def unit(a):
    return a / np.linalg.norm(a, axis=-1, keepdims=True)


def cosines(a, b):
    return (unit(a) * unit(b)).sum(-1)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while chunk := f.read(1 << 20):
            h.update(chunk)
    return h.hexdigest()


def export(module, example, path, input_name):
    torch.onnx.export(
        module,
        (example,),
        str(path),
        input_names=[input_name],
        output_names=["pooler_output"],
        dynamic_axes={input_name: {0: "batch"}, "pooler_output": {0: "batch"}},
        opset_version=OPSET,
        do_constant_folding=True,
        dynamo=False,
    )
    onnx.checker.check_model(str(path))


def run(path, name, data, batch=8):
    opts = ort.SessionOptions()
    opts.intra_op_num_threads = 4
    s = ort.InferenceSession(str(path), opts, providers=["CPUExecutionProvider"])
    out = [s.run(["pooler_output"], {name: data[i : i + batch]})[0] for i in range(0, len(data), batch)]
    return np.concatenate(out)


def write_words(path, words, embs):
    """`starbase-tag-words 1 <words> <numbers per word>`, the words one per line, then every
    word's unit-length fingerprint in the same order as little-endian 32-bit floats."""
    embs = unit(embs.astype(np.float64)).astype("<f4")
    with open(path, "wb") as f:
        f.write(f"starbase-tag-words 1 {len(words)} {DIM}\n".encode())
        for w in words:
            f.write(w.encode() + b"\n")
        f.write(embs.tobytes())


def read_words(path):
    data = pathlib.Path(path).read_bytes()
    head, rest = data.split(b"\n", 1)
    magic, version, count, dim = head.decode().split(" ")
    assert (magic, version) == ("starbase-tag-words", "1")
    count, dim = int(count), int(dim)
    lines = rest.split(b"\n", count)
    words, raw = [w.decode() for w in lines[:count]], lines[count]
    assert len(raw) == count * dim * 4, "fingerprints don't match the word count"
    return words, np.frombuffer(raw, dtype="<f4").reshape(count, dim)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", required=True, type=pathlib.Path)
    ap.add_argument("--pictures", required=True, type=pathlib.Path, help="folder with at least 5 test pictures")
    ap.add_argument("--words", type=pathlib.Path, default=pathlib.Path(__file__).with_name("tag-words.txt"))
    args = ap.parse_args()
    args.out.mkdir(parents=True, exist_ok=True)
    torch.manual_seed(0)
    torch.set_num_threads(4)

    words = [w.strip() for w in args.words.read_text().splitlines() if w.strip()]
    assert len(words) == len(set(words)), "a word is listed twice"
    assert all(len(w.encode()) <= 64 for w in words), "a word is longer than 64 bytes"
    pictures = sorted(p for p in args.pictures.iterdir() if p.suffix.lower() in (".jpg", ".jpeg", ".png"))
    assert len(pictures) >= 5, "at least 5 test pictures are needed"

    model = AutoModel.from_pretrained(REPO, revision=REVISION).eval()
    tok = AutoTokenizer.from_pretrained(REPO, revision=REVISION)
    vision, text = Vision(model).eval(), Text(model).eval()

    pix = np.stack([picture_input(p) for p in pictures])
    ids = tok([PROMPT.format(w.lower()) for w in words], padding="max_length", max_length=TEXT_LEN, truncation=True, return_tensors="np")["input_ids"].astype(np.int64)
    assert ids.shape == (len(words), TEXT_LEN)
    with torch.no_grad():
        ref_pix = vision(torch.from_numpy(pix)).numpy()
        ref_txt = np.concatenate([text(torch.from_numpy(ids[i : i + 32])).numpy() for i in range(0, len(ids), 32)])
        export(vision, torch.from_numpy(pix[:1]), args.out / VISION, "pixel_values")
        export(text, torch.from_numpy(ids[:1]), args.out / TEXT, "input_ids")
    # Light: 8-bit weights for the matrix multiplications only (the first step, a convolution,
    # stays as it is). Tried on the test pictures: quantizing everything was further from the
    # original, and per-channel or signed weights made no clear difference.
    quantize_dynamic(str(args.out / VISION), str(args.out / VISION_LIGHT), op_types_to_quantize=["MatMul"], weight_type=QuantType.QUInt8)

    got_pix = run(args.out / VISION, "pixel_values", pix)
    got_light = run(args.out / VISION_LIGHT, "pixel_values", pix)
    got_txt = run(args.out / TEXT, "input_ids", ids)
    cos_pix, cos_light, cos_txt = cosines(got_pix, ref_pix), cosines(got_light, ref_pix), cosines(got_txt, ref_txt)
    write_words(args.out / WORDS, words, got_txt)
    back_words, back = read_words(args.out / WORDS)
    assert back_words == words and np.allclose(back, unit(got_txt), atol=1e-6)

    def top(embs, n=3):
        scores = unit(embs) @ back.T
        return [[(words[j], round(float(row[j]), 3)) for j in np.argsort(-row)[:n]] for row in scores]

    checks = {
        "pictures": [p.name for p in pictures],
        "standard_vs_pytorch_cosine": [round(float(c), 6) for c in cos_pix],
        "light_vs_pytorch_cosine": [round(float(c), 6) for c in cos_light],
        "text_vs_pytorch_cosine_min": round(float(cos_txt.min()), 6),
        "top_tags_pytorch": top(ref_pix),
        "top_tags_standard": top(got_pix),
        "top_tags_light": top(got_light),
        # For a percentage score: sigmoid(cosine * exp(logit_scale) + logit_bias).
        "logit_scale": float(model.logit_scale.item()),
        "logit_bias": float(model.logit_bias.item()),
    }
    manifest = {
        "source": f"https://huggingface.co/{REPO}/tree/{REVISION}",
        "licence": "Apache-2.0",
        "prompt": PROMPT,
        "versions": {"python": sys.version.split()[0], "torch": torch.__version__, "transformers": transformers.__version__, "onnx": onnx.__version__, "onnxruntime": ort.__version__, "opset": OPSET},
        "files": {n: {"size": (args.out / n).stat().st_size, "sha256": sha256(args.out / n)} for n in (VISION, VISION_LIGHT, TEXT, WORDS)},
        "words": len(words),
        "checks": checks,
    }
    (args.out / "manifest.json").write_text(json.dumps(manifest, indent=1) + "\n")
    print(json.dumps(manifest, indent=1))
    bad = [c for c in list(cos_pix) + [cos_txt.min()] if c <= MIN_COSINE]
    if bad:
        sys.exit(f"FAILED: {len(bad)} fingerprint(s) differ from PyTorch (cosine <= {MIN_COSINE})")
    print("OK: the ONNX files match PyTorch")


if __name__ == "__main__":
    main()

# Photos "AI tags" model files

Photos suggests tags with SigLIP 2 Base (Google, Apache-2.0). Google publishes the weights for
PyTorch only, so we convert them to ONNX ourselves and publish the results as assets of a release
of this project. Nothing here runs on a Starbase server: it is the recipe for the files the server
downloads when the owner turns AI tags on.

| File | What | Size (bytes) | SHA-256 |
|---|---|---|---|
| `siglip2_base_patch16_256_vision.onnx` | picture model, standard | 371,941,281 | `01612793077b95594092cd0ce99d260ddb0c36158c91bc76cdb971852e12752c` |
| `siglip2_base_patch16_256_vision_quantized.onnx` | picture model, light (8-bit weights) | 101,391,515 | `54d92bd57667ef3996055f61e65d28ea1a6b6de04b10f90bdb5b4d3893e3b7ad` |
| `tag_words.bin` | the 562 tag words and their fingerprints | 1,730,663 | `2f4777f7c2f7d046ac9d13e36eb08cda954009371168e78f1f732783a7fd0545` |
| `siglip2_base_patch16_256_text.onnx` | text model (makes `tag_words.bin`; the server does not use it yet) | 1,129,409,018 | `66266e7ed82b533fef666bc74ec1894df87ce0e498742803a732af4d7191432d` |

Release: `models-2026-11`. Source: `google/siglip2-base-patch16-256` on Hugging Face, revision
`3f9f96cb90da5dbc758b01813f2f6f1aee24c1ab`. Changes from the source: converted to ONNX (opset 17),
picture and text halves as separate files, each with one output (`pooler_output`, 768 numbers);
the light file also has the weights of its matrix multiplications stored as 8-bit numbers.

## Making the files

Needs Docker, about 6 GB of disk and 8 GB of memory; takes about two minutes after the downloads.
Put at least five test pictures (JPEG or PNG) in `pics/`.

```sh
mkdir -p out hf pics
docker run --rm -m 12g --cpus 8 -v "$PWD:/w" -v "$(git rev-parse --show-toplevel)/scripts/photos-models:/src:ro" \
  -e HF_HOME=/w/hf -e PYTHONDONTWRITEBYTECODE=1 python:3.12-slim bash -c '
  pip install -q --no-cache-dir --extra-index-url https://download.pytorch.org/whl/cpu -r /src/requirements.txt &&
  python -I /src/convert_siglip2.py --out /w/out --pictures /w/pics'
```

The script stops with an error unless the standard picture model and the text model give the same
fingerprints as the PyTorch original (cosine above 0.999) for every test picture and every word.
It writes `out/manifest.json` with sizes, SHA-256s, tool versions and the checks. With the pinned
versions in `requirements.txt`, two runs gave byte-identical files.

Measured for the published files (5 pictures, 562 words):

| Check | Result |
|---|---|
| Standard picture model against PyTorch | cosine 1.000000 on all 5 pictures, same top tags |
| Text model against PyTorch | cosine 1.000000 at worst over 562 words |
| Light picture model against PyTorch | cosine 0.59 to 0.87: a different, rougher fingerprint |

The light model is a real trade: a quarter of the download, but its fingerprints are not
interchangeable with the standard model's, and its tags are less exact. (The community-made 8-bit
file we tried first measured the same against the original: 0.59 to 0.85 on the same pictures.)
Fingerprints are stored per model for this reason.

## The word file

`tag-words.txt` is the list, one tag per line. Each word's fingerprint is the text model's answer
to `this is a photo of <word>.` (lower case, 64 tokens, padded), scaled to length 1.

Format of `tag_words.bin` (read by `photos/tag_worker.rs`):

1. one header line: `starbase-tag-words 1 <words> <numbers per word>` (here `562 768`);
2. the words, one per line (UTF-8, at most 64 bytes each, lines end with `\n`);
3. every word's fingerprint in the same order, as little-endian 32-bit floats.

## Publishing a change

- Model files are never replaced in place. A new file goes into a new release (`models-<year>-<month>`),
  and the address, SHA-256 and size in `starsheets/crates/server/src/photos/ml.rs` change with it.
- A new word list means a new `tag_words.bin`: publish it in a new release, update its address and
  SHA-256 in `photos/tag_worker.rs`, and raise `TAGS_VERSION` in `photos/tags.rs` so pictures are
  tagged again.
- Keep the licence note in the release text: SigLIP 2 is Google's work under Apache-2.0, and the
  files are converted (and, for the light one, quantized) by us.

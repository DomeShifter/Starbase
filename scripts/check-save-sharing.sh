#!/usr/bin/env bash
# Docs and Slides save through the same shared code (card 349). Fails when one of those helpers is written a second
# time in either app: by its name, or by what it does when it has another name. Comments and tests don't count.
#   scripts/check-save-sharing.sh             checks stardocs/app/src and slides/app/src
#   scripts/check-save-sharing.sh --self-test one copy per rule, in each app, must be refused
set -euo pipefail
cd "$(dirname "$0")/.."
exec python3 - "$@" <<'PY'
import pathlib, re, sys

FILE, RULES = "starbase_design::browser_file", "starbase_design::save_rules"
# rule: (pattern, what to use instead, a copy the self-test plants)
WATCH = {
    "name": (r"\bfn (api|enc|now|query_param|header|reason|go_home|home_address|sign_in_address|sign_in_and_return|sign_out|restored_words|set_title|put_kept|fetch|fetch_with)\((?!\s*&)", FILE, "fn go_home(folder: &str) {}"),
    "request": (r"fetch_with_request|fetch_with_str|RequestInit::new|\"If-Match\"", f"{FILE}::fetch", "let r = w\n    .fetch_with_request(&q);"),
    "leaving": (r"\"keepalive\"", f"{FILE}::put_kept", 'set(&i, &"keepalive".into());'),
    "encode": (r"encode_uri_component|%\{\w*:02X\}", f"{FILE}::enc", "js_sys::encode_uri_component(s);"),
    "address": (r"\.\./\?(dir|next)=", f"{FILE}::home_address or sign_in_address", 'format!("../?dir={}", e(f));'),
    "title": (r"\} - Starbase ", f"{FILE}::title", 'format!("{stem} - Starbase Docs");'),
    "parameter": (r"UrlSearchParams[^;{}]*\.get\(", f"{FILE}::query_param", "UrlSearchParams::new_with_str(&s)\n    .ok()?\n    .get(k)"),
    "sign out": (r"api/logout", f"{FILE}::sign_out", 'post("api/logout");'),
    "reason": (r"\"error \{", f"{FILE}::reason", 'format!("error {code}");'),
    "restored": (r"was restored\. Your", f"{FILE}::restored_words", 'format!("{n} was restored. Your changes");'),
    "copy name": (r"\(conflicted copy\)", f"{RULES}::conflicted_copy", 'format!("{s} (conflicted copy).docx");'),
    "copy": (r"\bcopy_in_own_files\b", f"{FILE}::keep_copy", "if copy_in_own_files(code, &folder) {}"),
    "save": (r"\"PUT\"", "the one save in the app's server.rs", 'let put = (\n    "PUT",\n    url);'),
    "retry": (r"Option<\(String, Vec<u8>, f64\)>", "starbase_design::save_queue", "retry: Option<(String, Vec<u8>, f64)>,"),
}
DESKTOP = "the desktop's own, one for both with slice 9 or 10 of card 349"
# (file, rule): (how many there are today, why). One more fails, and so does one fewer: the list only shrinks.
ALLOWED = {
    ("stardocs/app/src/server.rs", "save"): (1, "the one save"),
    ("slides/app/src/server.rs", "save"): (1, "the one save"),
    ("stardocs/app/src/serverfile.rs", "save"): (1, DESKTOP),
    ("slides/app/src/serverfile.rs", "save"): (1, DESKTOP),
    ("stardocs/app/src/serverfile.rs", "encode"): (1, DESKTOP),
    ("slides/app/src/serverfile.rs", "encode"): (1, DESKTOP),
    ("stardocs/app/src/serverfile.rs", "name"): (2, DESKTOP + " (enc, and a reason with the desktop's words)"),
    ("slides/app/src/serverfile.rs", "name"): (2, DESKTOP + " (enc, and a reason with the desktop's words)"),
    ("stardocs/app/src/localfile.rs", "retry"): (1, DESKTOP),
    ("slides/app/src/localfile.rs", "retry"): (1, DESKTOP),
    ("stardocs/app/src/native.rs", "title"): (1, "the desktop window's title, with words for a file without a name"),
    ("slides/app/src/native.rs", "title"): (1, "the desktop window's title, with words for a file without a name"),
    ("stardocs/app/src/comment_ids.rs", "name"): (1, "not a copy: writes the X-Comment-Ids header"),
    ("stardocs/app/src/grammar.rs", "request"): (2, "the grammar check: sends text and has its own words"),
    ("slides/app/src/public_web.rs", "request"): (2, "the public link's page, which has no signed-in person"),
    ("slides/app/src/public_web.rs", "name"): (1, "the public link's page, which has no signed-in person"),
}

def code(text):
    """The file without its comments and its inline test modules."""
    text = re.sub(r"(?m)^\s*//.*$", "", text)
    return re.sub(r"(?ms)^#\[cfg\((all\()?test\b[^\n]*\nmod \w+ \{.*?^\}", "", text)

def read():
    return {str(p): p.read_text() for app in ("stardocs", "slides") for p in sorted(pathlib.Path(app, "app/src").rglob("*.rs"))
            if not re.search(r"(_|/)tests?\.rs$", str(p))}

def faults(files):
    out = []
    for path, text in files.items():
        text = code(text)
        for rule, (pattern, instead, _) in WATCH.items():
            n = len(re.findall(pattern, text))
            may = ALLOWED.get((path, rule), (0, ""))[0]
            if n > may:
                out.append((path, rule, f"{n} found, {may} allowed: use {instead}"))
            elif n < may:
                out.append((path, rule, f"{n} found, {may} allowed: lower the number in this script's list"))
    out += [(p, r, "on this script's list, but the file is gone") for p, r in ALLOWED if p not in files]
    return out

files = read()
if len(files) < 40:
    sys.exit(f"check-save-sharing: only {len(files)} files found, so nothing was checked")
if sys.argv[1:] == ["--self-test"]:
    bad, base = [], faults(files)
    for rule, (_, _, copy) in WATCH.items():
        for path in ("stardocs/app/src/planted.rs", "slides/app/src/server.rs"):  # a new file, and one that is there
            got = [f[:2] for f in faults({**files, path: files.get(path, "") + "\n" + copy + "\n"}) if f not in base]
            if got != [(path, rule)]:
                bad.append(f"{rule} in {path}: got {got}")
        quiet = "\n".join("// " + line for line in copy.split("\n")) + "\n#[cfg(test)]\nmod tests {\n" + copy + "\n}\n"
        if faults({**files, "slides/app/src/planted.rs": quiet}) != base:
            bad.append(f"{rule}: a comment or a test was taken for a copy")
    if faults({**files, "stardocs/app/src/grammar.rs": ""}) == base:
        bad.append("an entry of the list that is no longer needed passed")
    sys.exit("self-test FAILED:\n  " + "\n  ".join(bad) if bad else print(f"check-save-sharing: self-test ok, {len(WATCH)} rules"))
found = faults(files)
if found:
    print("Docs and Slides share their save code (card 349); a second copy was found:")
    sys.exit("\n".join(f"  {path}: {rule}: {why}" for path, rule, why in found))
print(f"check-save-sharing: ok, {len(files)} files")
PY

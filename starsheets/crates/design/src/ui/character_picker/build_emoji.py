#!/usr/bin/env python3
"""Writes `emoji.tsv` beside this file (card 625): every emoji the character picker offers, with its name, our
search words, Unicode's, and where a skin tone goes.

Which emoji, their order and tabs: Unicode's emoji-test.txt. Names and search words: CLDR's English annotations (en,
en-001, en-GB) and derived annotations (en). All under the Unicode License v3 (see NOTICE). ALSO, WORDS and OLD are ours.
Run: python3 -I build_emoji.py emoji-test.txt derived-en.json en.json en-001.json en-GB.json

A line: the emoji, name, words that count as much as the name, other words, and the characters (by number) that take the
skin tone. A line that begins with a tab opens a tab: its name and the picture on its button.
"""
import json, os, re, sys

HERE = os.path.dirname(os.path.abspath(__file__))
emoji_test, *cldr = sys.argv[1:]
TABS = {
    "Smileys & Emotion": ("Smileys", "😀"), "People & Body": ("People", "👋"), "Animals & Nature": ("Animals and nature", "🐻"),
    "Food & Drink": ("Food", "🍎"), "Travel & Places": ("Travel", "✈️"), "Activities": ("Activities", "⚽"), "Objects": ("Objects", "💡"),
    "Symbols": ("Symbols", "💟"), "Flags": ("Flags", "🏁"),
}
# These count as much as the name: what people here type for it.
ALSO = {
    "🇬🇧": "uk gb britain british great england", "🇺🇸": "usa us america american", "🇦🇪": "uae emirates dubai", "🇪🇺": "eu europe european",
    "🇳🇱": "holland dutch", "🇨🇭": "swiss", "🇩🇪": "german", "🇫🇷": "french", "🇪🇸": "spanish", "🇮🇹": "italian", "🇵🇹": "portuguese", "🇮🇪": "irish eire",
    "🇧🇪": "belgian", "🇦🇹": "austrian", "🇵🇱": "polish", "🇬🇷": "greek", "🇸🇪": "swedish", "🇳🇴": "norwegian", "🇩🇰": "danish", "🇫🇮": "finnish",
    "🇮🇸": "icelandic", "🇨🇿": "czech republic", "🇹🇷": "turkey turkish", "🇺🇦": "ukrainian", "🇷🇺": "russian", "🇨🇳": "chinese", "🇯🇵": "japanese",
    "🇰🇷": "korea korean", "🇮🇳": "indian", "🇵🇰": "pakistani", "🇧🇩": "bangladeshi", "🇳🇬": "nigerian", "🇿🇦": "african", "🇦🇺": "australian aussie",
    "🇳🇿": "nz kiwi", "🇨🇦": "canadian", "🇧🇷": "brazilian", "🇲🇽": "mexican", "🇦🇷": "argentinian", "🇮🇱": "israeli", "🇵🇸": "palestine palestinian",
    "🇭🇰": "hong kong", "🇻🇦": "vatican", "🇨🇩": "congo drc", "🇨🇮": "ivory coast", "🇲🇲": "burma", "🇸🇿": "swaziland", "🇲🇰": "macedonia",
    "🏴󠁧󠁢󠁥󠁮󠁧󠁿": "english", "🏴󠁧󠁢󠁳󠁣󠁴󠁿": "scottish", "🏴󠁧󠁢󠁷󠁬󠁳󠁿": "welsh", "🏳️‍🌈": "pride gay lgbt", "🏳️‍⚧️": "trans pride",
    "🙏": "thank you thanks please pray", "👏": "well done clap bravo congratulations", "👍": "yes good like ok", "👎": "no bad dislike",
    "👌": "ok okay perfect", "🎉": "party congratulations congrats hooray celebrate", "☕": "cup of tea coffee cuppa brew", "🍵": "green tea",
    "🫖": "tea", "🍟": "chips fries", "🍿": "crisps snack", "🥔": "crisps", "🍬": "sweets sweet", "🍭": "sweets lolly", "🍪": "biscuit", "🗑️": "rubbish bin",
    "🚮": "rubbish litter", "👩": "mum mummy mother", "👩‍👧": "mum", "👨": "dad daddy father", "👵": "gran granny nan", "👴": "grandad grandpa",
    "👶": "baby", "🧥": "jumper", "🧶": "jumper wool", "👕": "jumper top", "👖": "trousers", "🩲": "pants", "👟": "trainers", "👢": "wellies",
    "📝": "exam test essay homework notes write", "🎓": "university uni degree graduate graduation", "🏫": "school university college",
    "🧑‍🎓": "university graduate", "📚": "study library revision reading", "✏️": "write exam", "🧪": "science experiment", "🧠": "psychology mind",
    "🔬": "science", "📊": "statistics chart graph", "📈": "graph increase", "📉": "graph decrease", "❤️": "love", "💔": "heartbreak",
    "✅": "done tick yes check correct", "✔️": "tick done yes", "☑️": "tick", "❌": "cross wrong no", "⚠️": "caution", "⭐": "favourite", "🔥": "hot lit",
    "💡": "idea", "🚀": "launch", "😂": "lol haha laugh", "🤣": "lol rofl", "😀": "smile happy", "🙂": "smile", "😊": "happy smile blush", "😄": "smile happy",
    "😢": "sad cry", "😭": "sad cry", "🙁": "sad", "😡": "angry", "😠": "angry", "😴": "sleep asleep tired", "😱": "shock", "😮": "wow", "🤔": "hmm think",
    "🤷": "dunno", "🤦": "facepalm", "🤞": "good luck fingers crossed", "🍀": "good luck lucky", "💪": "strong", "😎": "cool", "👋": "wave hello hi bye goodbye", "👀": "look",
    "💯": "perfect full marks", "🎂": "birthday happy", "🎁": "present", "🏆": "win winner", "🥇": "first gold winner", "🎄": "xmas christmas", "🎅": "christmas",
    "🎃": "halloween pumpkin", "🐣": "easter", "🐰": "easter bunny", "🚗": "car", "🚙": "car", "🚕": "cab", "🚌": "bus", "🚆": "train", "🚇": "tube underground",
    "🚚": "lorry", "🚛": "lorry", "✈️": "plane flight holiday", "🛫": "plane", "🏖️": "holiday seaside", "🚲": "bike", "🏍️": "motorbike", "⛽": "petrol",
    "🚦": "traffic lights", "🏠": "home", "🛒": "shopping trolley", "🛍️": "shopping", "💷": "pounds sterling money quid", "💶": "euros money",
    "💰": "money", "📱": "mobile phone", "📞": "phone call", "💻": "computer laptop", "📧": "email mail", "📅": "date diary", "🗓️": "diary",
    "⏰": "alarm clock time", "📎": "attachment", "📌": "pin", "🔑": "key", "🔒": "locked", "☔": "rain umbrella", "🌧️": "rain raining", "☀️": "sun sunny",
    "❄️": "snow", "🌍": "earth world", "🍺": "beer pint pub", "🍻": "cheers", "🥂": "cheers", "🍷": "wine", "🍰": "cake", "🧁": "cake bun fairy", "🍫": "chocolate",
    "🍔": "burger", "🌽": "sweetcorn", "🍆": "aubergine", "🥒": "courgette", "🍦": "ice cream", "🍽️": "dinner", "🥘": "dinner", "⚽": "football", "🏈": "american",
    "🏃": "run", "🚶": "walk", "🏊": "swim", "🛏️": "bed", "🚽": "loo toilet", "🚻": "toilets loo", "🧻": "loo roll", "🩹": "plaster", "💊": "tablet medicine",
    "🔌": "plug", "🔦": "torch", "🔧": "spanner", "✂️": "scissors", "🎵": "music", "🎶": "music", "🐶": "dog", "🐱": "cat", "🐴": "horse", "🐮": "cow",
    "🐷": "pig", "🐭": "mouse", "🐻": "bear", "🐑": "sheep", "🌹": "rose", "🌸": "flower", "🌳": "tree", "♻️": "recycle", "♿": "disabled accessible",
    "➡️": "arrow", "ℹ️": "info", "🆗": "ok", "🔴": "dot", "🟢": "dot", "👨‍👩‍👧‍👦": "family", "💑": "couple", "👻": "ghost halloween", "💩": "poo",
    "💤": "sleep", "🤢": "sick ill", "🤒": "ill sick poorly", "🤧": "cold", "🥳": "party birthday", "😷": "ill", "🥱": "bored tired", "🙄": "eye roll",
}
# Every word the first, small picker of Docs knew: they must go on finding what they found.
OLD = {}
for line in open(os.path.join(HERE, "emoji-first-picker.tsv"), encoding="utf-8"):
    emoji, words = line.rstrip("\n").split("\t")
    OLD[emoji] = words

SKIN = [chr(c) for c in range(0x1F3FB, 0x1F400)]
VS = "\ufe0f"
notes = [json.load(open(p, encoding="utf-8")) for p in cldr]
notes = [n[next(iter(n))]["annotations"] for n in notes]
bare = lambda t: t.replace(VS, "")

emoji, group = [], None
for line in open(emoji_test, encoding="utf-8"):
    if line.startswith("# group:"):
        group = line.split(":", 1)[1].strip()
    m = re.match(r"^([0-9A-F ]+?)\s*;\s*fully-qualified\s*# \S+ E\S+ (.*)$", line)
    if m:
        emoji.append(("".join(chr(int(x, 16)) for x in m[1].split()), group, m[2]))
known = {bare(t) for t, *_ in emoji}


def with_tone(text, places, tone):
    out, skip = "", False
    for i, c in enumerate(text):
        if not (skip and c == VS):
            out += c
        skip = i in places
        if skip:
            out += tone
    return out


def places(text):
    """The characters that take the tone, so that all five make an emoji of Unicode's list."""
    people = [i for i, c in enumerate(text) if any(bare(with_tone(text, [i], s)) in known for s in SKIN)]
    found = [i for i in people if all(bare(with_tone(text, [i], s)) in known for s in SKIN)]
    both = [i for i, c in enumerate(text) if c not in "\u200d\ufe0f"]
    pairs = [(a, b) for a in both for b in both if a < b and all(bare(with_tone(text, [a, b], s)) in known for s in SKIN)]
    # Couples get it twice: with one tone alone the other would stay yellow.
    return list(pairs[0]) if pairs else found[:1]


def tidy(words, have, skip=("of", "the", "with", "a", "and")):
    out = []
    for w in words.lower().replace("\t", " ").split():
        w = w.strip(",;:.()[]’“”!") if len(w) > 1 else w
        if w and w not in have and w not in skip:
            have.add(w)
            out.append(w)
    return " ".join(out)


rows, last, seen = [], None, set()
toned = 0
for text, group, english in emoji:
    if group == "Component" or any(s in text for s in SKIN):
        continue
    if group != last:
        rows.append("\t" + "\t".join(TABS[group]))
        last = group
    found = [n.get(text) or n.get(bare(text)) or {} for n in notes]
    name = next((f["tts"][0] for f in reversed(found) if f.get("tts")), english)
    code = "".join(chr(ord(c) - 0x1F1E6 + 97) for c in text) if group == "Flags" and all(0x1F1E6 <= ord(c) <= 0x1F1FF for c in text) else ""
    have = set(re.findall(r"[^\W_]+", name.lower()))
    also = tidy(ALSO.pop(text, ""), have, ())
    words = tidy(" ".join([code, OLD.pop(text, "")] + [w for f in found for w in f.get("default", [])]), have)
    at = places(text)
    toned += bool(at)
    assert max(at, default=0) < 10 and text not in seen
    seen.add(text)
    rows.append("\t".join([text, name, also, words, "".join(map(str, at))]).rstrip("\t"))
assert not ALSO and not OLD, (ALSO, OLD)
with open(os.path.join(HERE, "emoji.tsv"), "w", encoding="utf-8") as f:
    f.write("\n".join(rows) + "\n")
print(f"{len(seen)} emoji, {toned} with a skin tone, {len(rows) - len(seen)} tabs")

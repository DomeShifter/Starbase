#!/usr/bin/env python3
"""Writes `words.tsv` and `tabs.tsv` beside this file (card 626): the special characters the character
picker offers, with their names, search words and tabs.

Names: the Unicode Character Database (UnicodeData.txt), in plain words. Search words: CLDR's English
annotations (en, en-001, en-GB). Both under the Unicode License v3 (see NOTICE). The tabs, OWN and NAMES are ours.
Run: python3 -I build_words.py REPO UnicodeData.txt en.json en-001.json en-GB.json   (needs fonttools)
The order in words.tsv is the order of the finds: the tabs' characters as the tabs have them, then Unicode's.
"""
import json, os, re, sys
from fontTools.ttLib import TTFont

HERE = os.path.dirname(os.path.abspath(__file__))
repo, unicode_data, *cldr = sys.argv[1:]

CATEGORY, NAME, PARTS = {}, {}, {}
for line in open(unicode_data, encoding="utf-8"):
    f = line.split(";")
    c = int(f[0], 16)
    NAME[c], CATEGORY[c] = f[1], f[2]
    if f[5] and not f[5].startswith("<"):
        PARTS[c] = [int(x, 16) for x in f[5].split()]


def base(c):
    while c in PARTS:
        c = PARTS[c][0]
    return c


def latin(letters):
    """All accented forms of each letter: the small ones, then the capitals."""
    extra = {"a": "æ", "d": "đð", "h": "ħ", "i": "ı", "l": "ł", "n": "ŋ", "o": "øœ", "s": "ß", "t": "þŧ"}
    big = {"a": "Æ", "d": "ĐÐ", "h": "Ħ", "l": "Ł", "n": "Ŋ", "o": "ØŒ", "s": "ẞ", "t": "ÞŦ"}
    pool = [*range(0xC0, 0x180), *range(0x1CD, 0x1DD), *range(0x218, 0x21C), 0x1E80, 0x1E81, 0x1E82, 0x1E83, 0x1E84, 0x1E85, 0x1EBD, 0x1EBC, 0x1EF2, 0x1EF3]
    order = [0x301, 0x300, 0x302, 0x308]  # a á à â ä, then the rest by code
    rank = lambda c: (order.index(PARTS[c][1]) if PARTS[c][1] in order and PARTS[c][0] < 0x80 else 9, c)
    out = []
    for l in letters:
        for case, more in ((l, extra), (l.upper(), big)):
            out += [chr(c) for c in sorted((c for c in pool if c in PARTS and base(c) == ord(case)), key=rank)] + list(more.get(l, ""))
    return out


def run(a, b):
    return [chr(c) for c in range(a, b + 1) if c in NAME]


TABS = [
    ("Punctuation", list("–—‘’“”…•·«»†‡§¶′″©®™‹›„‚‴¡¿‽ªº№℠‖¦‾‿⁂⁎⁑※‰‱⁄‒―‐‥‣◦⁃´`¨¸¯^~!\"#%&'()*,-./:;?@[\\]_{|}")),
    ("Maths and statistics", list("±×÷−≤≥≠≈∞√∑∂∆∝½¼¾°") + ["χ²", "η²", "R²", "x̄", "X̄", "p̂"] + list(
        "αβμσρω²³¹⁰⁴⁵⁶⁷⁸⁹⁺⁻⁼⁽⁾ⁿⁱ₀₁₂₃₄₅₆₇₈₉₊₋₌₍₎ₐₑᵢⱼₖₙₓ⅓⅔⅛⅜⅝⅞⅕⅖⅗⅘⅙⅚+=<>¬∓∕∗∙⋅∏∫∬∮∇∛∜≡≢≅≃∼≪≫≮≯≰≱⊥∥∠∟∴∵∈∉∋∅∩∪⊂⊃⊄⊆⊇∀∃∄∧∨⊕⊗ℕℤℚℝℂℓ℃℉Ω℮⌈⌉⌊⌋")),
    ("Greek", list("αβγδεζηθικλμνξοπρσςτυφχψωΑΒΓΔΕΖΗΘΙΚΛΜΝΞΟΠΡΣΤΥΦΧΨΩάέήίόύώϊϋΐΰΆΈΉΊΌΎΏΪΫϑϕϖϰϱϵ")),
    ("Phonetic", list("əɪʊɛɔæʌɑɒɜɐaeiouθðʃʒŋɡʔːˈˌɹɾɫʍjʧʤɨʉɯɤøœɶɘɵɞɚɝʏɱɲɳɴɓɗɖɟɠʄʛɸβɣʁχʀħʕʜʢʡɕʑʂʐɬɮɻɽɺɭʎʟʋɰɥɦɧʝçʈʘǀǃǂǁʰʷʲˠˤˡⁿˑ‿↗↘ʼ˥˦˧˨˩")),
    ("Accented letters", latin("aeioucnsydgjhklrtzw")),
    ("Currency", list("£€$¥¢¤ƒ") + run(0x20A0, 0x20C0)),
    ("Arrows", list("→←↑↓↔↕⇒⇐⇑⇓⇔⇕↗↘↙↖➔➜➤➢↦↤↳↲↰↱↵↩↪↺↻⇄⇅⇆⇌⇋⇢⇠⟵⟶⟷⟸⟹⟺↠↞↣↝↯⇧⇥⇤⇨⇦⇩⇪")),
    ("Shapes and ticks", list("✓✔✗✘☐☑☒★☆●○■□▪▫▲△▼▽▶▷◀◁◆◇◊◉◎◯◐◑♠♣♥♦♡♢♤♧♪♫♩♬♭♮♯♀♂") + run(0x2460, 0x2473) + run(0x2776, 0x277F)),
    ("Cyrillic", run(0x430, 0x44F) + run(0x410, 0x42F) + list("ёєіїґўђѓѕјљњћќџЁЄІЇҐЎЂЃЅЈЉЊЋЌЏ")),
]
# Characters nobody can see: shown as rows with what they are for, never as an empty tile.
UNSEEN = [
    (0xA0, "Non-breaking space", "Keeps two words on one line", "nbsp hard fixed no break"),
    (0x2011, "Non-breaking hyphen", "Keeps a word with a hyphen on one line", "hard fixed no break dash nb"),
    (0xAD, "Optional hyphen", "Shows only where the line breaks", "soft discretionary dash shy"),
    (0x2002, "En space", "Half as wide as the letters are high", "wide gap"),
    (0x2003, "Em space", "As wide as the letters are high", "wide gap"),
    (0x2005, "Quarter space", "A quarter of an em space", "four per em gap thin narrow"),
    (0x200B, "Optional break", "Lets a long word break here, without a hyphen", "zero width space no width zwsp"),
    (0x2060, "No break", "Stops the line from breaking here", "word joiner zero width no width"),
]
NAMES = {  # better names than Unicode's
    "–": "en dash", "—": "em dash", "‘": "left single quotation mark", "’": "right single quotation mark or apostrophe",
    "“": "left double quotation mark", "”": "right double quotation mark", "…": "ellipsis", "·": "middle dot", "«": "left double angle quotation mark",
    "»": "right double angle quotation mark", "¶": "paragraph mark", "§": "section sign", "©": "copyright sign", "®": "registered sign",
    "™": "trademark sign", "′": "prime", "″": "double prime", "½": "one half", "¼": "one quarter", "¾": "three quarters", "∑": "sum", "∏": "product",
    "∆": "increment", "∂": "partial differential", "✗": "cross mark", "✘": "heavy cross mark", "✓": "tick", "✔": "heavy tick", "☐": "empty tick box",
    "☑": "tick box with tick", "☒": "tick box with cross", "ʃ": "phonetic letter esh", "ə": "phonetic letter schwa", "ð": "eth", "þ": "thorn", "ß": "sharp s",
    "æ": "letter ae", "Æ": "capital letter ae", "œ": "letter oe", "Œ": "capital letter oe", "-": "hyphen", ".": "full stop", "/": "slash", "\\": "backslash",
    "_": "underscore", "&": "ampersand", "`": "grave accent", "^": "circumflex accent", "{": "left curly bracket", "}": "right curly bracket",
    "(": "left round bracket", ")": "right round bracket", "|": "vertical bar", "!": "exclamation mark", "'": "straight apostrophe", '"': "straight quotation mark",
    "¡": "upside-down exclamation mark", "¿": "upside-down question mark", "º": "masculine ordinal", "ª": "feminine ordinal", "∙": "bullet operator",
    "⋅": "dot operator", "→": "right arrow", "←": "left arrow", "↑": "up arrow", "↓": "down arrow", "↔": "left right arrow", "↕": "up down arrow",
    "∝": "proportional to", "∼": "tilde operator", "∅": "empty set", "℃": "degrees Celsius", "℉": "degrees Fahrenheit", "ː": "phonetic length mark",
    "ˈ": "primary stress", "ˌ": "secondary stress", "ʔ": "glottal stop", "χ²": "chi squared", "η²": "eta squared", "R²": "R squared", "x̄": "x bar",
    "X̄": "X bar", "p̂": "p hat", "∞": "infinity", "√": "square root", "∛": "cube root", "∜": "fourth root", "\u00B5": "micro sign", "\u2126": "ohm sign",
}
OWN = {  # our own search words: they count as much as the name
    "Ω": "ohm resistance", "∓": "",
    "–": "range short dash ndash", "—": "long dash mdash", "…": "three dots", "•": "bullet point dot", "·": "centred interpunct", "’": "curly quote",
    "‘": "curly quote", "“": "curly quote speech marks", "”": "curly quote speech marks", '"': "speech marks quote", "'": "quote", "†": "footnote deceased",
    "§": "paragraph law", "¶": "pilcrow", "′": "minutes feet", "″": "seconds inches", "±": "plus or minus sd error", "×": "times multiply by", "÷": "divide divided by",
    "−": "subtract negative", "≤": "at most smaller", "≥": "at least greater", "≠": "unequal does not equal is not", "≈": "about approximately roughly", "∑": "sigma total summation",
    "∆": "delta change difference", "°": "degrees temperature angle", "χ²": "chi square test", "η²": "effect size partial", "R²": "r square variance explained",
    "x̄": "mean average xbar", "X̄": "mean average xbar", "p̂": "phat estimate proportion", "∞": "endless", "√": "sqrt radical", "²": "squared square power",
    "³": "cubed cube power", "½": "1/2 half", "¼": "1/4 fourth", "¾": "3/4", "⅓": "1/3", "⅔": "2/3", "⅛": "1/8", "μ": "mu mean micro", "σ": "sd standard deviation",
    "ρ": "correlation spearman", "α": "cronbach significance", "∴": "so", "∝": "varies", "∈": "in member", "¬": "negation", "ə": "uh", "✓": "check checkmark correct yes done right",
    "✔": "check checkmark correct yes done", "✗": "x wrong no incorrect ballot", "✘": "x wrong no incorrect ballot", "☐": "checkbox ballot unchecked", "☑": "checkbox ballot checked done",
    "☒": "checkbox ballot x", "★": "favourite rating", "☆": "favourite rating outline empty", "●": "dot filled bullet", "○": "dot empty bullet", "■": "filled box bullet", "□": "empty box",
    "£": "gbp sterling quid money uk", "€": "eur money", "$": "usd money", "¥": "jpy cny yuan", "→": "next leads to then", "⇒": "implies therefore", "⇔": "if and only if iff",
    "⇌": "equilibrium reversible reaction", "↵": "enter return", "ß": "german eszett ss", "ẞ": "german eszett", "ñ": "enye spanish", "ç": "french", "ø": "danish norwegian",
    "å": "ring danish swedish", "ł": "polish", "№": "no", "‰": "per thousand", "#": "hash", "@": "at", "&": "and", "%": "per cent", "~": "about", "♥": "love", "♪": "music",
    "♫": "music", "♯": "music", "♭": "music", "♀": "woman", "♂": "man", "‽": "question exclamation", "ʃ": "sh", "ʒ": "zh", "θ": "th", "ð": "th", "ŋ": "ng", "ʧ": "ch", "ː": "long colon",
}
ACCENTS = {"DIAERESIS": "umlaut two dots", "TILDE": "squiggle", "CARON": "hacek", "CEDILLA": "tail", "MACRON": "bar line"}
# Shown as emoji by themselves (Emoji_Presentation, below U+1F000): those belong to the emoji half.
EMOJI = set(map(ord, "⌚⌛⏩⏪⏫⏬⏰⏳◽◾☔☕♈♉♊♋♌♍♎♏♐♑♒♓♿⚓⚡⚪⚫⚽⚾⛄⛅⛎⛔⛪⛲⛳⛵⛺⛽✅✊✋✨❌❎❓❔❕❗➕➖➗➰➿⬛⬜⭐⭕"))

fonts = [f"{repo}/starsheets/crates/design/roboto/Roboto-Regular.ttf"]
fonts += [f"{repo}/stardocs/app/fonts/{n}-Regular.ttf" for n in ("Arimo", "NotoEmoji", "office/Carlito", "office/Caladea", "office/StarbaseSymbols")]
fonts += [f"{repo}/stardocs/upstream/wordcraft/assets/fonts/{n}-Regular.ttf" for n in ("SourceSans3", "SourceSerif4", "Inter", "JetBrainsMono")]
drawn = set()
for p in fonts:
    drawn |= set(TTFont(p, lazy=True).getBestCmap())


def offered(c):
    hebrew = 0x590 <= c < 0x800 or 0xFB1D <= c <= 0xFDFF or 0xFE70 <= c < 0xFF00
    unseen = CATEGORY.get(c, "Cn") in ("Cc", "Cf", "Cn", "Co", "Cs", "Zs", "Zl", "Zp") or 0xFE00 <= c <= 0xFE0F or c in (0x34F, 0x2011)
    return c in drawn and c < 0x1F000 and not hebrew and not unseen and c not in EMOJI


def plain(text):
    """The name in plain words, and more words to find it by."""
    if text in NAMES:
        return NAMES[text], "", NAME[ord(text)].lower() if len(text) == 1 else ""
    c = ord(text)
    n = NAME[c]
    accents = " ".join(w for k, w in ACCENTS.items() if k in n and " WITH " in n)
    more = ""
    m = re.fullmatch(r"(LATIN|GREEK|CYRILLIC) (SMALL|CAPITAL) (LETTER|LIGATURE) (.+)", n)
    if not m:
        n = re.sub(r"\b(LATIN|GREEK|CYRILLIC)\b", lambda w: w[0].capitalize(), n.replace("BLACK ", "SOLID ") if 0x2500 <= c < 0x2800 else n)
        return "".join(w if w.istitle() and w != "X" else w.lower() for w in re.split(r"(\W+)", n)), accents, more + (" black" if "BLACK" in NAME[c] else "")
    script, case, _, rest = m.groups()
    capital = case == "CAPITAL"
    letter, _, accent = rest.partition(" WITH ")
    if accent:
        accent = " with " + accent.lower() + (" accent" if accent.split()[-1] in ("ACUTE", "GRAVE", "CIRCUMFLEX") else "")
    if script == "LATIN" and len(letter) == 1:
        return (letter if capital else letter.lower()) + accent, accents, more + (" capital" if capital else "") + " latin letter"
    if script == "LATIN":
        return ("capital letter " if capital else "phonetic letter " if 0x250 <= c < 0x2B0 else "letter ") + letter.lower() + accent, accents, more + " latin"
    return script.capitalize() + (" capital" if capital else "") + " letter " + letter.lower() + accent, accents, more


annotations = [json.load(open(p, encoding="utf-8")) for p in cldr]
annotations = [a[next(iter(a))]["annotations"] for a in annotations]


def words(text):
    """The name, the words that count as much as the name (ours), and the other search words."""
    name, accents, more = plain(text)
    found = [w for a in annotations for v in a.get(text, {}).values() for w in v]
    have, out = set(re.findall(r"\w+", name.lower())), []
    for source in ([OWN.get(text, ""), accents], [more] + found):
        out.append([])
        for w in " ".join(source).lower().replace("\t", " ").split():
            w = w.strip(",;:.()[]’“”") if len(w) > 1 else w
            if w and w not in have and w not in ("of", "the", "with"):
                have.add(w)
                out[-1].append(w)
    return [name] + [" ".join(o) for o in out]


lines, tabs, seen, missing = [], [], set(), []


def add(text):
    if text not in seen:
        seen.add(text)
        lines.append("\t".join([" ".join(f"{ord(c):04X}" for c in text)] + words(text)))


arrows = next(texts for tab, texts in TABS if tab == "Arrows")
for tab, texts in TABS:
    own = []
    for t in dict.fromkeys(texts):
        # The combining marks of the ready-made ones are looked up in the text's own font when shown.
        if len(t) == 1 and not offered(ord(t)):
            missing.append((tab, t, f"{ord(t):04X}"))
        else:
            if tab == "Arrows" or t not in arrows:  # the tones of Phonetic: "arrow" must not find them before →
                add(t)
            own.append(t)
    tabs.append(tab + "\t" + " ".join(own))
unseen = [f"{c:04X}\t{name}\t{more}\t\t{use}" for c, name, use, more in UNSEEN]
lines += unseen
for c in sorted(drawn):
    if offered(c):
        add(chr(c))
for name, rows in (("words.tsv", lines), ("tabs.tsv", tabs)):
    with open(os.path.join(HERE, name), "w", encoding="utf-8") as f:
        f.write("\n".join(rows) + "\n")
print(f"{len(lines)} characters, {len(unseen)} of them unseen; in tabs {sum(len(t.split(chr(9))[1].split(' ')) for t in tabs)}; left out of a tab, no font: {missing}")

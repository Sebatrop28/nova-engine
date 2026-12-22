#!/usr/bin/env python3
"""Regenerate the bundled fonts using FontTools 4.65.0."""

import io
import re
from pathlib import Path
from urllib.request import urlopen

from fontTools import subset
from fontTools.ttLib import TTFont


FONT_DIR = Path(__file__).resolve().parent
UPSTREAM = (
    "https://raw.githubusercontent.com/notofonts/noto-cjk/"
    "f8d157532fbfaeda587e826d4cd5b21a49186f7c/Sans/"
)
COPYRIGHT = "Copyright 2014-2021 Adobe (http://www.adobe.com/)."
RUST_STRING = r'"([^"\\]*)"'


def download(path):
    with urlopen(UPSTREAM + path, timeout=60) as response:
        return response.read()


def encoded_repertoire(encoding):
    codepoints = set()
    for half in range(0xA1, 0xFF):
        for low in range(0xA1, 0xFF):
            for prefix in (b"", b"\x8f") if encoding == "euc_jp" else (b"",):
                encoded = prefix + bytes((half, low))
                codepoints.update(map(ord, encoded.decode(encoding, errors="ignore")))
    return codepoints


def ui_strings():
    source = (FONT_DIR.parent.parent / "src/i18n.rs").read_text(encoding="utf-8")
    names = source.split("pub fn native_name", 1)[1].split("macro_rules!", 1)[0]
    names = re.findall(RUST_STRING, names)
    catalog = source.split("catalog! {", 1)[1].split("\n}", 1)[0]
    rows = re.findall(
        r"^    \w+ =>\s*\(\s*" + (RUST_STRING + r"\s*,\s*") * 6
        + RUST_STRING + r"\s*,?\s*\),$",
        catalog,
        re.MULTILINE,
    )
    if len(rows) != len(re.findall(r"^    \w+ =>", catalog, re.MULTILINE)):
        raise ValueError("Could not parse every catalog row")
    return tuple(
        {ord(char) for text in [*names, *(row[i] for row in rows)]
         for char in text if not char.isspace()}
        for i in (5, 6)
    )


def build(region, folder, encoding, required, license_text):
    upstream_name = f"NotoSansCJK{region.lower()}-Regular.otf"
    data = download(f"OTF/{folder}/{upstream_name}")
    font = TTFont(io.BytesIO(data), recalcTimestamp=False)
    missing = required - font.getBestCmap().keys()
    if missing:
        raise ValueError(f"{region} font lacks catalog glyphs: {sorted(map(chr, missing))}")
    repertoire = encoded_repertoire(encoding) | required
    repertoire.update(range(0x20, 0x100))      # Basic Latin / Latin-1
    repertoire.update(range(0x2000, 0x2070))  # General punctuation
    repertoire.update(range(0x3000, 0x3100))  # CJK punctuation, hiragana and katakana
    repertoire.update(range(0xFE10, 0xFE20))  # Vertical punctuation
    repertoire.update(range(0xFE30, 0xFE50))  # CJK compatibility forms
    repertoire.update(range(0xFE50, 0xFE70))  # Small form variants
    repertoire.update(range(0xFF00, 0xFFF0))  # Halfwidth and fullwidth forms

    options = subset.Options()
    options.layout_features = []
    subsetter = subset.Subsetter(options=options)
    subsetter.populate(unicodes=repertoire)
    subsetter.subset(font)

    family = f"NOVA Editor CJK {region}"
    postscript = f"NovaEditorCJK{region}-Regular"
    names = font["name"]
    for record in list(names.names):
        if record.nameID in (1, 3, 4, 6, 16):
            names.removeNames(nameID=record.nameID)
    for name_id, value in {
        1: family,
        3: postscript,
        4: f"{family} Regular",
        6: postscript,
        13: license_text,
    }.items():
        names.setName(value, name_id, 3, 1, 0x409)
    cff = font["CFF "].cff
    cff.fontNames[0] = postscript
    cff.topDictIndex[0].FamilyName = family
    cff.topDictIndex[0].FullName = f"{family} Regular"
    font.save(FONT_DIR / f"{postscript}.otf")


if __name__ == "__main__":
    license_text = COPYRIGHT + "\n\n" + download("LICENSE").decode("utf-8")
    (FONT_DIR / "OFL.txt").write_bytes(license_text.encode("utf-8"))
    zh, ja = ui_strings()
    build("SC", "SimplifiedChinese", "gb2312", zh, license_text)
    build("JP", "Japanese", "euc_jp", ja, license_text)

#!/usr/bin/env python3
"""Decode the recovered glyph-index text tables into readable text.

`_reference/localization/<lang>/text-glyphs.tsv` stores each of the 395 text
slots as glyph indices into that language's bitmap font atlas, because the
original game has no character encoding at all - it blits atlas cells. Glyphs
0-77 are the shared basic page owned by `stalker_formats::text::BASIC_GLYPHS`;
glyphs 78-117 of the Russian atlas are a Cyrillic-only page recovered by
reading the atlas bitmaps, which is what this module records.

Two ambiguities are inherent to the format and are resolved from context:

  * the Russian build spells `А В Е К М Н О Р С Т У Х Ш` and their lowercase
    forms with the very same cells the English build uses for Latin, so a token
    is read as Latin only when it contains a glyph that has no Cyrillic
    reading at all (`D F G J L N Q R S U V Z`, `d f g i j l n q r t u v z`);
  * the compact font has no cells for digits `0` and `5`, reusing `o` and `s`,
    so a digit neighbour decides which reading applies.

`--emit-ftl` regenerates `crates/stalker-content/languages/ru/ru.ftl` from the
extract plus the authored `[[text.overrides]]` rows of the language manifest,
and `--check` verifies the checked-in catalog still reproduces from both.
"""

from __future__ import annotations

import argparse
import csv
import difflib
import re
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
EXTRACT = ROOT / "_reference/localization"
CATALOG = ROOT / "crates/stalker-content/languages/ru/ru.ftl"

BASIC_GLYPHS = (
    "o1234s6789ABCDEFGHIJKLMNOPQRSTUVWXYZ"
    "abcdefghijklmnpqrtuvwxyz=:.,!?+-#/\\'\"()$%&"
)

# Glyph 77 draws a percent sign; `BASIC_GLYPHS` labels it `&`. Both the atlas
# bitmap and the English stat lines ("Bullets defence(&): 10") say percent.
LATIN_PAGE = dict(enumerate(BASIC_GLYPHS))
LATIN_PAGE[77] = "%"

# Glyphs 78-117: the Cyrillic letters with no Latin-shaped cell to share.
CYRILLIC_PAGE = "БГДЁЖЗИЙЛПФЦЧЩЪЫЬЭЮЯбгдёжзийлтфцчщъыьэюя"

# Cyrillic readings of the shared basic-page cells, by glyph index.
CYRILLIC_HOMOGLYPHS = {
    0: "о", 10: "А", 11: "В", 12: "С", 14: "Е", 17: "Н", 20: "К", 22: "М",
    24: "О", 25: "Р", 29: "Т", 32: "Ш", 33: "Х", 34: "У", 36: "а", 37: "в",
    38: "с", 40: "е", 43: "н", 46: "к", 48: "м", 49: "п", 50: "р", 56: "ш",
    57: "х", 58: "у",
}

RUSSIAN_PAGE = dict(LATIN_PAGE)
RUSSIAN_PAGE.update(CYRILLIC_HOMOGLYPHS)
RUSSIAN_PAGE.update(
    {78 + offset: character for offset, character in enumerate(CYRILLIC_PAGE)}
)
# Glyph 0 already reads as Cyrillic `о` above, but glyph 5 has no Cyrillic
# reading at all: Russian never spells a Latin `s`, so inside a Russian token
# that cell is always the digit. Leaving it as `s` would both mangle numbers and
# drag the whole token into the Latin page.
RUSSIAN_PAGE[5] = "5"

# A token holding one of these can only be Latin: they keep an ASCII reading in
# the Russian page because Cyrillic has no letter shaped like them.
LATIN_ONLY = {
    glyph
    for glyph, character in RUSSIAN_PAGE.items()
    if character.isascii() and character.isalpha()
}

NEWLINE, SPACE = 0xFE, 0xFF
SLOT_COUNT = 395
# `n70_legacy_text_map` classifies these as intentionally blank, so they carry
# no localization key.
BLANK_SLOTS = {0, 18, 19, 29, 63, 314, 315, 316}
DIALOGUE_SLOTS = set(range(78, 309)) | {394}

# Reviewed per-slot readings. Slot 30 lists phone keys, so the lone `о` between
# `8,вниз` and `#` is the keypad zero; slots 31 and 384 are Latin strings whose
# every glyph is homoglyph-ambiguous, settled by their Latin neighbours.
SLOT_OVERRIDES = {
    30: [("\nо - ", "\n0 - ")],
    31: [("ше", "we")],
    384: [("шшш.помос.сом", "www.nomoc.com")],
}

# Reviewed presentation corrections to the original Russian pack's visible
# Latin placeholders. The immutable extract remains the input and the language
# manifest repeats these as shipped-pack overrides; keeping the catalog's
# generation here makes `--check` prove that the reviewed baseline and its
# exporter policy cannot drift apart.
def authored_overrides(language: str) -> dict[int, str]:
    """The authored `[[text.overrides]]` rows from the language manifest.

    `crates/stalker-content/languages/<language>/language.toml` is the one
    owner of every modern correction to the recovered text - the untranslated
    UI slots and the shipped stat digits in the weapon descriptions - and the
    bake applies those rows over the recovered pack. The catalog mirrors the
    same rows rather than keeping a second copy here. Blank slots stay
    keyless in the catalog even when an override fills them at bake (the PDA
    description in slot 316).
    """
    manifest = ROOT / "crates/stalker-content/languages" / language / "language.toml"
    with manifest.open("rb") as stream:
        data = tomllib.load(stream)
    rows = data.get("text", {}).get("overrides", [])
    return {int(row["slot"]): row["value"] for row in rows}

LETTER = "0-9А-Яа-яЁёA-Za-z"
NUMBER = re.compile(rf"(?<![{LETTER}])([0-9о]+(?:[.,][0-9о]+)*)(?![{LETTER}])")
# A lone `о` in a stat value (`Вес: о,5.`, `...(%): о.`) is a zero; the three
# bare prepositions in slots 113, 215 and 266 are followed by a space instead.
STAT_ZERO = re.compile(r"(?<=: )о(?=[.,])")


def read_glyph_table(language: str, extract: Path) -> dict[int, list[int]]:
    path = extract / language / "text-glyphs.tsv"
    if not path.exists():
        raise SystemExit(
            f"error: {path} is missing; run `just localization` to extract it"
        )
    slots: dict[int, list[int]] = {}
    with path.open(encoding="utf-8") as stream:
        for row in csv.DictReader(stream, delimiter="\t"):
            raw = row["glyph_indices"].strip()
            slots[int(row["index"])] = [int(v) for v in raw.split(",")] if raw else []
    return slots


def decode(glyphs: list[int]) -> str:
    """Decode one slot, reading Latin-marked tokens through the Latin page."""
    output: list[str] = []
    token: list[int] = []

    def flush() -> None:
        if not token:
            return
        if any(glyph in LATIN_ONLY for glyph in token):
            word = "".join(LATIN_PAGE.get(glyph, "?") for glyph in token)
            word = re.sub(r"(?<=[0-9])s|s(?=[0-9])", "5", word)
        else:
            word = "".join(RUSSIAN_PAGE.get(glyph, "?") for glyph in token)
        output.append(word)
        token.clear()

    for glyph in glyphs:
        if glyph == NEWLINE:
            flush()
            output.append("\n")
        elif glyph == SPACE:
            flush()
            output.append(" ")
        else:
            token.append(glyph)
    flush()
    return "".join(output)


def resolve(text: str, slot: int) -> str:
    """Apply the numeric readings of glyph 0 and the reviewed slot overrides."""
    for needle, replacement in SLOT_OVERRIDES.get(slot, []):
        text = text.replace(needle, replacement)

    def digits(match: re.Match[str]) -> str:
        token = match.group(1)
        if any(character in "123456789" for character in token):
            return token.replace("о", "0")
        return token

    return STAT_ZERO.sub("0", NUMBER.sub(digits, text))


def message_key(slot: int) -> str:
    prefix = "dialogue-line" if slot in DIALOGUE_SLOTS else "legacy-text"
    return f"{prefix}-{slot}"


def escape_line(line: str) -> str:
    """Escape one line so Fluent reproduces it exactly."""
    core = line.strip(" ")
    lead = line[: len(line) - len(line.lstrip(" "))]
    trail = line[len(line.rstrip(" ")) :] if core else ""
    # The catalog validator scans raw source for variable references, so a
    # literal `$` must not survive even inside a string literal.
    core = core.replace("$", '{"\\u0024"}')
    if core.startswith("#"):
        core = '{"#"}' + core[1:]
    if not core:
        return '{"%s"}' % line if line else ""
    head = '{"%s"}' % lead if lead else ""
    tail = '{"%s"}' % trail if trail else ""
    return head + core + tail


def escape(value: str) -> str:
    if value == "":
        return '{""}'
    lines = [escape_line(line) for line in value.split("\n")]
    if len(lines) == 1:
        return lines[0]
    return "\n".join(["", *(f"    {line}" for line in lines)])


HEADER = """\
# The Russian text of the Nokia N70 build (`nokia-n70_ru.jar`) as the game
# ships it: the recovered decode with the authored `[[text.overrides]]` rows
# of `languages/ru/language.toml` applied, exactly as the bake applies them.
#
# Generated by `tools/corpus/decode_localization.py --emit-ftl`; edit that tool
# and regenerate rather than editing this file. The original stores text as
# glyph indices into a bitmap font atlas, so this catalog is the decoded form
# of the 395-slot table in `_reference/localization/ru/text-glyphs.tsv`. Keys
# follow `n70_legacy_text_map`: `legacy-text-<slot>` for UI slots and
# `dialogue-line-<slot>` for the conversation range (78-308 and 394). The eight
# intentionally blank slots (0, 18, 19, 29, 63, 314, 315, 316) carry no key.
#
# Decoding notes, all recorded in the generating tool:
#   * glyphs 0-77 are the shared basic page, and Russian reuses the Latin-shaped
#     cells for their Cyrillic homoglyphs, which is why the Russian and English
#     builds ship a byte-identical font atlas;
#   * glyphs 78-117 are the Cyrillic-only page recovered from that atlas;
#   * glyph 0 is both digit zero and `o` and glyph 5 is both digit five and `s`
#     because the compact font has no separate cells for those digits; numeric
#     context resolves both;
#   * glyph 77's atlas shape is a percent sign even though `BASIC_GLYPHS` in
#     `stalker-formats` labels it `&`; the stat lines confirm the reading;
#   * proper names, URLs, and the game title remain in Latin where authored;
#     the manifest's override rows cover the original's untranslated visible
#     UI slots and the shipped stat digits of the weapon descriptions, and
#     blank slot 316 gains its PDA description at bake only, staying keyless
#     here.
#
# The dollar sign, a leading `#`, and edge whitespace that Fluent would trim are
# escaped as string literals; slot 101 is empty in the original.
"""


def render_catalog(slots: dict[int, list[int]], overrides: dict[int, str]) -> str:
    if len(slots) != SLOT_COUNT:
        raise SystemExit(
            f"error: expected {SLOT_COUNT} text slots, extract has {len(slots)}"
        )
    lines = [HEADER]
    for slot in range(SLOT_COUNT):
        if slot in BLANK_SLOTS:
            continue
        text = overrides.get(slot, resolve(decode(slots[slot]), slot))
        lines.append(f"{message_key(slot)} = {escape(text)}")
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--language", default="ru")
    parser.add_argument("--extract", type=Path, default=EXTRACT)
    parser.add_argument("--catalog", type=Path, default=CATALOG)
    parser.add_argument(
        "--emit-ftl", action="store_true", help="write the Fluent catalog"
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="fail if the checked-in catalog differs from a fresh decode",
    )
    arguments = parser.parse_args()

    slots = read_glyph_table(arguments.language, arguments.extract)
    if not (arguments.emit_ftl or arguments.check):
        for slot in range(SLOT_COUNT):
            text = resolve(decode(slots[slot]), slot).replace("\n", "\\n")
            print(f"{slot}\t{text}")
        return 0

    if arguments.language != "ru":
        raise SystemExit("error: only the Russian catalog is generated from glyphs")
    catalog = render_catalog(slots, authored_overrides(arguments.language))
    if arguments.emit_ftl:
        arguments.catalog.write_text(catalog, encoding="utf-8")
        print(f"wrote {arguments.catalog}")
        return 0

    existing = arguments.catalog.read_text(encoding="utf-8")
    if existing == catalog:
        print(f"{arguments.catalog.name} reproduces exactly from the glyph table")
        return 0
    sys.stderr.writelines(
        difflib.unified_diff(
            existing.splitlines(keepends=True),
            catalog.splitlines(keepends=True),
            fromfile="checked-in",
            tofile="decoded",
            n=1,
        )
    )
    return 1


if __name__ == "__main__":
    raise SystemExit(main())

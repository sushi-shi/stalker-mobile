"""Tests for the glyph-index text decoder.

The decoder's job is to turn atlas cell indices back into characters, and every
interesting case is an ambiguity the format cannot express: cells shared between
Latin and Cyrillic, cells shared between letters and digits, and characters
Fluent would eat. Each case below pins one of those readings.
"""

from __future__ import annotations

import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/corpus"))

import decode_localization as decoder  # noqa: E402

EXTRACT = ROOT / "_reference/localization"
CATALOG = ROOT / "crates/stalker-content/locales/ru.ftl"


class CodePageTest(unittest.TestCase):
    def test_the_page_covers_every_glyph_of_the_russian_atlas(self):
        self.assertEqual(sorted(decoder.RUSSIAN_PAGE), list(range(118)))
        cyrillic = {
            character
            for character in decoder.RUSSIAN_PAGE.values()
            if not character.isascii()
        }
        # Thirty-three letters in both cases, minus `Ё`/`ё` counted once each.
        self.assertEqual(len(cyrillic), 66)
        for letter in "абвгдеёжзийклмнопрстуфхцчшщъыьэюя":
            self.assertIn(letter, cyrillic)
            self.assertIn(letter.upper(), cyrillic)

    def test_the_alphabet_slot_round_trips(self):
        # Slot 60 is the name-entry keyboard: the Russian alphabet in order,
        # which makes it a self-check on the whole lowercase page.
        alphabet = [
            glyph
            for glyph, character in sorted(decoder.RUSSIAN_PAGE.items())
            if character in "абвгдежзийклмнопрстуфхцчшщъыьэюя"
        ]
        decoded = decoder.decode(
            [
                next(
                    glyph
                    for glyph in alphabet
                    if decoder.RUSSIAN_PAGE[glyph] == letter
                )
                for letter in "абвгдежзийклмнопрстуфхцчшщъыьэюя"
            ]
        )
        self.assertEqual(decoded, "абвгдежзийклмнопрстуфхцчшщъыьэюя")


class ReadingTest(unittest.TestCase):
    def glyphs(self, text, page=None):
        page = page or decoder.RUSSIAN_PAGE
        lookup = {}
        for glyph, character in sorted(page.items()):
            lookup.setdefault(character, glyph)
        return [
            decoder.SPACE if character == " " else lookup[character]
            for character in text
        ]

    def test_a_token_with_a_latin_only_glyph_reads_as_latin(self):
        # `Qplaze` holds `Q`, which no Cyrillic letter shares a cell with.
        self.assertEqual(decoder.decode(self.glyphs("Qplaze", decoder.LATIN_PAGE)), "Qplaze")

    def test_a_token_without_one_reads_as_cyrillic(self):
        # `сом` is all homoglyph cells, so it stays Cyrillic even though the
        # same indices spell `com` in the English build.
        self.assertEqual(decoder.decode(self.glyphs("сом")), "сом")

    def test_digit_five_wins_over_s_next_to_a_digit(self):
        # `L`, `8`, the shared `s`/`5` cell, `S`: the digit neighbour decides.
        self.assertEqual(decoder.decode([21, 8, 5, 28]), "L85S")
        # `list`: in a Latin token with no digit beside it the cell is `s`.
        self.assertEqual(decoder.decode([47, 44, 5, 53]), "list")

    def test_glyph_five_is_a_digit_inside_a_russian_token(self):
        # `5,выбор` from the help slot. Russian never spells a Latin `s`, so
        # reading this cell as one would both mangle the digit and drag the
        # whole token into the Latin page.
        self.assertEqual(decoder.decode([5, 63, 37, 113, 98, 0, 50]), "5,выбор")
        self.assertEqual(
            decoder.resolve(decoder.decode([11, 40, 38, 61, 0xFF, 0, 63, 5, 62]), 311),
            "Вес: 0,5.",
        )

    def test_numeric_context_turns_glyph_zero_into_a_digit(self):
        self.assertEqual(decoder.resolve("Цена: 1оо.", 311), "Цена: 100.")
        self.assertEqual(decoder.resolve("Вес: о,5.", 311), "Вес: 0,5.")
        self.assertEqual(decoder.resolve("Защита(%): о.", 320), "Защита(%): 0.")

    def test_a_bare_preposition_stays_a_letter(self):
        self.assertEqual(decoder.resolve("Понимаешь, о чем я?", 113), "Понимаешь, о чем я?")

    def test_the_keypad_zero_of_the_help_slot_is_a_reviewed_override(self):
        self.assertEqual(decoder.resolve("\nо - назад.", 30), "\n0 - назад.")
        self.assertEqual(decoder.resolve("\nо - назад.", 31), "\nо - назад.")


class FluentEscapeTest(unittest.TestCase):
    def test_characters_fluent_would_eat_are_escaped(self):
        self.assertEqual(decoder.escape("$"), '{"\\u0024"}')
        self.assertEqual(decoder.escape("# - прицел"), '{"#"} - прицел')
        self.assertEqual(decoder.escape("уровень:  "), 'уровень:{"  "}')
        self.assertEqual(decoder.escape(""), '{""}')

    def test_multiline_values_are_indented_blocks(self):
        self.assertEqual(decoder.escape("а\nб"), "\n    а\n    б")

    def test_keys_follow_the_legacy_ledger(self):
        self.assertEqual(decoder.message_key(1), "legacy-text-1")
        self.assertEqual(decoder.message_key(78), "dialogue-line-78")
        self.assertEqual(decoder.message_key(308), "dialogue-line-308")
        self.assertEqual(decoder.message_key(309), "legacy-text-309")
        self.assertEqual(decoder.message_key(394), "dialogue-line-394")


@unittest.skipUnless(
    (EXTRACT / "ru/text-glyphs.tsv").exists(), "the localization extract is absent"
)
class CatalogTest(unittest.TestCase):
    def test_the_checked_in_catalog_reproduces_from_the_glyph_table(self):
        slots = decoder.read_glyph_table("ru", EXTRACT)
        self.assertEqual(
            decoder.render_catalog(slots), CATALOG.read_text(encoding="utf-8")
        )

    def test_every_glyph_the_table_uses_has_a_reading(self):
        slots = decoder.read_glyph_table("ru", EXTRACT)
        known = set(decoder.RUSSIAN_PAGE) | {decoder.NEWLINE, decoder.SPACE}
        used = {glyph for glyphs in slots.values() for glyph in glyphs}
        self.assertEqual(used - known, set())


if __name__ == "__main__":
    unittest.main()

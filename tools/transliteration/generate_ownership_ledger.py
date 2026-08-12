#!/usr/bin/env python3
"""Seed the field-ownership ledger for the Rust transliteration.

Java statics cross-reference freely (`World` <-> `GameState` <-> `Hud` <->
`ResourceManager`) and M3G nodes form a parent/child graph. Rust has neither
ambient statics nor cheap aliasing, so every one of the 667 recovered fields
needs a decided owner and representation *before* a class is ported -- otherwise
the decision gets made ad hoc two thousand lines into `World.java` and has to be
unpicked.

This is the analogue of the LIFETIMES.tsv that Bun's Zig-to-Rust migration built
before writing code. The seed is mechanical: `mappings.tiny` already carries
every field with its JVM descriptor, which fixes the Rust type. What it cannot
decide is aliasing, so those columns are left for review.

Output columns:

  java_class        recovered class name
  java_field        recovered field name
  descriptor        JVM descriptor from the original bytecode
  rust_owner        which sub-struct of `Game` holds it (seeded from the class)
  rust_type         seeded from the descriptor
  handle            `yes` when the descriptor is a reference type, so the field
                    becomes an arena handle rather than an owned value
  notes             left blank for review

Usage:
    python3 tools/transliteration/generate_ownership_ledger.py            # write the ledger
    python3 tools/transliteration/generate_ownership_ledger.py --check    # fail if stale
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
CANONICAL = ROOT / "java/reconstruction/mappings/m3g-n70"
LEDGER = ROOT / "transliteration" / "audits" / "generated" / "ownership.tsv"

# Primitive descriptors map straight onto Rust. `byte` is `i8`, not `u8`: the
# recovered code compares glyph and sprite bytes against negative sentinels.
PRIMITIVES = {
    "Z": "bool",
    "B": "i8",
    "S": "i16",
    "I": "i32",
    "J": "i64",
    "F": "f32",
    "D": "f64",
    "C": "u16",
}

# Reference types that become arena handles rather than owned values, because
# the Java code aliases them and relies on reference identity.
HANDLES = {
    "Ljava/lang/String;": "String",
    "Ljavax/microedition/lcdui/Image;": "ImageId",
    "Ljavax/microedition/lcdui/Graphics;": "GraphicsRef",
    "Ljavax/microedition/lcdui/Font;": "FontId",
    "Ljavax/microedition/media/Player;": "PlayerId",
    "Ljava/io/DataInputStream;": "StreamId",
    "Ljava/util/Vector;": "Vec<VectorElement>",
    "Ljava/util/Random;": "Random",
    # The MIDlet's `Display` is a singleton the game only uses for
    # `setCurrent` and `vibrate`, so it becomes a capability handle rather than
    # a stored object.
    "Ljavax/microedition/lcdui/Display;": "DisplayId",
}

M3G_PREFIX = "Ljavax/microedition/m3g/"


def rust_type(descriptor: str, semantic: dict[str, str]) -> tuple[str, str]:
    """Returns (rust_type, handle) for a JVM field descriptor."""
    if descriptor in PRIMITIVES:
        return PRIMITIVES[descriptor], "no"

    if descriptor.startswith("["):
        inner, handle = rust_type(descriptor[1:], semantic)
        return f"Vec<{inner}>", handle

    if descriptor in HANDLES:
        mapped = HANDLES[descriptor]
        return mapped, "no" if mapped in {"String", "Random"} else "yes"

    if descriptor.startswith(M3G_PREFIX):
        # Every JSR-184 object lives in the `me.m3g` arena; the concrete class
        # only decides which typed handle is used.
        name = descriptor[len(M3G_PREFIX) : -1]
        return f"{name}Id", "yes"

    if descriptor.startswith("L") and descriptor.endswith(";"):
        # A recovered class. Resolve the obfuscated name so the ledger reads in
        # semantic terms; an unmapped one is a finding, not a silent passthrough.
        obfuscated = descriptor[1:-1]
        if obfuscated in semantic:
            return f"{semantic[obfuscated]}Id", "yes"
        return f"UNMAPPED({obfuscated})", "review"

    return "UNKNOWN", "review"


def parse_mappings(path: Path) -> tuple[list[tuple[str, str, str]], dict[str, str]]:
    """Reads mappings.tiny into rows plus an obfuscated->semantic class map."""
    rows: list[tuple[str, str, str]] = []
    semantic: dict[str, str] = {}
    current: str | None = None
    for line in path.read_text().splitlines():
        if line.startswith("c\t"):
            _, obfuscated, current = line.split("\t")[:3]
            semantic[obfuscated] = current
        elif line.startswith("\tf\t") and current is not None:
            _, _, descriptor, _raw, semantic_name = line.split("\t")[:5]
            rows.append((current, semantic_name, descriptor))
    return rows, semantic


def class_owner(class_name: str) -> str:
    """Seeds the `Game` sub-struct that holds a class's statics."""
    # Screens keep their own state; everything else gets a named sub-struct.
    if class_name.endswith("Screen") or class_name in {
        "ConfirmationDialog",
        "InventoryController",
        "ItemCarousel",
        "FramedScreen",
    }:
        return f"game.screens.{snake(class_name)}"
    return f"game.{snake(class_name)}"


def snake(name: str) -> str:
    out: list[str] = []
    for index, char in enumerate(name):
        if char.isupper() and index > 0:
            out.append("_")
        out.append(char.lower())
    return "".join(out)


def render(rows: list[tuple[str, str, str]], semantic: dict[str, str]) -> str:
    lines = [
        "# Field ownership ledger for the Rust transliteration.",
        "#",
        "# Seeded mechanically from java/reconstruction/mappings/m3g-n70/mappings.tiny",
        "# by tools/transliteration/generate_ownership_ledger.py. The `rust_type` and `handle`",
        "# columns follow from the JVM descriptor and are authoritative; `notes`",
        "# is for review findings the descriptor cannot express, above all which",
        "# fields alias each other.",
        "#",
        "# Regenerate with: python3 tools/transliteration/generate_ownership_ledger.py",
        "\t".join(
            [
                "java_class",
                "java_field",
                "descriptor",
                "rust_owner",
                "rust_type",
                "handle",
                "notes",
            ]
        ),
    ]
    for class_name, field_name, descriptor in sorted(rows):
        mapped, handle = rust_type(descriptor, semantic)
        lines.append(
            "\t".join(
                [
                    class_name,
                    field_name,
                    descriptor,
                    class_owner(class_name),
                    mapped,
                    handle,
                    "",
                ]
            )
        )
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="fail if stale")
    arguments = parser.parse_args()

    rows, semantic = parse_mappings(CANONICAL / "mappings.tiny")
    rendered = render(rows, semantic)

    if arguments.check:
        if not LEDGER.exists():
            print(f"missing {LEDGER}", file=sys.stderr)
            return 1
        if LEDGER.read_text() != rendered:
            print(
                f"{LEDGER} is stale; regenerate with "
                "python3 tools/transliteration/generate_ownership_ledger.py",
                file=sys.stderr,
            )
            return 1
        print(f"ownership ledger current: {len(rows)} fields")
        return 0

    LEDGER.parent.mkdir(parents=True, exist_ok=True)
    LEDGER.write_text(rendered)

    unresolved = sum(1 for row in rows if rust_type(row[2], semantic)[1] == "review")
    handles = sum(1 for row in rows if rust_type(row[2], semantic)[1] == "yes")
    print(
        f"wrote {LEDGER.relative_to(ROOT)}: {len(rows)} fields, "
        f"{handles} arena handles, {unresolved} unresolved"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Generate the Rust `GameState` field block from the recovered Java.

`GameState` has 184 static fields, 131 of them with initialisers, and most of
those initialisers are the recovered dialogue tables. Transcribing them by hand
is both slow and exactly the kind of work that introduces silent one-digit
errors, so the declarations and their initial values are generated mechanically
from `java/src/main/java/defpackage/GameState.java`.

Generation is safe here only because the result is verified: every field is
dumped by the retail-versus-candidate oracle
(`tools/transliteration/compare_parse_oracle.py --scenario item-rules`), so a wrong initial
value fails the comparison rather than sitting undetected.

Methods are *not* generated. They are transliterated by hand under
`docs/TRANSLITERATION.md`.

Usage:
    python3 tools/transliteration/generate_game_state_rust.py           # write the module
    python3 tools/transliteration/generate_game_state_rust.py --check   # fail if stale
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
SOURCE = ROOT / "java/src/main/java/defpackage/GameState.java"
TARGET = (
    ROOT
    / "transliteration"
    / "crates"
    / "stalker-game-xlat"
    / "src"
    / "game_state_fields.rs"
)

DECLARATION = re.compile(
    r"^\s{4}(?:public|private|protected)\s+static\s+(final\s+)?"
    r"([\w]+(?:\[\])*)\s+(\w+)\s*(?:=\s*(.+?))?;\s*$",
    re.M | re.S,
)

ENCODERS = """fn encode_1d<T: std::fmt::Display>(values: &[T]) -> String {
    let mut out = format!("{}:", values.len());
    for (index, value) in values.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&value.to_string());
    }
    out
}

/// Java prints a nested array element as `[len:a,b]`, so a two-dimensional
/// table renders as `outer:[inner],[inner]`.
fn encode_2d<T: std::fmt::Display>(rows: &[Vec<T>]) -> String {
    let mut out = format!("{}:", rows.len());
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_1d(row));
        out.push(']');
    }
    out
}

/// Encodes a Java table whose rows alias separately owned static arrays.
fn encode_2d_refs<T: std::fmt::Display>(rows: &[&[T]]) -> String {
    let mut out = format!("{}:", rows.len());
    for (index, row) in rows.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push('[');
        out.push_str(&encode_1d(row));
        out.push(']');
    }
    out
}

/// A Java `null` array prints as the literal `null`, not as a zero-length one.
#[allow(dead_code)]
fn encode_opt_1d<T: std::fmt::Display>(values: Option<&[T]>) -> String {
    match values {
        None => "null".to_string(),
        Some(values) => encode_1d(values),
    }
}

#[allow(dead_code)]
fn encode_opt_2d<T: std::fmt::Display>(rows: Option<&[Vec<T>]>) -> String {
    match rows {
        None => "null".to_string(),
        Some(rows) => encode_2d(rows),
    }
}"""

RUST_SCALAR = {
    "boolean": "bool",
    "byte": "i8",
    "short": "i16",
    "int": "i32",
    "long": "i64",
    "float": "f32",
}


def snake(name: str) -> str:
    out: list[str] = []
    for index, char in enumerate(name):
        if char.isupper() and index > 0:
            out.append("_")
        out.append(char.lower())
    return "".join(out).replace("__", "_")


def rust_type(java_type: str) -> str | None:
    depth = java_type.count("[]")
    base = java_type.replace("[]", "")
    if base not in RUST_SCALAR:
        return None
    mapped = RUST_SCALAR[base]
    for _ in range(depth):
        mapped = f"Vec<{mapped}>"
    return mapped


# Capacities the recovered code names rather than spells out. Resolved from the
# constant sources so the generated block cannot drift from the archive.
CAPACITY_SOURCES = {
    "WeaponSlot": "WeaponSlot.java",
    "CharacterAttribute": "CharacterAttribute.java",
    "EquipmentSlot": "EquipmentSlot.java",
    "LevelLimits": "LevelLimits.java",
}

# Rust owners for named Java capacities already represented by the port. Keep
# these names in generated code rather than resolving them into local numeric
# mirrors. `resolve_capacity` still verifies that the Java declaration exists.
CAPACITY_RUST = {
    "WeaponSlot.COUNT": "crate::weapon_slot::COUNT",
    "CharacterAttribute.COUNT": "crate::character_attribute::COUNT",
}


def resolve_capacity(text: str) -> str | None:
    """Resolves `WeaponSlot.COUNT` style capacities to their literal value."""
    if text.isdigit():
        return text
    if "." not in text:
        return None
    owner, member = text.rsplit(".", 1)
    filename = CAPACITY_SOURCES.get(owner)
    if filename is None:
        return None
    path = SOURCE.parent / filename
    if not path.exists():
        return None
    match = re.search(rf"{member}\s*=\s*(\d+)", path.read_text())
    return match.group(1) if match else None


def convert_initialiser(java_type: str, text: str) -> str | None:
    """Translates a Java field initialiser into a Rust expression."""
    text = " ".join(text.split())
    depth = java_type.count("[]")
    base = java_type.replace("[]", "")

    if depth == 0:
        if base == "boolean":
            return text if text in {"true", "false"} else None
        if base in RUST_SCALAR:
            literal = text.rstrip("fFlL")
            if re.fullmatch(r"-?\d+(\.\d+)?", literal):
                return literal
            return None
        return None

    # `null` is an unallocated slot, which Java distinguishes from an empty
    # array; the Rust side models it as an empty Vec plus a loaded flag where
    # the distinction is observable, and as an empty Vec otherwise.
    if text == "null":
        return "None"

    # `new short[100]` and `new short[WeaponSlot.COUNT]`: a zero-filled array of
    # fixed length. Named capacities are resolved from the constant sources so
    # the generated block does not hard-code a number the archive owns.
    allocation = re.fullmatch(r"new\s+\w+\[([\w.]+)\](\[\])*", text)
    if allocation is not None:
        capacity = allocation.group(1)
        length = resolve_capacity(capacity)
        if length is None:
            return None
        length = CAPACITY_RUST.get(capacity, length)
        zero = "false" if base == "boolean" else "0"
        if depth == 1:
            return f"Vec::from([{zero}; {length}])"
        return f"vec![Vec::new(); {length}]"

    # `{1, 2, 3}` or `new short[]{1, 2, 3}`.
    braces = re.fullmatch(r"(?:new\s+\w+(?:\[\])+\s*)?\{(.*)\}", text, re.S)
    if braces is None:
        return None
    body = braces.group(1).strip()
    if body == "":
        return "Vec::new()"

    if depth == 1:
        parts = [part.strip().rstrip("fFlL") for part in body.split(",") if part.strip()]
        if not all(re.fullmatch(r"-?\d+(\.\d+)?", part) for part in parts):
            return None
        return "Vec::from([" + ", ".join(parts) + "])"

    # A two-dimensional table is a list of references to other fields.
    parts = [part.strip() for part in body.split(",") if part.strip()]
    if not all(re.fullmatch(r"\w+", part) for part in parts):
        return None
    return "Vec::from([" + ", ".join(f"{snake(part)}()" for part in parts) + "])"


def referenced_rows(java_type: str, text: str) -> list[str] | None:
    """Returns the static row fields referenced by a Java 2-D initializer."""
    if java_type.count("[]") != 2:
        return None
    text = " ".join(text.split())
    braces = re.fullmatch(r"(?:new\s+\w+(?:\[\])+\s*)?\{(.*)\}", text, re.S)
    if braces is None:
        return None
    rows = [part.strip() for part in braces.group(1).split(",") if part.strip()]
    if not rows or not all(re.fullmatch(r"\w+", row) for row in rows):
        return None
    return rows


def format_rust(source: str) -> str:
    """Runs the generated source through rustfmt.

    Without this the file is reformatted the first time `cargo fmt` runs and
    `--check` then reports it as stale forever.
    """
    try:
        result = subprocess.run(
            ["rustfmt", "--edition", "2021", "--emit", "stdout", "--quiet"],
            input=source,
            capture_output=True,
            text=True,
            check=True,
        )
    except (FileNotFoundError, subprocess.CalledProcessError):
        # rustfmt is in the dev shell; fall back to the raw text elsewhere so
        # generation still works, and let `cargo fmt --check` catch the rest.
        return source
    return result.stdout


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true")
    arguments = parser.parse_args()

    source = SOURCE.read_text()
    fields: list[tuple[str, str, str, str | None, bool]] = []
    skipped: list[str] = []
    alias_rows: dict[str, list[str]] = {}

    for is_final, java_type, name, initialiser in DECLARATION.findall(source):
        mapped = rust_type(java_type)
        if mapped is None:
            skipped.append(f"{java_type} {name}")
            continue
        value = None
        if initialiser:
            value = convert_initialiser(java_type, initialiser)
            if value is None:
                skipped.append(f"{java_type} {name} (initialiser)")
                continue
            rows = referenced_rows(java_type, initialiser)
            if rows is not None:
                alias_rows[name] = rows

        # An array field with no initialiser, or an explicit `= null`, is null
        # in Java -- which the game distinguishes from an empty array, since
        # `items.length` throws on null. Model those as Option so the dump can
        # tell the two apart.
        nullable = java_type.count("[]") > 0 and (value is None or value == "None")
        if nullable:
            mapped = f"Option<{mapped}>"
            value = "None"
        fields.append((mapped, name, java_type, value, nullable))

    lines = [
        "//! Generated field block for the transliterated `GameState`.",
        "//!",
        "//! Produced by `tools/transliteration/generate_game_state_rust.py` from",
        "//! `java/src/main/java/defpackage/GameState.java`. Do not edit by",
        "//! hand -- regenerate instead.",
        "//!",
        "//! Generation is safe because the result is verified: every field below is",
        "//! compared against the recovered Java by the retail-versus-candidate",
        "//! oracle, so a wrong initial value fails the comparison.",
        "",
        "#![allow(clippy::all)]",
        "",
    ]

    # Constant tables become functions returning owned Vecs, matching Java's
    # `static final` arrays without needing lazy statics.
    constant_fields = [
        f
        for f in fields
        if f[3] is not None
        and f[0].startswith("Vec<")
        and f[2].count("[]") == 1
        and not f[4]
    ]
    for mapped, name, _java_type, value, _nullable in constant_fields:
        lines.append(f"pub fn {snake(name)}() -> {mapped} {{")
        lines.append(f"    {value}")
        lines.append("}")
        lines.append("")

    lines.append("/// The static fields of `GameState`.")
    lines.append("#[derive(Debug, Clone, PartialEq)]")
    lines.append("pub struct GameStateFields {")
    for mapped, name, _java_type, _value, _nullable in fields:
        if name in alias_rows:
            continue
        lines.append(f"    pub {snake(name)}: {mapped},")
    lines.append("}")
    lines.append("")

    # Java's two-dimensional dialogue tables own only the outer array: every
    # row is the exact same object as a separately named static one-dimensional
    # field. Keep the row fields as the sole Rust owners and derive borrowed
    # outer views at read time, so mutation/identity cannot silently diverge.
    for _mapped, name, java_type, _value, _nullable in fields:
        rows = alias_rows.get(name)
        if rows is None:
            continue
        element = RUST_SCALAR[java_type.replace("[]", "")]
        lines.append(
            f"pub fn {snake(name)}(fields: &GameStateFields) -> Vec<&[{element}]> {{"
        )
        row_views = ", ".join(f"fields.{snake(row)}.as_slice()" for row in rows)
        lines.append(f"    Vec::from([{row_views}])")
        lines.append("}")
        lines.append("")

    lines.append("impl Default for GameStateFields {")
    lines.append("    fn default() -> Self {")
    lines.append("        Self {")
    for mapped, name, _java_type, value, nullable in fields:
        if name in alias_rows:
            continue
        if nullable:
            default = "None"
        elif value is None:
            default = "false" if mapped == "bool" else ("Vec::new()" if mapped.startswith("Vec<") else "0")
        elif mapped.startswith("Vec<"):
            default = f"{snake(name)}()"
        else:
            default = value
        lines.append(f"            {snake(name)}: {default},")
    lines.append("        }")
    lines.append("    }")
    lines.append("}")
    lines.append("")
    # Emitting the dump alongside the struct keeps the two from drifting: a
    # field added to the struct is automatically compared against retail.
    lines.append("/// Encodes every field in the format `OracleDump.java` produces.")
    lines.append("///")
    lines.append("/// Keys are the Java field names, so the retail and candidate dumps")
    lines.append("/// line up without a translation table.")
    lines.append("pub fn entries(fields: &GameStateFields) -> Vec<(String, String)> {")
    lines.append("    let mut out: Vec<(String, String)> = Vec::new();")
    for mapped, name, java_type, _value, nullable in fields:
        key = f'"GameState.{name}"'
        accessor = f"fields.{snake(name)}"
        depth = java_type.count("[]")
        if name in alias_rows:
            lines.append(
                f"    out.push(({key}.to_string(), "
                f"encode_2d_refs(&{snake(name)}(fields))));"
            )
        elif depth == 0:
            lines.append(f"    out.push(({key}.to_string(), {accessor}.to_string()));")
        elif nullable and depth == 1:
            lines.append(f"    out.push(({key}.to_string(), encode_opt_1d({accessor}.as_deref())));")
        elif nullable:
            lines.append(f"    out.push(({key}.to_string(), encode_opt_2d({accessor}.as_deref())));")
        elif depth == 1:
            lines.append(f"    out.push(({key}.to_string(), encode_1d(&{accessor})));")
        else:
            lines.append(f"    out.push(({key}.to_string(), encode_2d(&{accessor})));")
    lines.append("    out")
    lines.append("}")
    lines.append("")
    lines.append(ENCODERS)
    lines.append("")

    rendered = format_rust("\n".join(lines))

    if arguments.check:
        if not TARGET.exists() or TARGET.read_text() != rendered:
            print(f"{TARGET} is stale; regenerate", file=sys.stderr)
            return 1
        print(f"game state field block current: {len(fields)} fields")
        return 0

    TARGET.write_text(rendered)
    print(
        f"wrote {TARGET.relative_to(ROOT)}: {len(fields)} fields "
        f"({len(constant_fields)} constant tables), {len(skipped)} skipped"
    )
    for entry in skipped:
        print(f"  skipped: {entry}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

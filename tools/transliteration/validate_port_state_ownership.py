#!/usr/bin/env python3
"""Compare all reviewed Java fields with persistent Rust state structures."""

from __future__ import annotations

import csv
import re
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

from validate_port_method_audit import java_asts, rust_asts

ROOT = Path(__file__).resolve().parents[2]
MANIFEST = ROOT / "transliteration" / "audits" / "state-ownership.toml"
LEDGER = ROOT / "transliteration" / "audits" / "generated" / "ownership.tsv"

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
EXCEPTION_KINDS = {"aggregate", "constant", "container", "derived", "host", "threaded"}


MUTABLE_FIELD_COPY = re.compile(
    r"\blet\s+mut\s+(?P<local>[a-zA-Z_][a-zA-Z0-9_]*)"
    r"(?:\s*:\s*[^=;]+)?\s*=\s*"
    r"(?P<path>(?:self\.)?[a-zA-Z_][a-zA-Z0-9_]*"
    r"(?:\s*\.\s*[a-zA-Z_][a-zA-Z0-9_]*){2,})\s*;"
)


@dataclass(frozen=True)
class JavaField:
    java_class: str
    name: str
    descriptor: str

    @property
    def key(self) -> str:
        return f"{self.java_class}.{self.name}"

    @property
    def rust_name(self) -> str:
        return snake(self.name)


def snake(name: str) -> str:
    """Convert reviewed Java lower-camel field names to Rust snake case."""
    return re.sub(r"(?<!^)(?=[A-Z])", "_", name).lower()


def struct_body(source: str, name: str) -> str:
    pattern = re.compile(rf"\bstruct\s+{re.escape(name)}(?:\s*<[^{{;]*>)?\s*{{")
    matches = list(pattern.finditer(source))
    if len(matches) != 1:
        raise ValueError(f"expected one struct {name}, found {len(matches)}")
    start = source.find("{", matches[0].start())
    depth = 0
    index = start
    state = "code"
    block_depth = 0
    while index < len(source):
        char = source[index]
        next_char = source[index + 1] if index + 1 < len(source) else ""
        if state == "code":
            if char == "/" and next_char == "/":
                state = "line"
                index += 2
                continue
            if char == "/" and next_char == "*":
                state = "block"
                block_depth = 1
                index += 2
                continue
            if char == '"':
                state = "string"
            elif char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
                if depth == 0:
                    return source[start + 1 : index]
            index += 1
        elif state == "line":
            if char == "\n":
                state = "code"
            index += 1
        elif state == "block":
            if char == "/" and next_char == "*":
                block_depth += 1
                index += 2
            elif char == "*" and next_char == "/":
                block_depth -= 1
                index += 2
                if block_depth == 0:
                    state = "code"
            else:
                index += 1
        else:
            if char == "\\":
                index += 2
            elif char == '"':
                state = "code"
                index += 1
            else:
                index += 1
    raise ValueError(f"struct {name} is unterminated")


def fields(path: Path, name: str) -> dict[str, str]:
    body = struct_body(path.read_text(), name)
    found: dict[str, str] = {}
    pattern = re.compile(
        r"(?m)^\s*(?:pub(?:\([^)]*\))?\s+)?([a-zA-Z_][a-zA-Z0-9_]*)\s*:\s*([^,\n]+)"
    )
    for match in pattern.finditer(body):
        found[match.group(1)] = re.sub(r"\s+", "", match.group(2))
    return found


def java_fields(path: Path = LEDGER) -> list[JavaField]:
    with path.open(newline="") as source:
        rows = csv.DictReader(
            (line for line in source if not line.startswith("#")), delimiter="\t"
        )
        return [
            JavaField(row["java_class"], row["java_field"], row["descriptor"])
            for row in rows
        ]


def descriptor_matches(descriptor: str, rust_type: str) -> bool:
    """Check JVM primitive width and array rank without overfitting handles."""
    rank = len(descriptor) - len(descriptor.lstrip("["))
    leaf = descriptor[rank:]
    compact = rust_type.replace(" ", "")
    if rank and sum(compact.count(token) for token in ("Vec<", "[")) < rank:
        return False
    expected = PRIMITIVES.get(leaf)
    if expected is None:
        return True
    tokens = re.findall(r"\b(?:bool|[iu](?:8|16|32|64)|f(?:32|64))\b", compact)
    return bool(tokens) and tokens[-1] == expected


def mutable_field_copy_round_trips(source: str) -> list[tuple[str, str, int]]:
    """Find scalar field copy-in/copy-out adapters in production Rust.

    A Java static has one owner. Borrowing a frame-local immutable value is
    harmless, but copying a field into a *mutable* local and later assigning it
    back creates a temporary second authority: an early return or newly added
    call can silently lose a write. This intentionally recognizes only the
    mechanically unambiguous form; ownership-moving ``mem::take`` adapters are
    a different construct and do not match.
    """
    found: list[tuple[str, str, int]] = []
    for match in MUTABLE_FIELD_COPY.finditer(source):
        local = match.group("local")
        path = re.sub(r"\s+", "", match.group("path"))
        path_pattern = r"\s*\.\s*".join(re.escape(part) for part in path.split("."))
        write_back = re.compile(
            rf"\b{path_pattern}\s*=\s*{re.escape(local)}\s*;"
        )
        # A host adapter round trip should be local and short. Bounding the
        # search also prevents an unrelated function with the same local name
        # from being paired across the file.
        tail = source[match.end() : match.end() + 4_000]
        if write_back.search(tail):
            line = source.count("\n", 0, match.start()) + 1
            found.append((local, path, line))
    return found


def validate(root: Path, manifest_path: Path, ledger_path: Path) -> tuple[list[str], dict[str, int]]:
    data = tomllib.loads(manifest_path.read_text())
    reviewed = java_fields(ledger_path)
    errors: list[str] = []
    cache: dict[tuple[str, str], dict[str, str]] = {}

    # Parse both declarations through their real compiler ASTs. The existing
    # type/ownership checks below remain useful semantic policy, but a regex
    # match by itself no longer counts as evidence that either declaration is
    # present in the source tree.
    java_ast = java_asts()
    rust_files = {
        root_entry["file"]
        for class_entry in data.get("class", [])
        for root_entry in class_entry.get("roots", [])
    }
    for relative_root in data.get("mutable_copy_scan", {}).get("roots", []):
        source_root = root / relative_root
        if source_root.exists():
            rust_files.update(
                str(path.relative_to(root)) for path in source_root.rglob("*.rs")
            )
    rust_ast = rust_asts(rust_files, root)
    java_ast_fields = 0
    rust_ast_fields = 0

    def get(entry: dict[str, str]) -> dict[str, str]:
        key = (entry["file"], entry["rust_struct"])
        if key not in cache:
            cache[key] = fields(root / key[0], key[1])
        return cache[key]

    class_entries: dict[str, list[dict[str, str]]] = {}
    for entry in data.get("class", []):
        name = entry["java_class"]
        if name in class_entries:
            errors.append(f"duplicate [[class]] entry for {name}")
        class_entries[name] = entry.get("roots", [])

    ledger_classes = {field.java_class for field in reviewed}
    for missing in sorted(ledger_classes - class_entries.keys()):
        errors.append(f"{missing}: no persistent Rust roots declared")
    for extra in sorted(class_entries.keys() - ledger_classes):
        errors.append(f"{extra}: class is absent from the 667-field ledger")

    exceptions: dict[str, dict[str, object]] = {}
    for group in data.get("exception", []):
        kind = group.get("kind")
        reason = group.get("reason", "")
        if kind not in EXCEPTION_KINDS:
            errors.append(f"invalid representation kind {kind!r}")
        if not str(reason).strip():
            errors.append(f"{group.get('java_class', '?')}: exception has no reason")
        for name in group.get("fields", []):
            key = f"{group['java_class']}.{name}"
            if key in exceptions:
                errors.append(f"{key}: represented more than once")
            exceptions[key] = group

    direct = 0
    exceptional = 0
    direct_fields_by_class: dict[str, set[str]] = {name: set() for name in class_entries}
    for field in reviewed:
        java_key = (field.java_class, f"<field:{field.name}>")
        if java_key not in java_ast:
            errors.append(f"{field.key}: missing canonical javac field AST")
        else:
            java_ast_fields += 1
        matches: list[tuple[dict[str, str], str]] = []
        for entry in class_entries.get(field.java_class, []):
            try:
                rust_fields = get(entry)
            except (OSError, ValueError) as error:
                errors.append(f"{field.java_class}: {error}")
                continue
            if field.rust_name in rust_fields:
                matches.append((entry, rust_fields[field.rust_name]))
        exception = exceptions.get(field.key)
        if len(matches) == 1 and exception is None:
            direct += 1
            direct_fields_by_class[field.java_class].add(field.rust_name)
            entry, rust_type = matches[0]
            rust_key = (
                entry["file"],
                f"field:{entry['rust_struct']}::{field.rust_name}",
            )
            if rust_key not in rust_ast:
                errors.append(
                    f"{field.key}: missing syn field AST "
                    f"{entry['file']}::{entry['rust_struct']}.{field.rust_name}"
                )
            else:
                rust_ast_fields += 1
            if not descriptor_matches(field.descriptor, rust_type):
                errors.append(
                    f"{field.key}: JVM {field.descriptor} does not match {rust_type} in "
                    f"{entry['file']}::{entry['rust_struct']}.{field.rust_name}"
                )
        elif len(matches) > 1:
            homes = ", ".join(
                f"{entry['rust_struct']}.{field.rust_name}" for entry, _ in matches
            )
            errors.append(f"{field.key}: multiple persistent Rust owners: {homes}")
        elif exception is None:
            errors.append(f"{field.key}: no Rust field or reviewed representation")
        else:
            exceptional += 1
            if len(matches) == 1:
                direct_fields_by_class[field.java_class].add(field.rust_name)

    for group in data.get("exception", []):
        class_name = group["java_class"]
        for rust_name in group.get("rust_fields", []):
            matches = []
            for entry in class_entries.get(class_name, []):
                try:
                    if rust_name in get(entry):
                        matches.append(entry)
                except (OSError, ValueError):
                    continue
            if len(matches) != 1:
                errors.append(
                    f"{class_name}.{rust_name}: reviewed Rust representation "
                    f"must occur once, found {len(matches)}"
                )
            else:
                direct_fields_by_class[class_name].add(rust_name)

    reviewed_keys = {field.key for field in reviewed}
    for extra in sorted(exceptions.keys() - reviewed_keys):
        errors.append(f"{extra}: exception is absent from the Java ledger")

    # A field shaped exactly like another reviewed Java field is never accepted
    # as an unexplained Rust convenience field. This reverse scan is what finds
    # local mirrors such as the former GameState.current_location_id and the
    # former ListMenuScreen.selected_context.
    all_java_names = {field.rust_name for field in reviewed}
    for class_name, roots in class_entries.items():
        own_direct = direct_fields_by_class.get(class_name, set())
        for entry in roots:
            try:
                rust_fields = get(entry)
            except (OSError, ValueError):
                continue
            for rust_name in sorted(rust_fields):
                if rust_name in all_java_names and rust_name not in own_direct:
                    errors.append(
                        f"{entry['file']}::{entry['rust_struct']}.{rust_name}: "
                        "unclassified Java-shaped persistent field"
                    )

    # Preserve the targeted negative assertions for the fields that have
    # historically frozen or visibly desynchronised the live game.
    guarded = 0
    for owner in data.get("owner", []):
        try:
            canonical = get(owner)
            forbidden = [(entry, get(entry)) for entry in owner.get("forbid", [])]
        except (OSError, ValueError) as error:
            errors.append(f"{owner.get('java_class', '?')}: {error}")
            continue
        for field_name in owner.get("fields", []):
            guarded += 1
            if field_name not in canonical:
                errors.append(
                    f"{owner['java_class']}.{field_name}: missing canonical owner "
                    f"{owner['file']}::{owner['rust_struct']}"
                )
            for entry, found in forbidden:
                if field_name in found:
                    errors.append(
                        f"{owner['java_class']}.{field_name}: persistent mirror in "
                        f"{entry['file']}::{entry['rust_struct']}"
                    )

    forbidden_structs = set(data.get("forbidden_struct_scan", {}).get("names", []))
    present_forbidden_structs: set[tuple[str, str]] = set()
    for file, item in rust_ast:
        if not item.startswith("field:"):
            continue
        struct_name = item.removeprefix("field:").split("::", 1)[0]
        if struct_name in forbidden_structs:
            present_forbidden_structs.add((file, struct_name))
    guarded += len(forbidden_structs)
    for file, struct_name in sorted(present_forbidden_structs):
        errors.append(
            f"{file}::{struct_name}: forbidden aggregate mirror of canonical Java state"
        )

    forbidden_types = set(data.get("forbidden_type_scan", {}).get("names", []))
    present_forbidden_types: set[tuple[str, str]] = set()
    for file, item in rust_ast:
        kind, separator, type_name = item.partition(":")
        if separator and kind in {"struct", "enum"} and type_name in forbidden_types:
            present_forbidden_types.add((file, type_name))
    guarded += len(forbidden_types)
    for file, type_name in sorted(present_forbidden_types):
        errors.append(
            f"{file}::{type_name}: forbidden method-state replay mirror"
        )

    # Known-name guards catch regressions verbatim, but a mirror can otherwise
    # evade them by being renamed. Compare every unregistered Rust struct's
    # complete field-name set with every reviewed Java class. A strong overlap
    # is rejected unless the manifest identifies a real boundary value (for
    # example the transient RMS SaveRecord) and explains why it is not live
    # mutable state.
    aggregate_scan = data.get("aggregate_mirror_scan", {})
    minimum_fields = int(aggregate_scan.get("minimum_fields", 4))
    minimum_fraction = float(aggregate_scan.get("minimum_fraction", 0.6))
    aggregate_allow: dict[tuple[str, str, str], str] = {}
    for entry in aggregate_scan.get("allow", []):
        key = (entry.get("file", ""), entry.get("rust_struct", ""), entry.get("java_class", ""))
        reason = str(entry.get("reason", "")).strip()
        if not all(key) or not reason:
            errors.append(f"invalid aggregate mirror allowance {entry!r}")
        elif key in aggregate_allow:
            errors.append(f"duplicate aggregate mirror allowance {key}")
        else:
            aggregate_allow[key] = reason

    registered_roots = {
        (entry["file"], entry["rust_struct"])
        for roots in class_entries.values()
        for entry in roots
    }
    struct_fields: dict[tuple[str, str], set[str]] = {}
    for file, item in rust_ast:
        if not item.startswith("field:"):
            continue
        owner, separator, field_name = item.removeprefix("field:").partition("::")
        if separator:
            struct_fields.setdefault((file, owner), set()).add(field_name)
    java_names: dict[str, set[str]] = {}
    for field in reviewed:
        java_names.setdefault(field.java_class, set()).add(field.rust_name)

    used_allowances: set[tuple[str, str, str]] = set()
    aggregate_candidates = 0
    for (file, struct_name), rust_names in sorted(struct_fields.items()):
        if (file, struct_name) in registered_roots or not rust_names:
            continue
        matches: list[tuple[int, float, str, set[str]]] = []
        for java_class, names in java_names.items():
            overlap = rust_names & names
            fraction = len(overlap) / len(rust_names)
            if len(overlap) >= minimum_fields and fraction >= minimum_fraction:
                matches.append((len(overlap), fraction, java_class, overlap))
        if not matches:
            continue
        aggregate_candidates += 1
        overlap_count, fraction, java_class, overlap = max(matches)
        allowance = (file, struct_name, java_class)
        if allowance in aggregate_allow:
            used_allowances.add(allowance)
            continue
        errors.append(
            f"{file}::{struct_name}: probable renamed aggregate mirror of "
            f"{java_class} ({overlap_count}/{len(rust_names)} fields, "
            f"{fraction:.0%}): {', '.join(sorted(overlap))}"
        )
    for allowance in sorted(aggregate_allow.keys() - used_allowances):
        errors.append(f"stale aggregate mirror allowance {allowance}")
    guarded += aggregate_candidates

    mutable_round_trips = 0
    scan = data.get("mutable_copy_scan", {})
    for relative_root in scan.get("roots", []):
        source_root = root / relative_root
        if not source_root.exists():
            errors.append(f"mutable copy scan root is missing: {relative_root}")
            continue
        for path in sorted(source_root.rglob("*.rs")):
            for local, field_path, line in mutable_field_copy_round_trips(path.read_text()):
                mutable_round_trips += 1
                errors.append(
                    f"{path.relative_to(root)}:{line}: mutable copy-in/copy-out mirror "
                    f"{local} <-> {field_path}; pass the canonical owner instead"
                )

    return errors, {
        "java": len(reviewed),
        "direct": direct,
        "exceptional": exceptional,
        "java_ast_fields": java_ast_fields,
        "rust_ast_fields": rust_ast_fields,
        "guarded": guarded,
        "mutable_round_trips": mutable_round_trips,
    }


def main() -> int:
    errors, counts = validate(ROOT, MANIFEST, LEDGER)
    if errors:
        print("\n".join(dict.fromkeys(errors)), file=sys.stderr)
        return 1
    print(
        "port state ownership: "
        f"{counts['java']} Java fields = {counts['direct']} structural + "
        f"{counts['exceptional']} reviewed representations; "
        f"{counts['java_ast_fields']} javac declarations and "
        f"{counts['rust_ast_fields']} direct syn declarations parsed; "
        f"{counts['guarded']} historical mirror guards; "
        f"{counts['mutable_round_trips']} mutable copy round trips"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

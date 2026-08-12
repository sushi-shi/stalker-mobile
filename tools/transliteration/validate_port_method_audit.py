#!/usr/bin/env python3
"""Compare reviewed Java-to-Rust bodies and declarations through both real ASTs.

Cross-language transformations such as a Java static becoming a Rust struct
field, or a direct Java call becoming an event plus a host adapter, cannot be
judged from syntax alone. For a fully crosswalked body a human pairs every
executable javac and syn node under a shared semantic operation, with an
explicit reason for every one-sided adaptation. This gate validates that the
crosswalk is exhaustive and makes it durable by hashing:

* the original N70 bytecode body;
* javac's complete source AST for the canonical Java body/lifecycle block; and
* syn's complete AST for every Rust function participating in the translation.

Consequently a changed global path, constant, operator, cast, argument, branch,
loop, call, allocation, exception boundary, return, or side effect invalidates
the review. Fields, globals, module/associated constants, their exact literals,
and initializer operations use the same exhaustive crosswalk; nested Rust
modules and enum discriminants are visible to the syn emitter. Hash-locked
manual reviews and exhaustive semantic crosswalks have separate counts so the
former cannot be reported as the latter. The bytecode inventory is the body
denominator, including constructors and class initializers, while every javac
field declaration in the canonical tree is the declaration denominator.
"""

from __future__ import annotations

import argparse
import base64
from collections import Counter
from dataclasses import dataclass
import hashlib
import re
import sqlite3
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATABASE = ROOT / "_reference" / "java-symbols.sqlite3"
CANONICAL = ROOT / "java/src/main/java/defpackage"
MANIFEST = ROOT / "transliteration" / "audits" / "method-audit.toml"
JAVA_DUMPER = ROOT / "tools/transliteration/JavaAstAuditDump.java"

RUST_ONLY_CATEGORIES = frozenset(
    {
        "host-adapter",
        "host-observation",
        "oracle-fixture",
        "oracle-infrastructure",
        "representation-adapter",
    }
)

RUST_VALUE_DECLARATION_PREFIXES = ("const:", "field:", "variant:")


@dataclass(frozen=True)
class AstEvidence:
    ast: str
    nodes: tuple[str, ...]


def digest(text: str) -> str:
    return hashlib.sha256(text.encode()).hexdigest()


def camel_to_snake(name: str) -> str:
    """The reviewed Java-field to Rust-field spelling rule."""

    first = re.sub(r"(.)([A-Z][a-z]+)", r"\1_\2", name)
    return re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", first).lower()


def ast_inventory_digest(items: dict[tuple[str, str], AstEvidence]) -> str:
    """Hash both membership and every complete declaration AST."""

    return digest(
        "\n".join(
            f"{owner}\t{item}\t{digest(evidence.ast)}"
            for (owner, item), evidence in sorted(items.items())
        )
    )


def declaration_group_pairs(
    group: dict,
    java: dict[tuple[str, str], AstEvidence],
    rust: dict[tuple[str, str], AstEvidence],
) -> tuple[
    list[tuple[tuple[str, str], tuple[str, str]]],
    set[tuple[str, str]],
    list[str],
]:
    """Expand one inventory-locked class-static/Rust-owner review.

    This is deliberately narrower than a name-only bulk exemption.  Both
    complete inventories are hashed, every Java field must resolve to exactly
    one Rust struct field or module constant, and every observed Java/Rust type
    pair must be explicitly listed in the reviewed manifest.  Fields with
    source-level initializers can be excluded from the group and crosswalked
    individually to their Rust initializer operations.
    """

    label = f"declaration group {group.get('id')!r}"
    errors: list[str] = []
    java_class = group.get("java_class")
    rust_file = group.get("rust_file")
    rust_owner = group.get("rust_owner", "")
    if not all(isinstance(value, str) and value for value in (java_class, rust_file)):
        return [], set(), [f"{label}: java_class and rust_file are required"]
    if not isinstance(rust_owner, str):
        return [], set(), [f"{label}: rust_owner must be a string"]
    rust_kind = group.get("rust_kind", "field")
    if rust_kind == "field":
        if not rust_owner:
            errors.append(f"{label}: field groups require rust_owner")
        rust_prefix = f"field:{rust_owner}::"
    elif rust_kind == "const":
        rust_prefix = f"const:{rust_owner}::" if rust_owner else "const:"
    else:
        errors.append(f"{label}: rust_kind must be 'field' or 'const'")
        rust_prefix = ""
    naming = group.get("naming")
    if naming not in ("camel-to-snake", "exact"):
        errors.append(f"{label}: naming must be 'camel-to-snake' or 'exact'")
    if not group.get("reason"):
        errors.append(f"{label}: manual structural review requires a reason")

    java_items = {
        key: evidence
        for key, evidence in java.items()
        if key[0] == java_class and key[1].startswith("<field:")
    }
    rust_items = {
        key: evidence
        for key, evidence in rust.items()
        if key[0] == rust_file
        and key[1].startswith(rust_prefix)
        and not (
            rust_kind == "const"
            and not rust_owner
            and "::" in key[1][len(rust_prefix) :]
        )
    }
    if len(java_items) != group.get("java_count"):
        errors.append(
            f"{label}: Java count ratchet says {group.get('java_count')}, "
            f"inventory has {len(java_items)}"
        )
    if len(rust_items) != group.get("rust_count"):
        errors.append(
            f"{label}: Rust count ratchet says {group.get('rust_count')}, "
            f"inventory has {len(rust_items)}"
        )
    if ast_inventory_digest(java_items) != group.get("java_inventory_sha256"):
        errors.append(f"{label}: Java declaration inventory changed")
    if ast_inventory_digest(rust_items) != group.get("rust_inventory_sha256"):
        errors.append(f"{label}: Rust declaration inventory changed")

    type_map: dict[str, str] = {}
    for mapping in group.get("type_map", []):
        java_type = mapping.get("java")
        rust_type = mapping.get("rust")
        if not isinstance(java_type, str) or not isinstance(rust_type, str):
            errors.append(f"{label}: every type_map row needs Java and Rust strings")
        elif java_type in type_map:
            errors.append(f"{label}: duplicate Java type mapping {java_type!r}")
        else:
            type_map[java_type] = rust_type.replace(" ", "")

    renames = group.get("rename", {})
    if not isinstance(renames, dict):
        errors.append(f"{label}: rename must be a table")
        renames = {}
    used_renames: set[str] = set()
    type_overrides = group.get("type_override", {})
    if not isinstance(type_overrides, dict):
        errors.append(f"{label}: type_override must be a table")
        type_overrides = {}
    type_overrides = {
        name: value.replace(" ", "")
        for name, value in type_overrides.items()
        if isinstance(name, str) and isinstance(value, str)
    }
    used_type_overrides: set[str] = set()
    expected_unpaired_java = set(group.get("java_unpaired", []))
    used_unpaired_java: set[str] = set()
    used_types: set[str] = set()
    pairs: list[tuple[tuple[str, str], tuple[str, str]]] = []
    mapped_rust: set[tuple[str, str]] = set()
    for java_key, java_evidence in sorted(java_items.items()):
        java_name = java_key[1][len("<field:") : -1]
        if java_name in expected_unpaired_java:
            used_unpaired_java.add(java_name)
            continue
        default_rust_name = camel_to_snake(java_name) if naming == "camel-to-snake" else java_name
        rust_name = renames.get(java_name, default_rust_name)
        if java_name in renames:
            used_renames.add(java_name)
        rust_key = (rust_file, f"{rust_prefix}{rust_name}")
        rust_evidence = rust_items.get(rust_key)
        if rust_evidence is None:
            errors.append(f"{label}: {java_class}.{java_name} has no Rust declaration {rust_name}")
            continue
        if rust_key in mapped_rust:
            errors.append(f"{label}: multiple Java fields map to {rust_key[1]}")
            continue
        mapped_rust.add(rust_key)
        pairs.append((java_key, rust_key))

        java_parts = java_evidence.nodes[0].split("\t") if java_evidence.nodes else []
        if rust_kind == "field":
            rust_parts = (
                rust_evidence.nodes[1].split("\t", 1)
                if len(rust_evidence.nodes) > 1
                else []
            )
            rust_type = rust_parts[1].replace(" ", "") if len(rust_parts) >= 2 else None
        else:
            match = re.match(r"(?:pub )?const [^:]+ : (.+?) = ", rust_evidence.ast)
            rust_type = match.group(1).replace(" ", "") if match else None
        if len(java_parts) < 3 or rust_type is None:
            errors.append(f"{label}: cannot read declaration types for {java_name}")
            continue
        java_type = java_parts[2]
        used_types.add(java_type)
        expected_rust_type = type_overrides.get(java_name, type_map.get(java_type))
        if java_name in type_overrides:
            used_type_overrides.add(java_name)
        if expected_rust_type is None:
            errors.append(f"{label}: unreviewed Java type {java_type!r} on {java_name}")
        elif rust_type != expected_rust_type:
            errors.append(
                f"{label}: {java_name} type {java_type} must map to "
                f"{expected_rust_type}, found {rust_type}"
            )

    unused_renames = set(renames) - used_renames
    if unused_renames:
        errors.append(f"{label}: unused rename entries: {', '.join(sorted(unused_renames))}")
    unused_types = set(type_map) - used_types
    if unused_types:
        errors.append(f"{label}: unused type mappings: {', '.join(sorted(unused_types))}")
    unused_type_overrides = set(type_overrides) - used_type_overrides
    if unused_type_overrides:
        errors.append(
            f"{label}: unused type overrides: "
            f"{', '.join(sorted(unused_type_overrides))}"
        )
    unused_unpaired_java = expected_unpaired_java - used_unpaired_java
    if unused_unpaired_java:
        errors.append(
            f"{label}: unknown/unneeded java_unpaired entries: "
            f"{', '.join(sorted(unused_unpaired_java))}"
        )

    expected_rust_only = {
        (rust_file, f"{rust_prefix}{name}") for name in group.get("rust_only", [])
    }
    actual_rust_only = set(rust_items) - mapped_rust
    if actual_rust_only != expected_rust_only:
        errors.append(
            f"{label}: Rust-only declarations changed; expected "
            f"{sorted(key[1] for key in expected_rust_only)}, found "
            f"{sorted(key[1] for key in actual_rust_only)}"
        )

    excluded = {
        (java_class, f"<field:{name}>") for name in group.get("exclude", [])
    }
    unknown_excluded = excluded - set(java_items)
    if unknown_excluded:
        errors.append(
            f"{label}: unknown excluded Java fields: "
            f"{', '.join(sorted(key[1] for key in unknown_excluded))}"
        )
    return pairs, excluded, errors


def java_asts() -> dict[tuple[str, str], AstEvidence]:
    sources = sorted(CANONICAL.glob("*.java"))
    with tempfile.TemporaryDirectory(prefix="stalker-java-ast-") as directory:
        subprocess.run(
            ["javac", "-d", directory, str(JAVA_DUMPER)],
            check=True,
            capture_output=True,
            text=True,
        )
        output = subprocess.run(
            ["java", "-cp", directory, "JavaAstAuditDump", *map(str, sources)],
            check=True,
            capture_output=True,
            text=True,
        ).stdout
    result: dict[tuple[str, str], AstEvidence] = {}
    for line in output.splitlines():
        _source, owner, item, encoded_ast, encoded_nodes = line.split("\t", 4)
        key = (owner, item)
        if key in result:
            raise ValueError(f"duplicate Java AST item {owner}.{item}")
        nodes = base64.b64decode(encoded_nodes).decode()
        result[key] = AstEvidence(
            base64.b64decode(encoded_ast).decode(),
            tuple(nodes.splitlines()) if nodes else (),
        )
    return result


def rust_asts(
    files: set[str], source_root: Path = ROOT, *, production_only: bool = False
) -> dict[tuple[str, str], AstEvidence]:
    if not files:
        return {}
    paths = [str(source_root / file) for file in sorted(files)]
    command = [
        "cargo",
        "run",
        "-q",
        "--manifest-path",
        str(ROOT / "Cargo.toml"),
        "-p",
        "stalker-ast-audit",
        "--",
    ]
    if production_only:
        command.append("--production-only")
    output = subprocess.run(
        [*command, *paths],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    absolute_to_relative = {str(source_root / file): file for file in files}
    result: dict[tuple[str, str], AstEvidence] = {}
    for line in output.splitlines():
        path, item, encoded_ast, encoded_nodes = line.split("\t", 3)
        file = absolute_to_relative.get(path)
        if file is None:
            raise ValueError(f"unexpected Rust AST path {path}")
        key = (file, item)
        if key in result:
            raise ValueError(f"duplicate Rust AST item {file}::{item}")
        nodes = bytes.fromhex(encoded_nodes).decode()
        result[key] = AstEvidence(
            bytes.fromhex(encoded_ast).decode(),
            tuple(nodes.splitlines()) if nodes else (),
        )
    return result


def list_unmapped_rust() -> int:
    """Inventory production Rust functions from the candidate side.

    The Java bytecode denominator proves that every source body has a reviewed
    translation, but cannot notice a candidate-only helper or adapter.  Count
    semantic target nodes in the reverse direction so extracted helper bodies
    cannot hide behind a reviewed caller hash.  Reachability-only targets are
    deliberately not semantic coverage.
    """

    data = tomllib.loads(MANIFEST.read_text())
    source_directory = (
        ROOT / "transliteration" / "crates" / "stalker-game-xlat" / "src"
    )
    files = {
        str(path.relative_to(ROOT)) for path in sorted(source_directory.glob("*.rs"))
    }
    rust = rust_asts(files, production_only=True)
    functions = {
        key: evidence
        for key, evidence in rust.items()
        if key[1].startswith(("fn:", "impl:"))
    }

    covered: dict[tuple[str, str], set[int]] = {}
    rust_only_covered: dict[tuple[str, str], set[int]] = {}
    reachability_only: set[tuple[str, str]] = set()
    for entry in [
        *data.get("body", []),
        *data.get("helper", []),
        *data.get("field", []),
    ]:
        for target in entry.get("rust", []):
            key = (target["file"], target["item"])
            evidence = functions.get(key)
            if evidence is None:
                continue
            if target.get("role", "semantic") == "reachability":
                reachability_only.add(key)
                continue
            nodes = target.get("semantic_nodes", range(len(evidence.nodes)))
            covered.setdefault(key, set()).update(nodes)

    for entry in data.get("rust_only", []):
        for target in entry.get("rust", []):
            key = (target["file"], target["item"])
            evidence = functions.get(key)
            if evidence is None:
                continue
            nodes = target.get("nodes", range(len(evidence.nodes)))
            rust_only_covered.setdefault(key, set()).update(nodes)

    unmapped: list[tuple[str, str, int, bool]] = []
    partial: list[tuple[str, str, int, int, int]] = []
    semantic_complete = 0
    mixed_complete = 0
    rust_only_complete = 0
    for key, evidence in sorted(functions.items()):
        semantic_nodes = covered.get(key, set())
        rust_only_nodes = rust_only_covered.get(key, set())
        accounted_nodes = semantic_nodes | rust_only_nodes
        if len(semantic_nodes) == len(evidence.nodes) and key in covered:
            semantic_complete += 1
        elif len(accounted_nodes) == len(evidence.nodes) and semantic_nodes:
            mixed_complete += 1
        elif len(rust_only_nodes) == len(evidence.nodes) and key in rust_only_covered:
            rust_only_complete += 1
        elif accounted_nodes:
            partial.append(
                (
                    *key,
                    len(semantic_nodes),
                    len(rust_only_nodes),
                    len(evidence.nodes),
                )
            )
        else:
            unmapped.append((*key, len(evidence.nodes), key in reachability_only))

    print(
        "reverse production Rust function inventory: "
        f"{semantic_complete}/{len(functions)} fully semantic; "
        f"{mixed_complete} mixed semantic/port-only; "
        f"{rust_only_complete} wholly reviewed port-only; "
        f"{len(partial)} partial; {len(unmapped)} unmapped"
    )
    for file, item, semantic, rust_only, total in partial:
        print(
            f"PARTIAL\t{file}\t{item}\t{semantic}/{total} semantic nodes; "
            f"{rust_only}/{total} reviewed port-only nodes"
        )
    for file, item, total, reachable in unmapped:
        status = "REACHABILITY_ONLY" if reachable else "UNMAPPED"
        print(f"{status}\t{file}\t{item}\t{total} nodes")
    return 0


def list_unmapped_java_fields() -> int:
    """List canonical Java value declarations absent from the crosswalk.

    The declaration ratchet gives an honest denominator, but a count alone is
    not actionable.  Emit the exact owner/item keys so constants, globals,
    enum constants, and implicit JVM-default fields can be reviewed in stable
    source order instead of being selected opportunistically.
    """

    data = tomllib.loads(MANIFEST.read_text())
    java = java_asts()
    declarations = {
        key: evidence for key, evidence in java.items() if key[1].startswith("<field:")
    }
    reviewed = {
        (entry["java_class"], entry["java_item"])
        for entry in data.get("field", [])
    }
    for group in data.get("declaration_group", []):
        java_class = group.get("java_class")
        excluded = set(group.get("exclude", []))
        unpaired = set(group.get("java_unpaired", []))
        reviewed.update(
            key
            for key in declarations
            if key[0] == java_class
            and key[1][len("<field:") : -1] not in excluded
            and key[1][len("<field:") : -1] not in unpaired
        )
    pending = sorted(set(declarations) - reviewed)
    print(
        "unmapped canonical Java declarations: "
        f"{len(pending)}/{len(declarations)} fields, globals, constants, and enum values"
    )
    for owner, count in sorted(Counter(owner for owner, _item in pending).items()):
        print(f"UNMAPPED_JAVA_CLASS\t{owner}\t{count}")
    for owner, item in pending:
        print(f"UNMAPPED_JAVA_DECLARATION\t{owner}\t{item}\t{len(declarations[(owner, item)].nodes)} nodes")
    return 0


def list_unmapped_rust_declarations() -> int:
    """Inventory candidate-side value declarations in the reverse direction.

    A Java-first declaration denominator cannot notice a Rust-only field,
    constant, or enum variant.  This mirrors the reverse function inventory so
    local mirrors and candidate-only numeric policy remain visible even when
    every Java declaration already has a target somewhere else.
    """

    data = tomllib.loads(MANIFEST.read_text())
    source_directory = (
        ROOT / "transliteration" / "crates" / "stalker-game-xlat" / "src"
    )
    files = {
        str(path.relative_to(ROOT)) for path in sorted(source_directory.glob("*.rs"))
    }
    rust = rust_asts(files, production_only=True)
    declarations = {
        key: evidence
        for key, evidence in rust.items()
        if key[1].startswith(RUST_VALUE_DECLARATION_PREFIXES)
    }

    covered: dict[tuple[str, str], set[int]] = {}
    targeted: set[tuple[str, str]] = set()
    for entry in [
        *data.get("body", []),
        *data.get("helper", []),
        *data.get("field", []),
    ]:
        for target in entry.get("rust", []):
            key = (target["file"], target["item"])
            evidence = declarations.get(key)
            if evidence is None or target.get("role", "semantic") == "reachability":
                continue
            targeted.add(key)
            nodes = target.get("semantic_nodes", range(len(evidence.nodes)))
            covered.setdefault(key, set()).update(nodes)

    for group in data.get("declaration_group", []):
        pairs, excluded, _errors = declaration_group_pairs(group, java_asts(), rust)
        for java_key, rust_key in pairs:
            if java_key in excluded:
                continue
            evidence = declarations.get(rust_key)
            if evidence is None:
                continue
            targeted.add(rust_key)
            covered.setdefault(rust_key, set()).update(range(len(evidence.nodes)))

    for entry in data.get("rust_only", []):
        for target in entry.get("rust", []):
            key = (target["file"], target["item"])
            evidence = declarations.get(key)
            if evidence is None:
                continue
            targeted.add(key)
            nodes = target.get("nodes", range(len(evidence.nodes)))
            covered.setdefault(key, set()).update(nodes)

    complete: list[tuple[str, str]] = []
    partial: list[tuple[str, str, int, int]] = []
    unmapped: list[tuple[str, str, int]] = []
    for key, evidence in sorted(declarations.items()):
        node_count = len(evidence.nodes)
        covered_count = len(covered.get(key, set()))
        if key in targeted and covered_count == node_count:
            complete.append(key)
        elif covered_count:
            partial.append((*key, covered_count, node_count))
        else:
            unmapped.append((*key, node_count))

    print(
        "reverse production Rust value-declaration inventory: "
        f"{len(complete)}/{len(declarations)} fully reviewed; "
        f"{len(partial)} partial; {len(unmapped)} unmapped"
    )
    for file, count in sorted(Counter(file for file, _item, _nodes in unmapped).items()):
        print(f"UNMAPPED_RUST_FILE\t{file}\t{count}")
    for file, item, covered_count, node_count in partial:
        print(
            f"PARTIAL_RUST_DECLARATION\t{file}\t{item}\t"
            f"{covered_count}/{node_count} semantic nodes"
        )
    for file, item, node_count in unmapped:
        print(f"UNMAPPED_RUST_DECLARATION\t{file}\t{item}\t{node_count} nodes")
    return 0


def unbound_local_constant_findings(
    data: dict,
    java: dict[tuple[str, str], AstEvidence],
    rust: dict[tuple[str, str], AstEvidence],
) -> list[tuple[str, str, str, str]]:
    """Find same-module constants used without a per-body semantic target.

    A constant declaration being reviewed somewhere is not enough.  One Java
    body can contain ``1.0`` while another contains ``10.0``; if Rust shares a
    candidate-only constant between them, a global declaration inventory only
    proves the constant once and cannot prove that either use corresponds to
    the right Java expression.  Requiring the referenced declaration in the
    same body crosswalk makes that dependency visible to the manual operation
    review and its AST hash.

    This report is deliberately limited to constants declared in the same
    source module.  Imported and associated constants require name resolution,
    while same-module extraction is both unambiguous and the pattern that has
    already caused a false complete claim.
    """

    constants_by_file: dict[str, dict[str, tuple[str, str]]] = {}
    for key in rust:
        file, item = key
        if not item.startswith("const:"):
            continue
        path = item.removeprefix("const:").replace(" ", "")
        constants_by_file.setdefault(file, {})[path] = key

    # A Rust constant that directly represents a reviewed Java declaration is
    # already bound by that declaration crosswalk.  This report is about
    # candidate-only constants extracted from Java body expressions, whose
    # meaning otherwise depends entirely on which body happened to claim the
    # declaration once.
    declaration_bound: set[tuple[str, str]] = set()
    for field in data.get("field", []):
        declaration_bound.update(
            (target["file"], target["item"])
            for target in field.get("rust", [])
            if target.get("role", "semantic") == "semantic"
        )
    for group in data.get("declaration_group", []):
        pairs, excluded, _errors = declaration_group_pairs(group, java, rust)
        declaration_bound.update(
            rust_key for java_key, rust_key in pairs if java_key not in excluded
        )

    findings: list[tuple[str, str, str, str]] = []
    for entry in [*data.get("body", []), *data.get("helper", [])]:
        label = (
            f"{entry.get('java_class', '<helper>')}."
            f"{entry.get('java_method', entry.get('id', '<unknown>'))}"
            f":{entry.get('java_descriptor', '')}"
        )
        targets = entry.get("rust", [])
        targeted = {(target["file"], target["item"]) for target in targets}
        for target in targets:
            file = target["file"]
            item = target["item"]
            if (
                target.get("role", "semantic") != "semantic"
                or not item.startswith(("fn:", "impl:"))
            ):
                continue
            evidence = rust.get((file, item))
            if evidence is None:
                continue
            local_constants = constants_by_file.get(file, {})
            semantic_nodes = target.get("semantic_nodes", range(len(evidence.nodes)))
            for node_index in semantic_nodes:
                if (
                    not isinstance(node_index, int)
                    or not 0 <= node_index < len(evidence.nodes)
                ):
                    continue
                node = evidence.nodes[node_index]
                kind, separator, raw_path = node.partition("\t")
                if not separator or kind not in {"PATH", "PATH_EXPR"}:
                    continue
                path = raw_path.replace(" ", "")
                constant = local_constants.get(path)
                if (
                    constant is not None
                    and constant not in declaration_bound
                    and constant not in targeted
                ):
                    findings.append((label, file, item, constant[1]))

    return sorted(set(findings))


def list_unbound_local_constants() -> int:
    """Print the candidate-only same-module constant dependency audit."""

    data = tomllib.loads(MANIFEST.read_text())
    source_directory = (
        ROOT / "transliteration" / "crates" / "stalker-game-xlat" / "src"
    )
    files = {
        str(path.relative_to(ROOT)) for path in sorted(source_directory.glob("*.rs"))
    }
    rust = rust_asts(files, production_only=True)
    findings = unbound_local_constant_findings(data, java_asts(), rust)
    print(
        "same-module constant dependencies absent from their body crosswalk: "
        f"{len(findings)}"
    )
    for label, file, item, constant in findings:
        print(f"UNBOUND_LOCAL_CONSTANT\t{label}\t{file}\t{item}\t{constant}")
    return 0


def rust_node_ref(value: str, target_count: int, label: str) -> tuple[int, int]:
    try:
        target, node = (int(part) for part in value.split(":", 1))
    except (ValueError, TypeError) as error:
        raise ValueError(f"{label}: invalid Rust node reference {value!r}") from error
    if target < 0 or target >= target_count or node < 0:
        raise ValueError(f"{label}: invalid Rust node reference {value!r}")
    return target, node


def validate_semantic_crosswalk(
    body: dict,
    label: str,
    java_evidence: AstEvidence,
    rust_evidence: list[AstEvidence],
    expected_rust: set[tuple[int, int]] | None = None,
) -> list[str]:
    """Require every executable AST node to participate in one comparison.

    `operation` entries pair one or more Java and Rust nodes under a shared
    semantic operation. `adaptation` entries are the only legal one-sided
    nodes and require a written reason. This makes language/host rewrites
    explicit without claiming syntactic identity.
    """

    errors: list[str] = []
    expected_java = set(range(len(java_evidence.nodes)))
    if expected_rust is None:
        expected_rust = {
            (target, node)
            for target, evidence in enumerate(rust_evidence)
            for node in range(len(evidence.nodes))
        }
    if body.get("java_node_count") != len(expected_java):
        errors.append(
            f"{label}: Java semantic-node ratchet says {body.get('java_node_count')}, "
            f"AST has {len(expected_java)}"
        )
    rust_counts = body.get("rust_node_counts")
    actual_rust_counts = [len(evidence.nodes) for evidence in rust_evidence]
    if rust_counts != actual_rust_counts:
        errors.append(
            f"{label}: Rust semantic-node ratchet says {rust_counts}, "
            f"ASTs have {actual_rust_counts}"
        )

    covered_java: set[int] = set()
    covered_rust: set[tuple[int, int]] = set()

    def add_java(node: int, context: str) -> None:
        if not isinstance(node, int) or node not in expected_java:
            errors.append(f"{label}: {context} has invalid Java node {node!r}")
        elif node in covered_java:
            errors.append(f"{label}: Java node {node} is covered more than once")
        else:
            covered_java.add(node)

    def add_rust(value: str, context: str) -> None:
        try:
            node = rust_node_ref(value, len(rust_evidence), label)
        except ValueError as error:
            errors.append(str(error))
            return
        if node not in expected_rust:
            errors.append(f"{label}: {context} has invalid Rust node {value!r}")
        elif node in covered_rust:
            errors.append(f"{label}: Rust node {value} is covered more than once")
        else:
            covered_rust.add(node)

    def add_java_range(value: object, context: str) -> None:
        if (
            not isinstance(value, list)
            or len(value) != 2
            or not all(isinstance(part, int) for part in value)
            or value[0] > value[1]
        ):
            errors.append(f"{label}: {context} has invalid Java range {value!r}")
            return
        for node in range(value[0], value[1] + 1):
            add_java(node, context)

    def add_rust_range(value: object, context: str) -> None:
        if not isinstance(value, dict):
            errors.append(f"{label}: {context} has invalid Rust range {value!r}")
            return
        target = value.get("target")
        start = value.get("start")
        end = value.get("end")
        if (
            not isinstance(target, int)
            or not isinstance(start, int)
            or not isinstance(end, int)
            or start > end
        ):
            errors.append(f"{label}: {context} has invalid Rust range {value!r}")
            return
        for node in range(start, end + 1):
            add_rust(f"{target}:{node}", context)

    for index, operation in enumerate(body.get("operation", [])):
        context = f"operation {index} ({operation.get('semantic', 'unnamed')})"
        java_nodes = operation.get("java_nodes", [])
        rust_nodes = operation.get("rust_nodes", [])
        java_ranges = operation.get("java_node_ranges", [])
        rust_ranges = operation.get("rust_node_ranges", [])
        if not operation.get("semantic"):
            errors.append(f"{label}: {context} needs a semantic label")
        if (not java_nodes and not java_ranges) or (not rust_nodes and not rust_ranges):
            errors.append(f"{label}: {context} must cover both Java and Rust")
        for node in java_nodes:
            add_java(node, context)
        for value in java_ranges:
            add_java_range(value, context)
        for node in rust_nodes:
            add_rust(node, context)
        for value in rust_ranges:
            add_rust_range(value, context)

    for index, adaptation in enumerate(body.get("adaptation", [])):
        context = f"adaptation {index}"
        side = adaptation.get("side")
        if not adaptation.get("reason"):
            errors.append(f"{label}: {context} needs a reason")
        if side == "java":
            if adaptation.get("rust_nodes") or adaptation.get("rust_node_ranges"):
                errors.append(f"{label}: {context} is Java-only but has Rust nodes")
            for node in adaptation.get("java_nodes", []):
                add_java(node, context)
            for value in adaptation.get("java_node_ranges", []):
                add_java_range(value, context)
        elif side == "rust":
            if adaptation.get("java_nodes") or adaptation.get("java_node_ranges"):
                errors.append(f"{label}: {context} is Rust-only but has Java nodes")
            for node in adaptation.get("rust_nodes", []):
                add_rust(node, context)
            for value in adaptation.get("rust_node_ranges", []):
                add_rust_range(value, context)
        else:
            errors.append(f"{label}: {context} side must be 'java' or 'rust'")

    missing_java = sorted(expected_java - covered_java)
    missing_rust = sorted(expected_rust - covered_rust)
    if missing_java:
        errors.append(f"{label}: uncovered Java semantic nodes {missing_java}")
    if missing_rust:
        errors.append(
            f"{label}: uncovered Rust semantic nodes "
            f"{[f'{target}:{node}' for target, node in missing_rust]}"
        )
    return errors


def inventory(archive: str) -> dict[tuple[str, str, str], str | None]:
    with sqlite3.connect(DATABASE) as connection:
        rows = connection.execute(
            """
            SELECT c.internal_name, m.obfuscated_name, m.descriptor, m.code_sha256
            FROM methods m
            JOIN classes c ON c.id = m.class_id
            JOIN builds b ON b.id = c.build_id
            WHERE b.archive = ?
            ORDER BY c.internal_name, m.ordinal
            """,
            (archive,),
        )
    return {(owner, name, descriptor): code for owner, name, descriptor, code in rows}


def validate(list_pending: bool) -> int:
    data = tomllib.loads(MANIFEST.read_text())
    bodies = data.get("body", [])
    helpers = data.get("helper", [])
    rust_only = data.get("rust_only", [])
    original = inventory(data["archive"])
    errors: list[str] = []
    if data.get("total_body_count") != len(original):
        errors.append(
            f"total-body ratchet says {data.get('total_body_count')}, bytecode has {len(original)}"
        )
    if data.get("reviewed_body_count") != len(bodies):
        errors.append(
            f"review ratchet says {data.get('reviewed_body_count')}, manifest has {len(bodies)}"
        )
    semantic_bodies = [
        body for body in bodies if body.get("semantic_status") == "crosswalked"
    ]
    if data.get("semantic_reviewed_body_count", 0) != len(semantic_bodies):
        errors.append(
            "semantic-review ratchet says "
            f"{data.get('semantic_reviewed_body_count', 0)}, manifest has "
            f"{len(semantic_bodies)} crosswalked bodies"
        )
    if data.get("semantic_reviewed_helper_count", 0) != len(helpers):
        errors.append(
            "semantic-helper-review ratchet says "
            f"{data.get('semantic_reviewed_helper_count', 0)}, manifest has "
            f"{len(helpers)} crosswalked canonical helpers"
        )
    if data.get("reviewed_rust_only_count", 0) != len(rust_only):
        errors.append(
            "reviewed-Rust-only ratchet says "
            f"{data.get('reviewed_rust_only_count', 0)}, manifest has "
            f"{len(rust_only)} entries"
        )

    java = java_asts()
    fields = data.get("field", [])
    declaration_groups = data.get("declaration_group", [])
    java_field_keys = {key for key in java if key[1].startswith("<field:")}
    if data.get("total_field_count") != len(java_field_keys):
        errors.append(
            f"total-field ratchet says {data.get('total_field_count')}, "
            f"canonical javac AST has {len(java_field_keys)} declarations"
        )
    rust_files = {
        target["file"]
        for entry in [*bodies, *helpers, *fields, *rust_only]
        for target in entry.get("rust", [])
    }
    rust_files.update(
        group["rust_file"]
        for group in declaration_groups
        if isinstance(group.get("rust_file"), str)
    )
    rust = rust_asts(rust_files)
    for label, file, item, constant in unbound_local_constant_findings(data, java, rust):
        errors.append(
            f"{label}: same-module candidate constant {file}::{constant} is used by "
            f"{item} but absent from this body crosswalk"
        )
    reviewed: set[tuple[str, str, str]] = set()
    for body in bodies:
        key = (body["java_raw_class"], body["java_method"], body["java_descriptor"])
        label = f"{body['java_class']}.{body['java_method']}:{body['java_descriptor']}"
        if key in reviewed:
            errors.append(f"duplicate reviewed bytecode body {label}")
            continue
        reviewed.add(key)
        code_hash = original.get(key)
        if key not in original:
            errors.append(f"unknown original bytecode body {label}")
        elif code_hash != body.get("original_code_sha256"):
            errors.append(f"original bytecode changed for {label}")

        java_key = (body["java_class"], body["java_item"])
        java_evidence = java.get(java_key)
        if java_evidence is None:
            errors.append(f"missing Java AST {java_key[0]}.{java_key[1]}")
        elif digest(java_evidence.ast) != body.get("java_ast_sha256"):
            errors.append(f"canonical Java AST changed for {label}")

        targets = body.get("rust", [])
        if not targets and body.get("classification") != "erased":
            errors.append(f"{label}: no Rust AST target without classification=erased")
        if not body.get("reason"):
            errors.append(f"{label}: manual review requires a reason")
        target_evidence: list[AstEvidence] = []
        semantic_target_evidence: list[AstEvidence] = []
        selected_semantic_nodes: set[tuple[int, int]] = set()
        for target in targets:
            rust_key = (target["file"], target["item"])
            rust_ast = rust.get(rust_key)
            if rust_ast is None:
                errors.append(f"missing Rust AST {rust_key[0]}::{rust_key[1]} for {label}")
            elif digest(rust_ast.ast) != target.get("ast_sha256"):
                errors.append(
                    f"reviewed Rust AST changed for {label}: {rust_key[0]}::{rust_key[1]}"
                )
            else:
                target_evidence.append(rust_ast)
                if target.get("role", "semantic") == "semantic":
                    semantic_index = len(semantic_target_evidence)
                    semantic_target_evidence.append(rust_ast)
                    nodes = target.get("semantic_nodes", range(len(rust_ast.nodes)))
                    if "semantic_nodes" in target and not target.get("selection_reason"):
                        errors.append(
                            f"{label}: selected Rust semantic nodes need a selection_reason"
                        )
                    for node in nodes:
                        if (
                            not isinstance(node, int)
                            or node < 0
                            or node >= len(rust_ast.nodes)
                        ):
                            errors.append(
                                f"{label}: invalid semantic node {node!r} for "
                                f"{rust_key[0]}::{rust_key[1]}"
                            )
                        else:
                            selected_semantic_nodes.add((semantic_index, node))
                elif target.get("role") != "reachability":
                    errors.append(
                        f"{label}: Rust target role must be 'semantic' or 'reachability'"
                    )
        if body.get("semantic_status") == "crosswalked" and java_evidence is not None:
            if len(target_evidence) == len(targets):
                errors.extend(
                    validate_semantic_crosswalk(
                        body,
                        label,
                        java_evidence,
                        semantic_target_evidence,
                        selected_semantic_nodes,
                    )
                )
        elif "semantic_status" in body:
            errors.append(
                f"{label}: semantic_status must be 'crosswalked' when present"
            )

    reviewed_helpers: set[tuple[str, str]] = set()
    for helper in helpers:
        java_key = (helper["java_class"], helper["java_item"])
        label = f"canonical helper {java_key[0]}.{java_key[1]}"
        if java_key in reviewed_helpers:
            errors.append(f"duplicate reviewed {label}")
            continue
        reviewed_helpers.add(java_key)
        java_evidence = java.get(java_key)
        if java_evidence is None:
            errors.append(f"missing Java AST for {label}")
            continue
        if digest(java_evidence.ast) != helper.get("java_ast_sha256"):
            errors.append(f"canonical Java AST changed for {label}")
        if not helper.get("reason"):
            errors.append(f"{label}: semantic helper review requires a reason")

        targets = helper.get("rust", [])
        if not targets:
            errors.append(f"{label}: no Rust AST target")
            continue
        semantic_evidence: list[AstEvidence] = []
        selected_nodes: set[tuple[int, int]] = set()
        all_targets_valid = True
        for target in targets:
            rust_key = (target["file"], target["item"])
            rust_ast = rust.get(rust_key)
            if rust_ast is None:
                errors.append(
                    f"missing Rust AST {rust_key[0]}::{rust_key[1]} for {label}"
                )
                all_targets_valid = False
                continue
            if digest(rust_ast.ast) != target.get("ast_sha256"):
                errors.append(
                    f"reviewed Rust AST changed for {label}: "
                    f"{rust_key[0]}::{rust_key[1]}"
                )
                all_targets_valid = False
                continue
            role = target.get("role", "semantic")
            if role == "reachability":
                continue
            if role != "semantic":
                errors.append(
                    f"{label}: Rust target role must be 'semantic' or 'reachability'"
                )
                all_targets_valid = False
                continue
            semantic_index = len(semantic_evidence)
            semantic_evidence.append(rust_ast)
            nodes = target.get("semantic_nodes", range(len(rust_ast.nodes)))
            if "semantic_nodes" in target and not target.get("selection_reason"):
                errors.append(
                    f"{label}: selected Rust semantic nodes need a selection_reason"
                )
            for node in nodes:
                if not isinstance(node, int) or node < 0 or node >= len(rust_ast.nodes):
                    errors.append(
                        f"{label}: invalid semantic node {node!r} for "
                        f"{rust_key[0]}::{rust_key[1]}"
                    )
                else:
                    selected_nodes.add((semantic_index, node))
        if all_targets_valid:
            errors.extend(
                validate_semantic_crosswalk(
                    helper,
                    label,
                    java_evidence,
                    semantic_evidence,
                    selected_nodes,
                )
            )

    reviewed_fields: set[tuple[str, str]] = set()
    for field in fields:
        java_key = (field["java_class"], field["java_item"])
        label = f"{java_key[0]}.{java_key[1]}"
        if java_key in reviewed_fields:
            errors.append(f"duplicate reviewed Java declaration {label}")
            continue
        reviewed_fields.add(java_key)
        if java_key not in java_field_keys:
            errors.append(f"unknown canonical Java declaration {label}")
        java_evidence = java.get(java_key)
        if java_evidence is None:
            errors.append(f"missing Java AST {label}")
            continue
        if digest(java_evidence.ast) != field.get("java_ast_sha256"):
            errors.append(f"canonical Java field AST changed for {label}")
        if not field.get("reason"):
            errors.append(f"{label}: semantic declaration review requires a reason")

        semantic_evidence: list[AstEvidence] = []
        selected_nodes: set[tuple[int, int]] = set()
        all_targets_valid = True
        for target in field.get("rust", []):
            rust_key = (target["file"], target["item"])
            rust_ast = rust.get(rust_key)
            if rust_ast is None:
                errors.append(
                    f"missing Rust AST {rust_key[0]}::{rust_key[1]} for {label}"
                )
                all_targets_valid = False
                continue
            if digest(rust_ast.ast) != target.get("ast_sha256"):
                errors.append(
                    f"reviewed Rust AST changed for {label}: "
                    f"{rust_key[0]}::{rust_key[1]}"
                )
                all_targets_valid = False
                continue
            if target.get("role", "semantic") == "reachability":
                continue
            if target.get("role", "semantic") != "semantic":
                errors.append(
                    f"{label}: Rust target role must be 'semantic' or 'reachability'"
                )
                all_targets_valid = False
                continue
            semantic_index = len(semantic_evidence)
            semantic_evidence.append(rust_ast)
            nodes = target.get("semantic_nodes", range(len(rust_ast.nodes)))
            for node in nodes:
                if not isinstance(node, int) or node < 0 or node >= len(rust_ast.nodes):
                    errors.append(
                        f"{label}: invalid semantic node {node!r} for "
                        f"{rust_key[0]}::{rust_key[1]}"
                    )
                else:
                    selected_nodes.add((semantic_index, node))
        if not field.get("rust"):
            errors.append(f"{label}: no Rust AST target")
        elif all_targets_valid:
            errors.extend(
                validate_semantic_crosswalk(
                    field,
                    label,
                    java_evidence,
                    semantic_evidence,
                    selected_nodes,
                )
            )

    declaration_group_semantic_coverage: set[tuple[str, str, int]] = set()
    reviewed_declaration_group_ids: set[str] = set()
    for group in declaration_groups:
        group_id = group.get("id")
        label = f"declaration group {group_id!r}"
        if not isinstance(group_id, str) or not group_id:
            errors.append("declaration group needs a non-empty id")
        elif group_id in reviewed_declaration_group_ids:
            errors.append(f"duplicate {label}")
        else:
            reviewed_declaration_group_ids.add(group_id)
        pairs, excluded, group_errors = declaration_group_pairs(group, java, rust)
        errors.extend(group_errors)
        for java_key, rust_key in pairs:
            if java_key in excluded:
                if java_key not in reviewed_fields:
                    errors.append(
                        f"{label}: excluded {java_key[0]}.{java_key[1]} is not "
                        "individually crosswalked"
                    )
                continue
            if java_key in reviewed_fields:
                errors.append(
                    f"{label}: Java declaration is already crosswalked: "
                    f"{java_key[0]}.{java_key[1]}"
                )
                continue
            reviewed_fields.add(java_key)
            rust_evidence = rust.get(rust_key)
            if rust_evidence is not None:
                declaration_group_semantic_coverage.update(
                    (rust_key[0], rust_key[1], node)
                    for node in range(len(rust_evidence.nodes))
                )

    if data.get("semantic_reviewed_field_count", 0) != len(reviewed_fields):
        errors.append(
            "semantic-field-review ratchet says "
            f"{data.get('semantic_reviewed_field_count', 0)}, manifest/group review has "
            f"{len(reviewed_fields)} crosswalked declarations"
        )

    semantic_coverage = set(declaration_group_semantic_coverage)
    for entry in [*bodies, *helpers, *fields]:
        for target in entry.get("rust", []):
            if target.get("role", "semantic") != "semantic":
                continue
            rust_key = (target["file"], target["item"])
            rust_ast = rust.get(rust_key)
            if rust_ast is None:
                continue
            nodes = target.get("semantic_nodes", range(len(rust_ast.nodes)))
            semantic_coverage.update((rust_key[0], rust_key[1], node) for node in nodes)

    reviewed_rust_only_ids: set[str] = set()
    rust_only_coverage: set[tuple[str, str, int]] = set()
    for entry in rust_only:
        entry_id = entry.get("id")
        label = f"Rust-only entry {entry_id!r}"
        if not isinstance(entry_id, str) or not entry_id:
            errors.append("Rust-only entry needs a non-empty id")
        elif entry_id in reviewed_rust_only_ids:
            errors.append(f"duplicate {label}")
        else:
            reviewed_rust_only_ids.add(entry_id)
        if entry.get("category") not in RUST_ONLY_CATEGORIES:
            errors.append(
                f"{label}: category must be one of "
                f"{', '.join(sorted(RUST_ONLY_CATEGORIES))}"
            )
        if not entry.get("reason"):
            errors.append(f"{label}: manual classification requires a reason")
        targets = entry.get("rust", [])
        if not targets:
            errors.append(f"{label}: no Rust AST target")
        for target in targets:
            rust_key = (target["file"], target["item"])
            if not target["file"].startswith(
                "transliteration/crates/stalker-game-xlat/src/"
            ):
                errors.append(
                    f"{label}: Rust-only ledger is limited to the candidate crate: "
                    f"{rust_key[0]}"
                )
            if not target["item"].startswith(
                ("fn:", "impl:", *RUST_VALUE_DECLARATION_PREFIXES)
            ):
                errors.append(
                    f"{label}: target must be a function, method, or value "
                    f"declaration: {rust_key[1]}"
                )
            rust_ast = rust.get(rust_key)
            if rust_ast is None:
                errors.append(
                    f"missing Rust AST {rust_key[0]}::{rust_key[1]} for {label}"
                )
                continue
            if digest(rust_ast.ast) != target.get("ast_sha256"):
                errors.append(
                    f"reviewed Rust AST changed for {label}: "
                    f"{rust_key[0]}::{rust_key[1]}"
                )
                continue
            nodes = target.get("nodes", range(len(rust_ast.nodes)))
            if "nodes" in target and not target.get("selection_reason"):
                errors.append(f"{label}: selected Rust-only nodes need a selection_reason")
            for node in nodes:
                if not isinstance(node, int) or node < 0 or node >= len(rust_ast.nodes):
                    errors.append(
                        f"{label}: invalid Rust-only node {node!r} for "
                        f"{rust_key[0]}::{rust_key[1]}"
                    )
                    continue
                key = (rust_key[0], rust_key[1], node)
                if key in semantic_coverage:
                    errors.append(
                        f"{label}: Rust-only node is already semantic: "
                        f"{rust_key[0]}::{rust_key[1]} node {node}"
                    )
                if key in rust_only_coverage:
                    errors.append(
                        f"{label}: Rust-only node is classified more than once: "
                        f"{rust_key[0]}::{rust_key[1]} node {node}"
                    )
                rust_only_coverage.add(key)

    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    pending = set(original) - reviewed
    print(
        f"manual Java/Rust body audit: {len(reviewed)}/{len(original)} reviewed "
        f"({len(pending)} pending; constructors and class initializers included)"
    )
    print(
        "exhaustive semantic AST crosswalk: "
        f"{len(semantic_bodies)}/{len(original)} bodies"
    )
    print(
        "canonical source-only helper AST crosswalks: "
        f"{len(reviewed_helpers)}"
    )
    print(
        "exhaustive Java/Rust declaration AST crosswalk: "
        f"{len(reviewed_fields)}/{len(java_field_keys)} fields, globals, and constants"
    )
    print(
        "reviewed candidate-only Rust classifications: "
        f"{len(reviewed_rust_only_ids)} entries, {len(rust_only_coverage)} AST nodes"
    )
    if list_pending:
        for owner, name, descriptor in sorted(pending):
            print(f"PENDING {owner}.{name}:{descriptor}")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--list-pending", action="store_true")
    parser.add_argument(
        "--list-unmapped-rust",
        action="store_true",
        help="list production candidate functions without full semantic AST coverage",
    )
    parser.add_argument(
        "--list-unmapped-fields",
        action="store_true",
        help="list canonical Java value declarations absent from the crosswalk",
    )
    parser.add_argument(
        "--list-unmapped-rust-declarations",
        action="store_true",
        help="list candidate fields, constants, and variants without reverse semantic coverage",
    )
    parser.add_argument(
        "--list-unbound-local-constants",
        action="store_true",
        help="list same-module constants used without a target in that body crosswalk",
    )
    parser.add_argument(
        "--show-java-nodes",
        metavar="CLASS.ITEM",
        help="print indexed javac body nodes for one canonical Java AST item",
    )
    parser.add_argument(
        "--show-rust-nodes",
        nargs=2,
        metavar=("FILE", "ITEM"),
        help="print indexed syn body nodes for one Rust AST item",
    )
    arguments = parser.parse_args()
    if arguments.show_java_nodes:
        owner, item = arguments.show_java_nodes.split(".", 1)
        evidence = java_asts().get((owner, item))
        if evidence is None:
            parser.error(f"unknown Java AST item {arguments.show_java_nodes}")
        for index, node in enumerate(evidence.nodes):
            print(f"{index}\t{node}")
        return 0
    if arguments.show_rust_nodes:
        file, item = arguments.show_rust_nodes
        evidence = rust_asts({file}).get((file, item))
        if evidence is None:
            parser.error(f"unknown Rust AST item {file}::{item}")
        for index, node in enumerate(evidence.nodes):
            print(f"{index}\t{node}")
        return 0
    status = validate(arguments.list_pending)
    if status == 0:
        if arguments.list_unmapped_rust:
            list_unmapped_rust()
        if arguments.list_unmapped_fields:
            list_unmapped_java_fields()
        if arguments.list_unmapped_rust_declarations:
            list_unmapped_rust_declarations()
        if arguments.list_unbound_local_constants:
            list_unbound_local_constants()
    return status


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Compare reviewed original-bytecode call edges with Rust production paths.

The state oracle proves equality after a function runs. This gate proves that
the live host can actually reach that function through the same semantic call
graph. It deliberately understands Rust adapter/event hops: a Java direct call
may cross `stalker-game-xlat` -> `stalker-linux`, but every hop must be named in
the manifest and present inside its production caller.
"""

from __future__ import annotations

import argparse
import json
import re
import sqlite3
import sys
import tomllib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
DATABASE = ROOT / "_reference" / "java-symbols.sqlite3"
GRAPH_DIR = ROOT / "transliteration" / "audits" / "call-graphs"
MAPPINGS = ROOT / "java/reconstruction/mappings/m3g-n70/mappings.tiny"
METHOD_AUDIT = ROOT / "transliteration" / "audits" / "method-audit.toml"


def reviewed_java_methods(path: Path = MAPPINGS) -> dict[str, str]:
    """Map raw N70 signatures to their reviewed class and method names."""

    methods: dict[str, str] = {}
    raw_class: str | None = None
    semantic_class: str | None = None
    for line in path.read_text().splitlines():
        columns = line.split("\t")
        if columns[0] == "c":
            raw_class, semantic_class = columns[1:3]
            continue
        if len(columns) >= 5 and columns[0] == "" and columns[1] == "m":
            if raw_class is None or semantic_class is None:
                raise ValueError("method mapping appears before its class")
            descriptor, raw_name, semantic_name = columns[2:5]
            methods[f"{raw_class}.{raw_name}:{descriptor}"] = (
                f"{semantic_class}.{semantic_name}"
            )
    return methods


def _rust_braced_body(source: str, start: int, label: str) -> str:
    """Return the body beginning at one opening brace."""

    depth = 0
    index = start
    state = "code"
    block_depth = 0
    raw_hashes = 0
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
            raw = re.match(r'r(#+)?"', source[index:])
            if raw:
                raw_hashes = len(raw.group(1) or "")
                state = "raw"
                index += len(raw.group(0))
                continue
            if char == '"':
                state = "string"
            elif char == "'" and next_char and next_char != "_":
                state = "char"
            elif char == "{":
                depth += 1
            elif char == "}":
                depth -= 1
                if depth == 0:
                    return source[start + 1 : index]
            index += 1
            continue
        if state == "line":
            if char == "\n":
                state = "code"
            index += 1
            continue
        if state == "block":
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
            continue
        if state in {"string", "char"}:
            if char == "\\":
                index += 2
            elif (state == "string" and char == '"') or (state == "char" and char == "'"):
                state = "code"
                index += 1
            else:
                index += 1
            continue
        if state == "raw":
            end = '"' + ("#" * raw_hashes)
            if source.startswith(end, index):
                state = "code"
                index += len(end)
            else:
                index += 1
    raise ValueError(f"{label} body is unterminated")


def rust_function_body(source: str, name: str) -> str:
    """Return one Rust function body, optionally scoped to an impl owner.

    A manifest may use `EquipmentScreen::key_pressed` when a module contains
    several methods named `key_pressed`. The owner is part of the production
    edge: accepting an arbitrary same-named method would let the graph go green
    against the wrong screen.
    """

    scopes = [source]
    function_name = name
    if "::" in name:
        owner, function_name = name.rsplit("::", 1)
        impl_pattern = re.compile(
            rf"\bimpl(?:\s*<[^{{;]*>)?\s+"
            rf"(?:[^{{;]*?\s+for\s+)?{re.escape(owner)}"
            rf"(?:\s*<[^{{;]*>)?\s*\{{"
        )
        impl_matches = list(impl_pattern.finditer(source))
        if not impl_matches:
            raise ValueError(f"expected an impl {owner}, found 0")
        scopes = [
            _rust_braced_body(source, match.end() - 1, f"impl {owner}")
            for match in impl_matches
        ]

    pattern = re.compile(
        rf"\bfn\s+{re.escape(function_name)}\s*(?:<[^{{;]*>)?\s*\("
    )
    matches = [
        (scope, match)
        for scope in scopes
        for match in pattern.finditer(scope)
    ]
    if len(matches) != 1:
        raise ValueError(f"expected one fn {name}, found {len(matches)}")
    scope, match = matches[0]
    start = scope.find("{", match.end())
    if start < 0:
        raise ValueError(f"fn {name} has no body")
    return _rust_braced_body(scope, start, f"fn {name}")


def java_calls(connection: sqlite3.Connection, archive: str, caller: str) -> set[str]:
    owner_and_name, descriptor = caller.split(":", 1)
    owner, name = owner_and_name.rsplit(".", 1)
    row = connection.execute(
        """
        SELECT m.calls_json
        FROM methods m
        JOIN classes c ON c.id = m.class_id
        JOIN builds b ON b.id = c.build_id
        WHERE b.archive = ? AND c.internal_name = ?
          AND m.obfuscated_name = ? AND m.descriptor = ?
        """,
        (archive, owner, name, descriptor),
    ).fetchall()
    if len(row) != 1:
        raise ValueError(f"{archive}: expected one Java caller {caller}, found {len(row)}")
    return set(json.loads(row[0][0]))


def reviewed_java_edges(
    connection: sqlite3.Connection,
    archive: str,
    semantic_methods: dict[str, str] | None = None,
) -> set[tuple[str, str]]:
    """Inventory every original edge whose two endpoints are reviewed methods.

    Manifests intentionally grow subsystem by subsystem.  Without this
    denominator, "150 checked edges" can sound like graph completeness even
    though it is only the reviewed live-path subset.  Constructors, JDK/MIDP
    endpoints and methods outside the semantic mapping remain outside this
    particular inventory; explicit manifest edges to them are still checked.
    """

    semantic_methods = semantic_methods or reviewed_java_methods()
    rows = connection.execute(
        """
        SELECT c.internal_name, m.obfuscated_name, m.descriptor, m.calls_json
        FROM methods m
        JOIN classes c ON c.id = m.class_id
        JOIN builds b ON b.id = c.build_id
        WHERE b.archive = ?
        """,
        (archive,),
    )
    edges: set[tuple[str, str]] = set()
    for owner, name, descriptor, calls_json in rows:
        caller = f"{owner}.{name}:{descriptor}"
        if caller not in semantic_methods:
            continue
        for callee in json.loads(calls_json):
            if callee in semantic_methods:
                edges.add((caller, callee))
    return edges


def reviewed_java_bodies(path: Path = METHOD_AUDIT) -> dict[str, str]:
    """Map every audited raw body, including constructors, to a stable label."""

    data = tomllib.loads(path.read_text())
    return {
        f"{body['java_raw_class']}.{body['java_method']}:{body['java_descriptor']}": (
            f"{body['java_class']}.{body['java_item']}"
        )
        for body in data.get("body", [])
    }


def reviewed_java_body_audits(path: Path = METHOD_AUDIT) -> dict[str, dict[str, object]]:
    """Return the full audited-body record keyed by its raw JVM signature.

    External calls which disappear solely because Java has a runtime concept
    Rust does not (notably ``Object.<init>``) should be evidenced by the
    already hash-locked body audit, not by adding a ceremonial Rust helper or a
    source comment.  Keeping the full record lets a manifest ratchet the exact
    reviewed classification as well as the caller identity.
    """

    data = tomllib.loads(path.read_text())
    return {
        f"{body['java_raw_class']}.{body['java_method']}:{body['java_descriptor']}": body
        for body in data.get("body", [])
    }


def reviewed_external_java_edges(
    connection: sqlite3.Connection,
    archive: str,
    reviewed_bodies: dict[str, str] | None = None,
) -> set[tuple[str, str]]:
    """Inventory calls from audited bodies to classes outside the N70 JAR.

    This is the platform-boundary denominator omitted by the internal graph:
    CLDC/JDK, LCDUI, RMS, MMAPI, and JSR-184 calls.  Constructors and class
    initializers are included because the body audit includes them too.
    """

    reviewed_bodies = reviewed_bodies or reviewed_java_bodies()
    rows = list(
        connection.execute(
            """
            SELECT c.internal_name, m.obfuscated_name, m.descriptor, m.calls_json
            FROM methods m
            JOIN classes c ON c.id = m.class_id
            JOIN builds b ON b.id = c.build_id
            WHERE b.archive = ?
            """,
            (archive,),
        )
    )
    archive_methods = {
        f"{owner}.{name}:{descriptor}"
        for owner, name, descriptor, _calls_json in rows
    }
    edges: set[tuple[str, str]] = set()
    for owner, name, descriptor, calls_json in rows:
        caller = f"{owner}.{name}:{descriptor}"
        if caller not in reviewed_bodies:
            continue
        for callee in json.loads(calls_json):
            if callee not in archive_methods:
                edges.add((caller, callee))
    return edges


def manifest_java_edges(paths: list[Path]) -> set[tuple[str, str]]:
    """Return unique original edges reviewed by the selected manifests.

    Most entries prove a concrete Rust call path.  A small number can instead
    carry a checked ``adaptation`` when the Java call is deliberately absent
    (for example, a device busy-spin replaced by native presentation pacing).
    Those still belong in the denominator, but the report counts them
    separately so 100% never silently means 100% syntactically identical.
    """

    edges: set[tuple[str, str]] = set()
    for path in paths:
        data = tomllib.loads(path.read_text())
        for edge in data.get("edge", []):
            edges.add((edge["java_caller"], edge["java_callee"]))
    return edges


def java_owner(signature: str) -> str:
    """The raw declaring class from `owner.name:descriptor`."""

    return signature.split(":", 1)[0].rsplit(".", 1)[0]


def check_manifest(path: Path, connection: sqlite3.Connection) -> tuple[int, list[str]]:
    data = tomllib.loads(path.read_text())
    scenario = data["scenario"]
    archive = data["archive"]
    edges = data.get("edge", [])
    errors: list[str] = []
    if len(edges) != data.get("edge_count"):
        errors.append(
            f"{scenario}: edge ratchet says {data.get('edge_count')}, manifest has {len(edges)}"
        )
    forbidden = data.get("forbidden_rust", [])
    if len(forbidden) != data.get("forbidden_count", 0):
        errors.append(
            f"{scenario}: forbidden-edge ratchet says {data.get('forbidden_count', 0)}, "
            f"manifest has {len(forbidden)}"
        )
    sequences = data.get("rust_sequence", [])
    if len(sequences) != data.get("sequence_count", 0):
        errors.append(
            f"{scenario}: ordered-sequence ratchet says {data.get('sequence_count', 0)}, "
            f"manifest has {len(sequences)}"
        )

    body_cache: dict[tuple[Path, str], str] = {}
    semantic_methods = reviewed_java_methods()
    body_audits = reviewed_java_body_audits()
    for edge in edges:
        semantic = edge["semantic"]
        for endpoint in ("java_caller", "java_callee"):
            raw = edge[endpoint]
            reviewed = semantic_methods.get(raw)
            if reviewed is not None and reviewed not in semantic:
                errors.append(
                    f"{scenario}: semantic label mismatch: {raw} is reviewed as "
                    f"{reviewed}, but edge is labelled {semantic!r}"
                )
        try:
            calls = java_calls(connection, archive, edge["java_caller"])
            if edge["java_callee"] not in calls:
                errors.append(
                    f"{scenario}: original edge missing: {semantic} "
                    f"({edge['java_caller']} !-> {edge['java_callee']})"
                )
        except (ValueError, sqlite3.Error) as error:
            errors.append(f"{scenario}: {semantic}: {error}")

        rust_hops = edge.get("rust", [])
        adaptation = edge.get("adaptation")
        if rust_hops and adaptation is not None:
            errors.append(f"{scenario}: {semantic}: Rust path and adaptation are exclusive")
        if not rust_hops and adaptation is None:
            errors.append(f"{scenario}: no Rust path or explicit adaptation for {semantic}")
        if adaptation is not None:
            if not isinstance(adaptation, dict):
                errors.append(f"{scenario}: {semantic}: adaptation must be a table")
            elif not adaptation.get("reason"):
                errors.append(f"{scenario}: {semantic}: adaptation needs a reason")
            else:
                audit_classification = adaptation.get("audit_classification")
                evidence_file = adaptation.get("evidence_file")
                evidence_caller = adaptation.get("evidence_caller")
                evidence_token = adaptation.get("evidence_token")
                has_source_evidence = all(
                    isinstance(value, str) and value
                    for value in (evidence_file, evidence_caller, evidence_token)
                )
                has_audit_evidence = isinstance(audit_classification, str) and bool(
                    audit_classification
                )
                if has_source_evidence and has_audit_evidence:
                    errors.append(
                        f"{scenario}: {semantic}: adaptation source and body-audit "
                        "evidence are exclusive"
                    )
                elif has_audit_evidence:
                    audited = body_audits.get(edge["java_caller"])
                    if audited is None:
                        errors.append(
                            f"{scenario}: adaptation body audit missing for {semantic}: "
                            f"{edge['java_caller']}"
                        )
                    elif audited.get("semantic_status") != "crosswalked":
                        errors.append(
                            f"{scenario}: adaptation body is not semantically crosswalked "
                            f"for {semantic}: {edge['java_caller']}"
                        )
                    elif audited.get("classification") != audit_classification:
                        errors.append(
                            f"{scenario}: adaptation body classification changed for "
                            f"{semantic}: expected {audit_classification}, found "
                            f"{audited.get('classification')}"
                        )
                elif not has_source_evidence:
                    errors.append(
                        f"{scenario}: {semantic}: adaptation needs evidence_file, "
                        "evidence_caller, and evidence_token, or an "
                        "audit_classification"
                    )
                else:
                    source_path = ROOT / evidence_file
                    key = (source_path, evidence_caller)
                    try:
                        if key not in body_cache:
                            body_cache[key] = rust_function_body(
                                source_path.read_text(), evidence_caller
                            )
                        if evidence_token not in body_cache[key]:
                            errors.append(
                                f"{scenario}: adaptation evidence missing for {semantic}: "
                                f"{evidence_file}::{evidence_caller} !-> {evidence_token}"
                            )
                    except (OSError, ValueError) as error:
                        errors.append(f"{scenario}: {semantic}: {error}")
        for hop in rust_hops:
            source_path = ROOT / hop["file"]
            key = (source_path, hop["caller"])
            try:
                if key not in body_cache:
                    body_cache[key] = rust_function_body(
                        source_path.read_text(), hop["caller"]
                    )
                if hop["callee"] not in body_cache[key]:
                    errors.append(
                        f"{scenario}: Rust hop missing for {semantic}: "
                        f"{hop['file']}::{hop['caller']} !-> {hop['callee']}"
                    )
            except (OSError, ValueError) as error:
                errors.append(f"{scenario}: {semantic}: {error}")
    for sequence in sequences:
        semantic = sequence["semantic"]
        source_path = ROOT / sequence["file"]
        key = (source_path, sequence["caller"])
        try:
            if key not in body_cache:
                body_cache[key] = rust_function_body(
                    source_path.read_text(), sequence["caller"]
                )
            body = body_cache[key]
            cursor = 0
            for callee in sequence.get("callees", []):
                found = body.find(callee, cursor)
                if found < 0:
                    errors.append(
                        f"{scenario}: ordered Rust sequence missing/reordered for {semantic}: "
                        f"{sequence['file']}::{sequence['caller']} -> {callee}"
                    )
                    break
                cursor = found + len(callee)
        except (OSError, ValueError) as error:
            errors.append(f"{scenario}: {semantic}: {error}")
    for edge in forbidden:
        semantic = edge["semantic"]
        token = edge["callee"]
        if "file" in edge:
            source_paths = [ROOT / edge["file"]]
        else:
            source_paths = sorted(ROOT.glob(edge["glob"]))
            if not source_paths:
                errors.append(
                    f"{scenario}: {semantic}: forbidden glob matched no files: "
                    f"{edge['glob']}"
                )
        for source_path in source_paths:
            try:
                source = source_path.read_text()
                caller = edge.get("caller")
                haystack = rust_function_body(source, caller) if caller else source
                if token in haystack:
                    scope = f"::{caller}" if caller else ""
                    errors.append(
                        f"{scenario}: forbidden Rust edge present for {semantic}: "
                        f"{source_path.relative_to(ROOT)}{scope} -> {token}"
                    )
            except (OSError, ValueError) as error:
                errors.append(f"{scenario}: {semantic}: {error}")
    return len(edges), errors


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--list-uncovered",
        action="store_true",
        help="print every reviewed N70 bytecode edge not yet in a manifest",
    )
    parser.add_argument(
        "--list-uncovered-external",
        action="store_true",
        help="print every audited N70 platform call not yet in a manifest",
    )
    parser.add_argument("manifests", nargs="*", type=Path)
    arguments = parser.parse_args()
    manifests = arguments.manifests or sorted(GRAPH_DIR.glob("*.toml"))
    if not manifests:
        print("no call-graph manifests", file=sys.stderr)
        return 1

    total = 0
    errors: list[str] = []
    resolved_manifests = [
        manifest if manifest.is_absolute() else ROOT / manifest
        for manifest in manifests
    ]
    with sqlite3.connect(DATABASE) as connection:
        for path in resolved_manifests:
            count, found = check_manifest(path, connection)
            total += count
            errors.extend(found)
        if errors:
            print("\n".join(errors), file=sys.stderr)
            return 1

        semantic_methods = reviewed_java_methods()
        original = reviewed_java_edges(
            connection, "Stalker_ru_nokn70.jar", semantic_methods
        )
        manifested = manifest_java_edges(resolved_manifests)
        covered = original & manifested
        original_cross_class = {
            edge for edge in original if java_owner(edge[0]) != java_owner(edge[1])
        }
        covered_cross_class = original_cross_class & manifested
        reviewed_bodies = reviewed_java_bodies()
        external = reviewed_external_java_edges(
            connection, "Stalker_ru_nokn70.jar", reviewed_bodies
        )
        covered_external = external & manifested

    print(f"port call graphs: {len(manifests)} scenario(s), {total} semantic edges")
    adaptation_count = sum(
        1
        for path in resolved_manifests
        for edge in tomllib.loads(path.read_text()).get("edge", [])
        if edge.get("adaptation") is not None
    )
    print(
        "reviewed N70 bytecode graph manifested: "
        f"{len(covered)}/{len(original)} internal edges; "
        f"{len(covered_cross_class)}/{len(original_cross_class)} cross-class edges; "
        f"{adaptation_count} explicit adaptation(s)"
    )
    print(
        "audited N70 external platform graph manifested: "
        f"{len(covered_external)}/{len(external)} edges; "
        f"{len({callee for _caller, callee in covered_external})}/"
        f"{len({callee for _caller, callee in external})} endpoints"
    )
    if arguments.list_uncovered:
        for caller, callee in sorted(
            original - manifested,
            key=lambda edge: (semantic_methods[edge[0]], semantic_methods[edge[1]]),
        ):
            print(
                f"UNCOVERED {semantic_methods[caller]} -> {semantic_methods[callee]} "
                f"({caller} -> {callee})"
            )
    if arguments.list_uncovered_external:
        for caller, callee in sorted(
            external - manifested,
            key=lambda edge: (reviewed_bodies[edge[0]], edge[1]),
        ):
            print(
                f"UNCOVERED_EXTERNAL {reviewed_bodies[caller]} -> {callee} "
                f"({caller} -> {callee})"
            )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

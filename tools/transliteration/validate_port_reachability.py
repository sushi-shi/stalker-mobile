#!/usr/bin/env python3
"""Compare original N70 and native Rust production-root reachability.

The body and call-edge audits answer two narrower questions: whether every
Java body was translated, and whether every original edge has a reviewed Rust
representation.  Neither proves that the Rust representation is connected to
the executable.  This gate adds that missing denominator:

* a conservative Java closure from the MIDlet and Canvas device callbacks,
  including class initialization and class-hierarchy virtual dispatch; and
* a compiler/linker-resolved Rust closure from ``stalker_linux::main`` and the
  Bevy systems registered as native host callbacks.

The Rust side deliberately uses the debug executable, not source token search
or symbol presence.  Rust rlibs retain public functions which have no callers.
GNU objdump supplies function references, while ELF RELATIVE relocations
resolve the GOT calls Rust uses across crate boundaries.  The small remaining
set of indirect, typed-boundary, oracle-only, or retail-dead targets is
explicitly reviewed and AST-hash locked in ``transliteration/audits/reachability.toml``.

The same closure is applied to every callable target classified as
candidate-only in ``method-audit.toml``. Production host/representation
adapters must be reachable, while oracle-only targets must remain unreachable
so a test fixture cannot silently leak into the shipped path.

Both binary readers parse another program's textual output, so both carry a
stated floor on what they must extract.  A reader that silently returns less
does not report an error, it reports "unreachable", and the counts that would
notice are ratchets whose documented repair is to write the new number down.
See ``MINIMUM_RELATIVE_RELOCATIONS`` and its neighbours.

This remains a static over-approximation: it proves function-level wiring, not
that every branch is feasible or that a campaign visits it.  The manifest says
that plainly rather than presenting closure as live-play coverage.
"""

from __future__ import annotations

from collections import defaultdict, deque
import json
import re
import shutil
import sqlite3
import subprocess
import sys
import tomllib
from pathlib import Path

from validate_port_method_audit import digest, rust_asts


ROOT = Path(__file__).resolve().parents[2]
DATABASE = ROOT / "_reference" / "java-symbols.sqlite3"
METHOD_AUDIT = ROOT / "transliteration" / "audits" / "method-audit.toml"
MANIFEST = ROOT / "transliteration" / "audits" / "reachability.toml"
WORKSPACE_MANIFEST = ROOT / "Cargo.toml"
NATIVE_BINARY = ROOT / "target" / "debug" / "stalker-linux"

FUNCTION_LABEL = re.compile(r"^([0-9a-f]+) <(.*)>:$")
SYMBOL_REFERENCE = re.compile(r"<(.*)>")
COMMENT_ADDRESS = re.compile(r"#\s*([0-9a-f]+)\s*<")
FUNCTION_OFFSET = re.compile(r"[+-]0x[0-9a-f]+$")
RELOCATION_TYPE = "R_X86_64_RELATIVE"

# Floors on what the binary readers must actually extract.
#
# Every quantity below is read out of another program's *textual* output, and
# both readers are written to skip a line they do not recognise. That is the
# right behaviour for one odd line and exactly the wrong behaviour for all of
# them: if `readelf`/`objdump` change their column layout, or the binary is
# built without the section a reader depends on, the reader returns a smaller
# graph and every downstream question is asked of that smaller graph. A thinner
# graph does not answer "is this target reachable?" with an error; it answers
# "no", and the checks that only look for *leaks* into the production closure
# (`leaked_oracle_targets`) go quiet. The counts that would notice are ratchets,
# and a ratchet's documented repair is to record the new number -- so a broken
# parse could be committed as a permanently lowered baseline.
#
# The values are roughly an order of magnitude below what a current debug build
# of `stalker-linux` produces, so ordinary code churn cannot reach them while an
# empty or structurally-misread parse cannot avoid them. Measured 2026-08-17:
# 206,113 relative relocations, 182,892 labelled functions, 215,373 GOT edges
# resolved through those relocations.
MINIMUM_RELATIVE_RELOCATIONS = 20_000
MINIMUM_DISASSEMBLED_FUNCTIONS = 20_000
MINIMUM_RESOLVED_GOT_EDGES = 50_000


class BinaryReadError(RuntimeError):
    """A binary reader produced too little to be believed."""


def raw_signature(body: dict) -> str:
    return (
        f"{body['java_raw_class']}.{body['java_method']}:"
        f"{body['java_descriptor']}"
    )


def java_inventory(archive: str) -> tuple[dict[str, dict], dict[str, dict]]:
    with sqlite3.connect(DATABASE) as connection:
        class_rows = connection.execute(
            """
            SELECT c.internal_name, c.super_name, c.interfaces_json, c.access_flags
            FROM classes c JOIN builds b ON b.id = c.build_id
            WHERE b.archive = ?
            """,
            (archive,),
        )
        classes = {
            owner: {
                "super": super_name,
                "interfaces": json.loads(interfaces),
                "flags": flags,
            }
            for owner, super_name, interfaces, flags in class_rows
        }
        method_rows = connection.execute(
            """
            SELECT c.internal_name, m.obfuscated_name, m.descriptor,
                   m.access_flags, m.calls_json, m.field_refs_json
            FROM methods m
            JOIN classes c ON c.id = m.class_id
            JOIN builds b ON b.id = c.build_id
            WHERE b.archive = ?
            """,
            (archive,),
        )
        methods = {
            f"{owner}.{name}:{descriptor}": {
                "owner": owner,
                "name": name,
                "descriptor": descriptor,
                "flags": flags,
                "calls": json.loads(calls),
                "fields": json.loads(fields),
            }
            for owner, name, descriptor, flags, calls, fields in method_rows
        }
    return classes, methods


def java_conservative_closure(
    classes: dict[str, dict], methods: dict[str, dict], roots: list[str]
) -> set[str]:
    """Class-hierarchy reachability without pretending receiver types are exact."""

    by_signature: dict[tuple[str, str], list[str]] = defaultdict(list)
    for signature, method in methods.items():
        by_signature[(method["name"], method["descriptor"])].append(signature)

    def is_subtype(child: str, parent: str) -> bool:
        pending = [child]
        seen: set[str] = set()
        while pending:
            current = pending.pop()
            if current == parent:
                return True
            if current in seen or current not in classes:
                continue
            seen.add(current)
            info = classes[current]
            if info["super"]:
                pending.append(info["super"])
            pending.extend(info["interfaces"])
        return False

    reached: set[str] = set()
    pending = deque(roots)
    while pending:
        signature = pending.popleft()
        if signature in reached or signature not in methods:
            continue
        reached.add(signature)
        method = methods[signature]

        # Any observed use of a class is a conservative class-initialization
        # trigger. This intentionally over-approximates; a false negative here
        # would be much more dangerous than an explicitly reviewed false edge.
        class_initializer = f"{method['owner']}.<clinit>:()V"
        if class_initializer in methods:
            pending.append(class_initializer)

        for callee in method["calls"]:
            if callee in methods:
                pending.append(callee)
            try:
                owner_and_name, descriptor = callee.split(":", 1)
                owner, name = owner_and_name.rsplit(".", 1)
            except ValueError:
                continue
            if owner not in classes or name in {"<init>", "<clinit>"}:
                continue
            for candidate in by_signature[(name, descriptor)]:
                candidate_owner = methods[candidate]["owner"]
                if is_subtype(candidate_owner, owner):
                    pending.append(candidate)

        # A static field access initializes its owner. calls_json/field_refs_json
        # predate this gate and do not retain the exact get/put opcode, so all
        # internal field owners are conservatively included.
        for field in method["fields"]:
            owner = field.split(".", 1)[0]
            class_initializer = f"{owner}.<clinit>:()V"
            if class_initializer in methods:
                pending.append(class_initializer)
    return reached


def build_native_binary() -> None:
    subprocess.run(
        [
            "cargo",
            "build",
            "--manifest-path",
            str(WORKSPACE_MANIFEST),
            "-p",
            "stalker-linux",
            "--bin",
            "stalker-linux",
        ],
        check=True,
        stdout=subprocess.DEVNULL,
    )


def relative_relocations(binary: Path) -> dict[int, int]:
    output = subprocess.run(
        ["readelf", "-rW", str(binary)],
        check=True,
        capture_output=True,
        text=True,
    ).stdout
    result: dict[int, int] = {}
    typed = 0
    malformed: list[str] = []
    for line in output.splitlines():
        columns = line.split()
        if len(columns) < 3 or columns[2] != RELOCATION_TYPE:
            continue
        typed += 1
        # A row whose type column says RELATIVE but whose offset/addend columns
        # do not parse is format drift, not an oddity to skip: the reader is
        # looking at the right lines and reading them wrongly.
        try:
            result[int(columns[0], 16)] = int(columns[3], 16)
        except (IndexError, ValueError):
            if len(malformed) < 5:
                malformed.append(line.strip())
    if malformed:
        raise BinaryReadError(
            f"readelf -rW {binary}: {typed} {RELOCATION_TYPE} rows, "
            f"{typed - len(result)} of them unparsable; first: {malformed}"
        )
    if len(result) < MINIMUM_RELATIVE_RELOCATIONS:
        raise BinaryReadError(
            f"readelf -rW {binary}: read {len(result)} {RELOCATION_TYPE} "
            f"relocations, expected at least {MINIMUM_RELATIVE_RELOCATIONS}. "
            "Either the binary has no dynamic relocation section or readelf's "
            "output format changed; a thinner relocation table silently thins "
            "the Rust call graph rather than failing."
        )
    return result


def rust_binary_graph(binary: Path) -> dict[str, set[str]]:
    """Read direct and GOT-resolved function references from the linked binary."""

    relocations = relative_relocations(binary)
    graph: dict[str, set[str]] = {}
    address_to_function: dict[int, str] = {}
    address_references: list[tuple[str, int]] = []
    current: str | None = None

    process = subprocess.Popen(
        ["objdump", "-Cd", str(binary)],
        stdout=subprocess.PIPE,
        text=True,
        errors="replace",
    )
    assert process.stdout is not None
    for line in process.stdout:
        label = FUNCTION_LABEL.match(line)
        if label:
            current = label.group(2)
            graph.setdefault(current, set())
            address_to_function[int(label.group(1), 16)] = current
            continue
        if current is None:
            continue
        reference = SYMBOL_REFERENCE.search(line)
        if reference:
            target = FUNCTION_OFFSET.sub("", reference.group(1))
            if target != current:
                graph[current].add(target)
        address = COMMENT_ADDRESS.search(line)
        if address:
            address_references.append((current, int(address.group(1), 16)))
    if process.wait() != 0:
        raise BinaryReadError("objdump failed")
    if len(address_to_function) < MINIMUM_DISASSEMBLED_FUNCTIONS:
        raise BinaryReadError(
            f"objdump -Cd {binary}: labelled {len(address_to_function)} functions, "
            f"expected at least {MINIMUM_DISASSEMBLED_FUNCTIONS}. Either the "
            "executable was built without symbols or objdump's label format "
            "changed; either way the closure below would be computed over a "
            "graph that is missing most of the program."
        )

    # Cross-crate Rust calls in a PIE executable usually go through a GOT slot.
    # Resolve that slot's ELF relative relocation back to the actual function.
    resolved = 0
    for caller, referenced_address in address_references:
        target_address = relocations.get(referenced_address)
        target = address_to_function.get(target_address) if target_address else None
        if target:
            graph[caller].add(target)
            resolved += 1
    # The direct `<symbol>` edges survive a broken relocation table, so only
    # this count notices one. It is the whole reason `relative_relocations`
    # exists: without these edges every cross-crate call disappears and the
    # closure quietly stops at crate boundaries.
    if resolved < MINIMUM_RESOLVED_GOT_EDGES:
        raise BinaryReadError(
            f"objdump -Cd {binary}: resolved {resolved} GOT call edges through "
            f"{len(relocations)} relocations, expected at least "
            f"{MINIMUM_RESOLVED_GOT_EDGES} from {len(address_references)} "
            "candidate references. Cross-crate Rust calls are not being "
            "resolved, so the production closure stops at crate boundaries."
        )
    return graph


def transitive_closure(graph: dict[str, set[str]], roots: list[str]) -> set[str]:
    reached: set[str] = set()
    pending = list(roots)
    while pending:
        current = pending.pop()
        if current in reached:
            continue
        reached.add(current)
        pending.extend(graph.get(current, ()))
    return reached


def rust_module(file: str) -> str:
    source = ROOT / file
    manifest = next(
        (parent / "Cargo.toml" for parent in source.parents if (parent / "Cargo.toml").is_file()),
        None,
    )
    if manifest is None:
        raise ValueError(f"no Cargo package owns {file}")
    package = tomllib.loads(manifest.read_text())
    crate = package.get("lib", {}).get("name", package["package"]["name"])
    crate = crate.replace("-", "_")
    stem = source.stem
    return crate if stem == "lib" else f"{crate}::{stem}"


def normalized_owner(owner: str) -> str:
    # Lifetimes are erased from linked symbol names.
    return re.sub(r"<\s*'[A-Za-z_][A-Za-z0-9_]*\s*>", "", owner).replace(" ", "")


def target_symbols(target: tuple[str, str], reached: set[str]) -> set[str]:
    file, item = target
    module = rust_module(file)
    if item.startswith("fn:"):
        prefix = f"{module}::{item[3:]}"
        return {
            symbol
            for symbol in reached
            if symbol == prefix or symbol.startswith(f"{prefix}::<")
        }
    if item.startswith("impl:"):
        owner, method = item[5:].rsplit("::", 1)
        owner = normalized_owner(owner)
        return {
            symbol
            for symbol in reached
            if module in symbol
            and owner in symbol.replace(" ", "")
            and (
                symbol.endswith(f"::{method}")
                or f"::{method}::<" in symbol
            )
        }
    return set()


def target_record(row: dict) -> tuple[str, str]:
    return row["file"], row["item"]


def validate() -> int:
    manifest = tomllib.loads(MANIFEST.read_text())
    method_audit = tomllib.loads(METHOD_AUDIT.read_text())
    archive = manifest["archive"]
    errors: list[str] = []

    audited_bodies = {
        raw_signature(body): body for body in method_audit.get("body", [])
    }
    classes, java_methods = java_inventory(archive)
    java_roots = manifest.get("java_roots", [])
    unknown_roots = sorted(set(java_roots) - set(java_methods))
    if unknown_roots:
        errors.append(f"unknown Java production roots: {unknown_roots}")
    java_reached = java_conservative_closure(classes, java_methods, java_roots)
    definitely_unreached = set(audited_bodies) - java_reached
    java_dead_rows = manifest.get("java_dead", [])
    java_dead = {row.get("signature") for row in java_dead_rows}
    if len(java_dead) != len(java_dead_rows):
        errors.append("duplicate Java dead-method classification")
    for row in java_dead_rows:
        signature = row.get("signature")
        if signature not in audited_bodies:
            errors.append(f"unknown reviewed Java dead method {signature!r}")
        if not row.get("reason"):
            errors.append(f"Java dead method {signature!r} needs a reason")
    if not definitely_unreached <= java_dead:
        errors.append(
            "definitely unreachable Java bodies lack classifications: "
            f"{sorted(definitely_unreached - java_dead)}"
        )
    if set(java_roots) & java_dead:
        errors.append(f"Java roots classified dead: {sorted(set(java_roots) & java_dead)}")
    if len(java_reached) != manifest.get("java_conservative_reachable_count"):
        errors.append(
            "Java conservative closure changed: "
            f"expected {manifest.get('java_conservative_reachable_count')}, "
            f"found {len(java_reached)}"
        )
    if len(definitely_unreached) != manifest.get("java_definitely_unreachable_count"):
        errors.append(
            "Java definitely-unreachable count changed: "
            f"expected {manifest.get('java_definitely_unreachable_count')}, "
            f"found {len(definitely_unreached)}"
        )
    if len(java_dead) != manifest.get("java_reviewed_dead_count"):
        errors.append(
            f"Java reviewed-dead ratchet says {manifest.get('java_reviewed_dead_count')}, "
            f"manifest has {len(java_dead)}"
        )

    root_rows = manifest.get("rust_root", [])
    rust_roots = [row["symbol"] for row in root_rows]
    registration = manifest.get("rust_callback_registration", {})
    ast_files = {
        row["file"]
        for row in [*root_rows, registration]
        if isinstance(row, dict) and row.get("file")
    }

    semantic_targets: dict[tuple[str, str], set[str]] = defaultdict(set)
    target_hashes: dict[tuple[str, str], set[str]] = defaultdict(set)
    for body in method_audit.get("body", []):
        signature = raw_signature(body)
        for target in body.get("rust", []):
            if target.get("role", "semantic") != "semantic":
                continue
            key = target_record(target)
            if not key[1].startswith(("fn:", "impl:")):
                continue
            semantic_targets[key].add(signature)
            target_hashes[key].add(target["ast_sha256"])
            ast_files.add(key[0])

    rust_only_targets: dict[tuple[str, str], set[str]] = defaultdict(set)
    rust_only_categories: dict[tuple[str, str], set[str]] = defaultdict(set)
    rust_only_hashes: dict[tuple[str, str], set[str]] = defaultdict(set)
    for entry in method_audit.get("rust_only", []):
        for target in entry.get("rust", []):
            key = target_record(target)
            if not key[1].startswith(("fn:", "impl:")):
                continue
            rust_only_targets[key].add(entry["id"])
            rust_only_categories[key].add(entry["category"])
            rust_only_hashes[key].add(target["ast_sha256"])
            ast_files.add(key[0])

    exception_rows = manifest.get("rust_exception", [])
    exceptions = {target_record(row): row for row in exception_rows}
    if len(exceptions) != len(exception_rows):
        errors.append("duplicate Rust reachability exception")
    for row in exception_rows:
        ast_files.add(row["file"])
        for relation in ("replacement", "via"):
            value = row.get(relation)
            if value:
                ast_files.add(value["file"])
    rust_only_exception_rows = manifest.get("rust_only_exception", [])
    for row in rust_only_exception_rows:
        ast_files.add(row["file"])
        replacement = row.get("replacement")
        if replacement:
            ast_files.add(replacement["file"])

    asts = rust_asts(ast_files, production_only=True)
    for row in root_rows:
        key = target_record(row)
        evidence = asts.get(key)
        if evidence is None:
            errors.append(f"missing Rust root AST {key[0]}::{key[1]}")
        elif digest(evidence.ast) != row.get("ast_sha256"):
            errors.append(f"Rust root AST changed: {key[0]}::{key[1]}")
        if not row.get("reason"):
            errors.append(f"Rust root {row.get('symbol')!r} needs a reason")
    if registration:
        key = target_record(registration)
        evidence = asts.get(key)
        if evidence is None:
            errors.append(f"missing callback registration AST {key[0]}::{key[1]}")
        elif digest(evidence.ast) != registration.get("ast_sha256"):
            errors.append("native callback registration changed")

    build_native_binary()
    graph = rust_binary_graph(NATIVE_BINARY)
    unknown_rust_roots = sorted(set(rust_roots) - set(graph))
    if unknown_rust_roots:
        errors.append(f"unknown linked Rust production roots: {unknown_rust_roots}")
    rust_reached = transitive_closure(graph, rust_roots)
    reachable_targets = {
        target for target in semantic_targets if target_symbols(target, rust_reached)
    }
    missing_targets = set(semantic_targets) - reachable_targets

    if set(exceptions) != missing_targets:
        errors.append(
            "Rust reachability classifications do not match compiler closure; "
            f"unclassified={sorted(missing_targets - set(exceptions))}, "
            f"stale={sorted(set(exceptions) - missing_targets)}"
        )
    allowed_categories = {
        "compiler-indirect",
        "oracle-fixture",
        "retail-dead",
        "typed-boundary",
    }
    rust_only_by_id = {
        row.get("id"): row for row in method_audit.get("rust_only", [])
    }
    for key, row in exceptions.items():
        if key not in semantic_targets:
            errors.append(f"Rust exception is not a semantic target: {key}")
            continue
        evidence = asts.get(key)
        if evidence is None:
            errors.append(f"missing exception AST {key[0]}::{key[1]}")
        elif digest(evidence.ast) != row.get("ast_sha256"):
            errors.append(f"Rust exception AST changed: {key[0]}::{key[1]}")
        if target_hashes[key] != {row.get("ast_sha256")}:
            errors.append(f"Rust exception hash disagrees with body audit: {key}")
        category = row.get("category")
        if category not in allowed_categories:
            errors.append(f"invalid Rust exception category {category!r} for {key}")
        if not row.get("reason"):
            errors.append(f"Rust exception {key} needs a reason")
        bodies = set(row.get("java_bodies", []))
        if bodies != semantic_targets[key]:
            errors.append(
                f"Rust exception {key} Java-body set changed: "
                f"expected {sorted(semantic_targets[key])}, found {sorted(bodies)}"
            )
        if category == "retail-dead" and not bodies <= java_dead:
            errors.append(f"Rust retail-dead target {key} cites non-dead Java bodies")
        if category in {"typed-boundary", "compiler-indirect"}:
            relation_name = "replacement" if category == "typed-boundary" else "via"
            relation = row.get(relation_name)
            if not relation:
                errors.append(f"Rust {category} target {key} needs {relation_name}")
            else:
                relation_key = target_record(relation)
                if not target_symbols(relation_key, rust_reached):
                    errors.append(
                        f"Rust {category} witness is not production reachable: {relation_key}"
                    )
        if category == "oracle-fixture":
            fixture = rust_only_by_id.get(row.get("rust_only_id"))
            fixture_targets = {
                target_record(target) for target in fixture.get("rust", [])
            } if fixture else set()
            if not fixture or fixture.get("category") != "oracle-fixture" or key not in fixture_targets:
                errors.append(f"Rust oracle fixture {key} lacks its rust_only audit")

    oracle_categories = {"oracle-fixture", "oracle-infrastructure"}
    oracle_only_targets = {
        key
        for key, categories in rust_only_categories.items()
        if categories <= oracle_categories
    }
    reachable_rust_only_targets = {
        target for target in rust_only_targets if target_symbols(target, rust_reached)
    }
    leaked_oracle_targets = oracle_only_targets & reachable_rust_only_targets
    if leaked_oracle_targets:
        errors.append(
            "oracle-only Rust targets leaked into production closure: "
            f"{sorted(leaked_oracle_targets)}"
        )

    production_rust_only_targets = set(rust_only_targets) - oracle_only_targets
    missing_rust_only_targets = production_rust_only_targets - reachable_rust_only_targets
    rust_only_exceptions = {
        target_record(row): row for row in rust_only_exception_rows
    }
    if len(rust_only_exceptions) != len(rust_only_exception_rows):
        errors.append("duplicate Rust-only reachability exception")
    if set(rust_only_exceptions) != missing_rust_only_targets:
        errors.append(
            "Rust-only reachability classifications do not match compiler closure; "
            f"unclassified={sorted(missing_rust_only_targets - set(rust_only_exceptions))}, "
            f"stale={sorted(set(rust_only_exceptions) - missing_rust_only_targets)}"
        )
    allowed_rust_only_exception_categories = {
        "diagnostic-member",
        "fixture-member",
        "replacement-boundary",
    }
    for key, row in rust_only_exceptions.items():
        if key not in rust_only_targets:
            errors.append(f"Rust-only exception is not an audited target: {key}")
            continue
        evidence = asts.get(key)
        if evidence is None:
            errors.append(f"missing Rust-only exception AST {key[0]}::{key[1]}")
        elif digest(evidence.ast) != row.get("ast_sha256"):
            errors.append(f"Rust-only exception AST changed: {key[0]}::{key[1]}")
        if rust_only_hashes[key] != {row.get("ast_sha256")}:
            errors.append(f"Rust-only exception hash disagrees with body audit: {key}")
        if row.get("rust_only_ids", []) != sorted(rust_only_targets[key]):
            errors.append(
                f"Rust-only exception {key} owner set changed: expected "
                f"{sorted(rust_only_targets[key])}, found {row.get('rust_only_ids', [])}"
            )
        category = row.get("category")
        if category not in allowed_rust_only_exception_categories:
            errors.append(f"invalid Rust-only exception category {category!r} for {key}")
        if not row.get("reason"):
            errors.append(f"Rust-only exception {key} needs a reason")
        if category == "replacement-boundary":
            replacement = row.get("replacement")
            if not replacement:
                errors.append(f"Rust-only replacement boundary {key} needs replacement")
            else:
                replacement_key = target_record(replacement)
                if not target_symbols(replacement_key, rust_reached):
                    errors.append(
                        "Rust-only replacement witness is not production reachable: "
                        f"{replacement_key}"
                    )

    if len(semantic_targets) != manifest.get("rust_semantic_callable_target_count"):
        errors.append(
            "Rust semantic callable target inventory changed: "
            f"expected {manifest.get('rust_semantic_callable_target_count')}, "
            f"found {len(semantic_targets)}"
        )
    if len(reachable_targets) != manifest.get("rust_compiler_reachable_target_count"):
        errors.append(
            "Rust compiler-reachable target count changed: "
            f"expected {manifest.get('rust_compiler_reachable_target_count')}, "
            f"found {len(reachable_targets)}"
        )
    if len(exceptions) != manifest.get("rust_reviewed_exception_count"):
        errors.append(
            f"Rust exception ratchet says {manifest.get('rust_reviewed_exception_count')}, "
            f"manifest has {len(exceptions)}"
        )
    if len(rust_only_targets) != manifest.get("rust_only_callable_target_count"):
        errors.append(
            "Rust-only callable target inventory changed: "
            f"expected {manifest.get('rust_only_callable_target_count')}, "
            f"found {len(rust_only_targets)}"
        )
    if len(reachable_rust_only_targets) != manifest.get(
        "rust_only_compiler_reachable_target_count"
    ):
        errors.append(
            "Rust-only compiler-reachable target count changed: "
            f"expected {manifest.get('rust_only_compiler_reachable_target_count')}, "
            f"found {len(reachable_rust_only_targets)}"
        )
    if len(oracle_only_targets) != manifest.get("rust_only_oracle_target_count"):
        errors.append(
            "Rust-only oracle target count changed: "
            f"expected {manifest.get('rust_only_oracle_target_count')}, "
            f"found {len(oracle_only_targets)}"
        )
    if len(rust_only_exceptions) != manifest.get(
        "rust_only_reviewed_exception_count"
    ):
        errors.append(
            "Rust-only exception ratchet says "
            f"{manifest.get('rust_only_reviewed_exception_count')}, manifest has "
            f"{len(rust_only_exceptions)}"
        )

    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(
        "Java production-root closure: "
        f"{len(java_reached)}/{len(java_methods)} conservatively reachable; "
        f"{len(definitely_unreached)} definitely unreachable; "
        f"{len(java_dead)} total manually proven retail-dead"
    )
    print(
        "Rust production-root closure: "
        f"{len(reachable_targets)}/{len(semantic_targets)} semantic callable targets "
        f"compiler-reachable; {len(exceptions)} explicitly classified"
    )
    print(
        "Rust-only production-root closure: "
        f"{len(reachable_rust_only_targets)}/{len(rust_only_targets)} callable targets "
        f"compiler-reachable; {len(oracle_only_targets)} oracle-only and "
        f"{len(rust_only_exceptions)} explicitly classified"
    )
    return 0


def main() -> int:
    for command in ("objdump", "readelf"):
        if shutil.which(command) is None:
            print(f"required reachability tool is missing: {command}", file=sys.stderr)
            return 1
    try:
        return validate()
    except BinaryReadError as error:
        print(f"binary reader floor not met: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())

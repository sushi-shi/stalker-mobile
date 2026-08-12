#!/usr/bin/env python3
"""Report how game builds vary, in readable form.

Everything else in the repository is set-partition oriented: the variant ledgers
record that N builds share a method body, and lock the membership as
``archives_sha256`` -- a hash over sorted archive names. That locks the claim but
cannot be read back, so no reader can see *which* builds share a shape.

This reporter closes that gap. It answers three questions the catalogs can
already support but no tool exposes:

``--pair A B``
    What differs between two specific builds, by name rather than by count.

``--axis language|device|lineage``
    What varies along one axis when the others are held fixed.

``--expand-shapes LEDGER``
    Which archives are in each reviewed shape group, recomputed from the catalog
    and verified against the ledger's ``archives_sha256``. A mismatch is an
    error, so this doubles as an independent check on the ledgers.

The corpus has no chronology -- every JAD declares MIDlet-Version 1.1.0 and
``java/reconstruction/builds.toml`` records that no trustworthy build dates survive.
Nothing here implies one build came before another; "differs" is symmetric.
"""

from __future__ import annotations

import argparse
import hashlib
import sqlite3
import sys
import tomllib
from collections import defaultdict
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
SYMBOLS_DB = ROOT / "_reference/java-symbols.sqlite3"
RESOURCES_DB = ROOT / "_reference/resources.sqlite3"
MANIFEST = ROOT / "java/reconstruction/builds.toml"
SYMBOLS = ROOT / "java/reconstruction/symbols.toml"


def connect(database: Path) -> sqlite3.Connection:
    if not database.exists():
        raise SystemExit(
            f"missing catalog {database}; run `just classify`, `just catalog` "
            f"and `just java-symbols` first"
        )
    return sqlite3.connect(f"file:{database}?mode=ro", uri=True)


def archive_set_sha256(archives: list[str]) -> str:
    """Membership digest, byte-identical to the two ledger validators."""
    payload = "".join(f"{archive}\n" for archive in sorted(archives))
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def load_manifest(path: Path) -> dict:
    with path.open("rb") as stream:
        return tomllib.load(stream)


def load_semantic_names(path: Path) -> dict[tuple[str, str], str]:
    """(archive, internal_name) -> reviewed class name, where one exists.

    `symbols.toml` only covers the eight representative archives, so most builds
    resolve to nothing. Unresolved names are printed raw rather than guessed.
    """
    if not path.exists():
        return {}
    with path.open("rb") as stream:
        symbols = tomllib.load(stream)
    names: dict[tuple[str, str], str] = {}
    for entry in symbols.get("classes", []):
        for occurrence in entry.get("occurrences", []):
            names[(occurrence["archive"], occurrence["obfuscated_name"])] = entry[
                "semantic_name"
            ]
    return names


def build_axes(manifest: dict) -> dict[str, dict[str, str]]:
    """Return archive -> {lineage, language, device} from the reviewed manifest."""
    return {
        build["archive"]: {
            "lineage": build["lineage"],
            "language": build["language"],
            "device": build["device"],
        }
        for build in manifest["builds"]
    }


# --- code -------------------------------------------------------------------


def load_classes(connection: sqlite3.Connection, archive: str) -> dict[str, dict]:
    rows = connection.execute(
        """SELECT c.internal_name, c.sha256, c.shape_sha256, c.super_name,
                  c.field_count, c.method_count
           FROM classes c JOIN builds b ON b.id=c.build_id
           WHERE b.archive=?""",
        (archive,),
    ).fetchall()
    if not rows:
        raise SystemExit(f"unknown archive {archive!r} in {SYMBOLS_DB.name}")
    return {
        name: {
            "exact": exact,
            "shape": shape,
            "super": super_name,
            "fields": field_count,
            "methods": method_count,
        }
        for name, exact, shape, super_name, field_count, method_count in rows
    }


def match_classes(
    left: dict[str, dict], right: dict[str, dict]
) -> tuple[list[tuple[str, str]], list[str], list[str]]:
    """Pair classes across two builds, tolerating renamed obfuscation letters.

    Obfuscators assign single letters independently per build, so the same class
    can be `i` in one archive and `j` in another -- this really happens between
    the Russian and Czech N70 builds. Matching on the internal name alone would
    report those as changed on both sides. Shape identity is tried first, then
    the name, then structural shape, and only the leftovers are added/removed.
    """
    pairs: list[tuple[str, str]] = []
    unmatched_left = set(left)
    unmatched_right = set(right)

    def index(names: set[str], source: dict[str, dict], key) -> dict:
        buckets: dict = defaultdict(list)
        for name in names:
            buckets[key(source[name])].append(name)
        return buckets

    # 1. identical body shape, unambiguous on both sides
    for keyfn in (
        lambda entry: entry["shape"],
        lambda entry: (entry["super"], entry["fields"], entry["methods"]),
    ):
        left_index = index(unmatched_left, left, keyfn)
        right_index = index(unmatched_right, right, keyfn)
        for value, left_names in sorted(left_index.items(), key=lambda kv: str(kv[0])):
            right_names = right_index.get(value, [])
            if len(left_names) == 1 and len(right_names) == 1:
                pairs.append((left_names[0], right_names[0]))
                unmatched_left.discard(left_names[0])
                unmatched_right.discard(right_names[0])
        # 2. between the two structural passes, take any surviving name match
        for name in sorted(unmatched_left & unmatched_right):
            pairs.append((name, name))
            unmatched_left.discard(name)
            unmatched_right.discard(name)

    return sorted(pairs), sorted(unmatched_left), sorted(unmatched_right)


def load_methods(
    connection: sqlite3.Connection, archive: str, internal_name: str
) -> dict[tuple[str, str], list[str]]:
    """Signature -> shape hashes, in ordinal order.

    Keyed by (obfuscated_name, descriptor) rather than ordinal because a build
    may add or drop a method, which shifts every later ordinal.
    """
    rows = connection.execute(
        """SELECT m.obfuscated_name, m.descriptor, m.shape_sha256
           FROM methods m
           JOIN classes c ON c.id=m.class_id
           JOIN builds b ON b.id=c.build_id
           WHERE b.archive=? AND c.internal_name=?
           ORDER BY m.ordinal""",
        (archive, internal_name),
    ).fetchall()
    result: dict[tuple[str, str], list[str]] = defaultdict(list)
    for name, descriptor, shape in rows:
        result[(name, descriptor)].append(shape)
    return dict(result)


# --- resources --------------------------------------------------------------


def load_resources(connection: sqlite3.Connection, archive: str) -> dict[str, str]:
    rows = connection.execute(
        """SELECT o.path, r.sha256
           FROM occurrences o
           JOIN builds b ON b.id=o.build_id
           JOIN resources r ON r.id=o.resource_id
           WHERE b.archive=?""",
        (archive,),
    ).fetchall()
    if not rows:
        raise SystemExit(f"unknown archive {archive!r} in {RESOURCES_DB.name}")
    return dict(rows)


# --- modes ------------------------------------------------------------------


def report_pair(first: str, second: str, show_methods: bool) -> int:
    manifest = load_manifest(MANIFEST)
    axes = build_axes(manifest)
    for archive in (first, second):
        if archive not in axes:
            raise SystemExit(f"{archive!r} is not listed in {MANIFEST.name}")

    names = load_semantic_names(SYMBOLS)

    def label(left_name: str | None, right_name: str | None) -> str:
        semantic = None
        if left_name is not None:
            semantic = names.get((first, left_name))
        if semantic is None and right_name is not None:
            semantic = names.get((second, right_name))
        shown = left_name if left_name is not None else right_name
        return f"{shown}\t{semantic or '-'}"

    print(f"# {first}  vs  {second}")
    for key in ("lineage", "language", "device"):
        left, right = axes[first][key], axes[second][key]
        marker = "same" if left == right else "DIFFERS"
        print(f"axis\t{key}\t{left}\t{right}\t{marker}")

    symbols = connect(SYMBOLS_DB)
    try:
        left_classes = load_classes(symbols, first)
        right_classes = load_classes(symbols, second)
        pairs, only_left, only_right = match_classes(left_classes, right_classes)

        changed = [
            (a, b) for a, b in pairs
            if left_classes[a]["shape"] != right_classes[b]["shape"]
        ]
        # Identical shape but a different class hash: same body, moved constant
        # pool or member ordering.
        repacked = [
            (a, b) for a, b in pairs
            if left_classes[a]["shape"] == right_classes[b]["shape"]
            and left_classes[a]["exact"] != right_classes[b]["exact"]
        ]
        renamed = [(a, b) for a, b in pairs if a != b]
        print(
            f"classes\tmatched={len(pairs)}\tchanged={len(changed)}\t"
            f"repacked={len(repacked)}\trenamed={len(renamed)}\t"
            f"only_first={len(only_left)}\tonly_second={len(only_right)}"
        )
        for a, b in renamed:
            print(f"class-renamed\t{label(a, b)}\t{a} -> {b}")
        for a, b in changed:
            print(f"class-changed\t{label(a, b)}")
        for name in only_left:
            print(f"class-only-first\t{label(name, None)}")
        for name in only_right:
            print(f"class-only-second\t{label(None, name)}")

        if show_methods:
            for a, b in changed:
                left_methods = load_methods(symbols, first, a)
                right_methods = load_methods(symbols, second, b)
                for signature in sorted(set(left_methods) | set(right_methods)):
                    raw, descriptor = signature
                    left_shapes = left_methods.get(signature)
                    right_shapes = right_methods.get(signature)
                    if left_shapes == right_shapes:
                        continue
                    if left_shapes is None:
                        state = "only-second"
                    elif right_shapes is None:
                        state = "only-first"
                    else:
                        state = "changed"
                    print(f"method-{state}\t{label(a, b)}\t{raw}\t{descriptor}")
    finally:
        symbols.close()

    resources = connect(RESOURCES_DB)
    try:
        left_resources = load_resources(resources, first)
        right_resources = load_resources(resources, second)
        shared_paths = sorted(set(left_resources) & set(right_resources))
        differing = [p for p in shared_paths if left_resources[p] != right_resources[p]]
        print(
            f"resources\tshared={len(shared_paths)}\tdiffering={len(differing)}\t"
            f"only_first={len(set(left_resources) - set(right_resources))}\t"
            f"only_second={len(set(right_resources) - set(left_resources))}"
        )
        for path in differing:
            print(f"resource-differs\t{path}")
        for path in sorted(set(left_resources) - set(right_resources)):
            print(f"resource-only-first\t{path}")
        for path in sorted(set(right_resources) - set(left_resources)):
            print(f"resource-only-second\t{path}")
    finally:
        resources.close()
    return 0


def report_axis(axis: str) -> int:
    """Summarise variation along one axis with the other two held fixed."""
    manifest = load_manifest(MANIFEST)
    axes = build_axes(manifest)
    others = [key for key in ("lineage", "language", "device") if key != axis]

    symbols = connect(SYMBOLS_DB)
    resources = connect(RESOURCES_DB)
    try:
        classes = {a: load_classes(symbols, a) for a in axes}
        assets = {a: load_resources(resources, a) for a in axes}
    finally:
        symbols.close()
        resources.close()

    names = load_semantic_names(SYMBOLS)

    groups: dict[tuple[str, ...], list[str]] = defaultdict(list)
    for archive, values in axes.items():
        groups[tuple(values[key] for key in others)].append(archive)

    print(f"# variation along the {axis} axis, holding {' and '.join(others)} fixed")
    print("group\tfirst\tsecond\tclasses_changed\tresources_differing\tresource_paths")
    resource_paths: dict[str, int] = defaultdict(int)
    class_names: dict[str, int] = defaultdict(int)
    comparisons = 0
    for key, archives in sorted(groups.items()):
        if len(archives) < 2:
            continue
        for index, first in enumerate(sorted(archives)):
            for second in sorted(archives)[index + 1 :]:
                if axes[first][axis] == axes[second][axis]:
                    continue
                comparisons += 1
                pairs, _only_left, _only_right = match_classes(
                    classes[first], classes[second]
                )
                changed = sorted(
                    (a, b)
                    for a, b in pairs
                    if classes[first][a]["shape"] != classes[second][b]["shape"]
                )
                # Obfuscated letters are not comparable between builds, so the
                # rollup is keyed by reviewed name when one of the two archives
                # has one, and lumped together otherwise.
                for a, b in changed:
                    semantic = names.get((first, a)) or names.get((second, b))
                    class_names[semantic or "<unnamed>"] += 1
                shared_paths = set(assets[first]) & set(assets[second])
                differing = sorted(
                    p for p in shared_paths if assets[first][p] != assets[second][p]
                )
                for path in differing:
                    resource_paths[path] += 1
                group_label = "/".join(key)
                print(
                    f"{group_label}\t{first}\t{second}\t{len(changed)}\t{len(differing)}\t"
                    + ",".join(differing)
                )

    print(f"# {comparisons} comparisons")
    print("rollup-resource-path\tpairs_affected")
    for path, count in sorted(resource_paths.items(), key=lambda kv: (-kv[1], kv[0])):
        print(f"{path}\t{count}")
    print("rollup-class\tpairs_affected")
    for name, count in sorted(class_names.items(), key=lambda kv: (-kv[1], kv[0])):
        print(f"{name}\t{count}")
    return 0


def expand_shapes(ledger_path: Path) -> int:
    """Print the archive names behind each reviewed shape group.

    The ledger stores membership only as a digest, so the names are recomputed
    from the catalog and checked against it. A mismatch means the ledger and the
    catalog disagree and is reported as an error.
    """
    with ledger_path.open("rb") as stream:
        ledger = tomllib.load(stream)
    owner = ledger["owner"]
    internal_name = owner["internal_name"]
    # Signature ledgers carry a single `lineage`; ordinal ledgers carry a
    # `lineages` list. That is the only discriminator between the two dialects.
    lineages = owner.get("lineages") or [owner["lineage"]]
    signature_keyed = "lineage" in owner

    connection = connect(SYMBOLS_DB)
    try:
        placeholders = ",".join("?" for _ in lineages)
        rows = connection.execute(
            f"""SELECT b.archive, m.ordinal, m.obfuscated_name, m.descriptor,
                       m.shape_sha256
                FROM methods m
                JOIN classes c ON c.id=m.class_id
                JOIN builds b ON b.id=c.build_id
                WHERE c.internal_name=? AND b.lineage IN ({placeholders})
                ORDER BY b.archive, m.ordinal""",
            (internal_name, *lineages),
        ).fetchall()
    finally:
        connection.close()

    by_key: dict[object, dict[str, list[str]]] = defaultdict(lambda: defaultdict(list))
    for archive, ordinal, raw_name, descriptor, shape in rows:
        key = (raw_name, descriptor) if signature_keyed else ordinal
        by_key[key][shape].append(archive)

    print(f"# {ledger_path.name} — {owner['id']} ({internal_name}) over {', '.join(lineages)}")
    failures = 0
    printed = 0
    presence_printed = 0
    for method in ledger.get("methods", []):
        key = (
            (method["obfuscated_name"], method["descriptor"])
            if signature_keyed
            else method["ordinal"]
        )
        label = method.get("semantic_name") or method.get("obfuscated_name", key)
        actual = by_key.get(key, {})

        # A method entry may also carry its own digest over the archives that
        # declare the method at all, which is a different set from any one
        # shape's membership. Verify it too, or an optional-method ledger would
        # report success while its presence claim went unchecked.
        declared_presence = method.get("archives_sha256")
        if declared_presence is not None:
            present = sorted({a for archives in actual.values() for a in archives})
            status = (
                "ok" if archive_set_sha256(present) == declared_presence else "MISMATCH"
            )
            if status != "ok":
                failures += 1
            presence_printed += 1
            print(
                f"{label}\tpresent-in\t{method.get('presence', '?')}\t-\t"
                f"{len(present)}\t{status}\t" + ", ".join(present)
            )

        for shape in method.get("shapes", []):
            digest = shape["shape_sha256"]
            archives = sorted(actual.get(digest, []))
            recomputed = archive_set_sha256(archives)
            declared = shape.get("archives_sha256")
            status = "ok" if recomputed == declared else "MISMATCH"
            if status != "ok":
                failures += 1
            printed += 1
            policy = shape.get("policy", "?")
            classification = shape.get("classification", "?")
            print(
                f"{label}\t{shape['shape_sha256'][:12]}\t{classification}\t{policy}\t"
                f"{len(archives)}\t{status}\t" + ", ".join(archives)
            )

    summary = (
        f"# expanded {printed} shape groups and {presence_printed} presence sets, "
        f"{failures} membership mismatches"
    )
    if not printed and not presence_printed:
        # Not a failure to find anything: these ledgers assert the class is
        # exact-common at every ordinal, so there is no per-shape membership to
        # expand. Say so, rather than printing a bare zero that reads as a bug.
        if signature_keyed:
            common = len(owner.get("common_exact_signatures", []))
            unit = "signatures"
        else:
            common = len(owner.get("common_exact_ordinals", []))
            unit = "ordinals"
        summary += (
            f" (no varying methods: all {common} {unit} are exact-common "
            f"across {owner.get('expected_builds', '?')} builds)"
        )
    print(summary)
    if failures:
        print(
            f"error: {failures} membership claims disagree with the catalog",
            file=sys.stderr,
        )
        return 1
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--pair", nargs=2, metavar=("A", "B"), help="compare two archives by name"
    )
    mode.add_argument(
        "--axis",
        choices=("language", "device", "lineage"),
        help="summarise variation along one axis",
    )
    mode.add_argument(
        "--expand-shapes",
        type=Path,
        metavar="LEDGER",
        help="print archive names behind each shape group in a variant ledger",
    )
    parser.add_argument(
        "--methods",
        action="store_true",
        help="with --pair, also name the differing methods of changed classes",
    )
    arguments = parser.parse_args()

    if arguments.pair:
        return report_pair(arguments.pair[0], arguments.pair[1], arguments.methods)
    if arguments.axis:
        return report_axis(arguments.axis)
    return expand_shapes(arguments.expand_shapes)


if __name__ == "__main__":
    raise SystemExit(main())

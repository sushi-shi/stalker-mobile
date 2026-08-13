#!/usr/bin/env python3
"""Compare the numeric opcode shape of every recovered method with the original.

The canonical tree is a *reconstruction*. It is written by hand from decompiler
output, so it can type-check, compile, pass every naming and literal gate, and
still compute something different from the bytecode it claims to describe.

The failure that motivated this tool: all five `Camera.setPerspective` call
sites read

    setPerspective(50.0f, MainMenuScreen.logicalWidth / MainMenuScreen.logicalHeight, ...)

with two `int` fields. In Java source that is integer division, so the aspect
ratio is `176 / 208 == 0`, widened to `0.0f`. The original bytecode is
`i2f, i2f, fdiv` -- each extent is widened to float *independently* and the
division happens in float, giving 0.846f. JSR-184 rejects a non-positive aspect
ratio outright, so the reconstruction turned a working camera into a thrown
IllegalArgumentException. Nothing in the existing gates could see it.

What survives renaming, constant substitution, enum introduction, and local
naming -- but *not* a lost widening -- is the ordered sequence of arithmetic and
conversion opcodes. That sequence is what this tool compares.

Deliberately excluded, because the reconstruction is expected to change them:

  * loads/stores/constants  -- `static final` substitution rewrites these
  * branches                -- enum and control-flow repair rewrite these
  * field/method references -- renaming rewrites these
  * `new`/`checkcast`       -- typed wrappers rewrite these

Methods are matched by semantic name and arity via `mappings.tiny`. Ambiguous
matches (same name, same arity, several descriptors) are reported and skipped
rather than guessed -- unless a hand-reviewed pairing exists in
`numeric-shape-resolutions.toml`. A resolution names the canonical overload
carrying the original's arithmetic (for enum-introduction splits, the typed
body) and, where the split introduced a raw-typed delegating adapter, requires
that adapter to stay free of numeric opcodes: arithmetic appearing there would
be compared to nothing.

Two categories are **not** failures but must not grow silently, so both are
ratcheted in `java/reconstruction/mappings/m3g-n70/numeric-shape.toml`:

  * *ambiguous* -- skipped entirely, so their arithmetic is compared to nothing.
  * *reordered* -- the opcode **multiset** matches but the sequence does not.
    Usually a benign branch inversion, but a swapped `i2b`/`i2s` (narrowing to
    a byte what the original narrows to a short) is multiset-identical and is
    exactly the defect class this tool exists to catch. The gate cannot tell
    them apart, so each accepted entry is listed by name and a new one fails.

The ratchet is two-sided, like `_reference/parse-oracle/coverage.toml`: it fails
on an increase *and* on an unrecorded decrease.

Usage:
    python3 tools/java/validate_java_numeric_shape.py
    python3 tools/java/validate_java_numeric_shape.py --verbose
"""

from __future__ import annotations

import argparse
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
import zipfile
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - Python < 3.11
    import tomli as tomllib  # type: ignore[no-redef]

ROOT = Path(__file__).resolve().parents[2]
CANONICAL = ROOT / "java/reconstruction/mappings/m3g-n70"
ORIGINALS = ROOT / "_originals"

# Arithmetic, conversion, and comparison opcodes. These are exactly the
# instructions that decide *what number* comes out, and they are invariant under
# every transformation the reconstruction is allowed to make.
ARITHMETIC = {
    f"{prefix}{op}"
    for prefix in "ilfd"
    for op in ("add", "sub", "mul", "div", "rem", "neg")
}
BITWISE = {
    f"{prefix}{op}"
    for prefix in "il"
    for op in ("shl", "shr", "ushr", "and", "or", "xor")
}
CONVERSIONS = {
    "i2l", "i2f", "i2d", "l2i", "l2f", "l2d",
    "f2i", "f2l", "f2d", "d2i", "d2l", "d2f",
    "i2b", "i2c", "i2s",
}
COMPARISONS = {"lcmp", "fcmpl", "fcmpg", "dcmpl", "dcmpg"}

NUMERIC_OPCODES = ARITHMETIC | BITWISE | CONVERSIONS | COMPARISONS

# `x += k` compiles to `iinc`/`iinc_w` on modern javac, but the 2007 compiler
# that produced the originals emitted `iload; push k; iadd|isub; istore`. Both
# spellings mean the same arithmetic, so normalise `iinc` to the operation its
# constant implies -- a negative increment is a subtraction, and treating it as
# an addition reports a difference that is not one.
INSTRUCTION = re.compile(r"^\s*\d+:\s+(\S+)(?:\s+(.*))?$")
IINC = re.compile(r"^iinc(?:_w)?$")
IINC_OPERAND = re.compile(r"-?\d+\s*,\s*(-?\d+)")

# Widening a *constant* is a compiler choice, not a semantic one. The 2007
# compiler emitted `sipush 5000; i2f; fdiv` where modern javac folds the literal
# to `ldc 5000.0f`. Both compute the same number, so a widening that directly
# follows a constant push is dropped from both sides.
#
# This is deliberately narrow. The defect this tool exists to catch -- a lost
# widening of a *variable*, as in `getstatic y.c:I; i2f` for the camera aspect
# ratio -- follows a field or local load, never a constant, so it is untouched.
CONSTANT_PUSH = re.compile(
    r"^(?:bipush|sipush|ldc|ldc_w|ldc2_w|iconst_[m0-9]\w*|lconst_[01]"
    r"|fconst_[012]|dconst_[01])$"
)
CONSTANT_WIDENING = {"i2f", "i2d", "i2l", "l2f", "l2d", "f2d"}
DESCRIPTOR = re.compile(r"^\s*descriptor:\s*(\S+)")


def descriptor_arity(descriptor: str) -> int:
    """Counts parameters in a JVM method descriptor."""
    inner = descriptor[descriptor.index("(") + 1 : descriptor.rindex(")")]
    arity = 0
    index = 0
    while index < len(inner):
        char = inner[index]
        if char == "[":
            index += 1
            continue
        if char == "L":
            index = inner.index(";", index) + 1
        else:
            index += 1
        arity += 1
    return arity


@dataclass
class Method:
    name: str
    descriptor: str
    opcodes: list[str] = field(default_factory=list)

    @property
    def arity(self) -> int:
        return descriptor_arity(self.descriptor)

    @property
    def key(self) -> tuple[str, int]:
        return (self.name, self.arity)


def disassemble(class_file: Path, classpath: Path | None = None) -> list[Method]:
    """Extracts the numeric opcode sequence of every method in a class file."""
    command = ["javap", "-c", "-p", "-s"]
    if classpath is not None:
        command += ["-cp", str(classpath)]
    command.append(str(class_file))
    output = subprocess.run(
        command, capture_output=True, text=True, check=True
    ).stdout

    methods: list[Method] = []
    current: Method | None = None
    pending_signature: str | None = None
    previous_opcode: str | None = None
    in_code = False

    for line in output.splitlines():
        stripped = line.strip()

        # A member header. Methods have a parameter list; fields do not.
        # An instruction line can also end in `;` when its comment names a
        # descriptor returning an object type, e.g.
        #   45: invokevirtual #35  // Method ...append:(Ljava/lang/String;)Ljava/lang/StringBuffer;
        # so instruction lines must be excluded first or the method is silently
        # truncated at that point.
        if (
            INSTRUCTION.match(line) is None
            and stripped.endswith(";")
            and "(" in stripped
            and "descriptor:" not in stripped
        ):
            pending_signature = stripped
            current = None
            in_code = False
            continue

        match = DESCRIPTOR.match(line)
        if match is not None:
            if pending_signature is not None:
                descriptor = match.group(1)
                name = _method_name(pending_signature)
                current = Method(name=name, descriptor=descriptor)
                methods.append(current)
                pending_signature = None
            continue

        if stripped == "Code:":
            in_code = True
            previous_opcode = None
            continue

        if in_code and current is not None:
            instruction = INSTRUCTION.match(line)
            if instruction is not None:
                opcode = instruction.group(1)
                if IINC.match(opcode):
                    operand = IINC_OPERAND.search(instruction.group(2) or "")
                    increment = int(operand.group(1)) if operand else 1
                    current.opcodes.append("isub" if increment < 0 else "iadd")
                elif opcode in NUMERIC_OPCODES:
                    if not (
                        opcode in CONSTANT_WIDENING
                        and previous_opcode is not None
                        and CONSTANT_PUSH.match(previous_opcode)
                    ):
                        current.opcodes.append(opcode)
                previous_opcode = opcode

    return methods


def _method_name(signature: str) -> str:
    """Pulls the bare method name out of a javap member header line."""
    before_params = signature.split("(", 1)[0].strip()
    name = before_params.split()[-1]
    # Constructors print as the fully qualified class name.
    if "." in name:
        name = name.rsplit(".", 1)[-1]
    return name


def parse_mappings(path: Path) -> dict[str, dict[str, list[tuple[str, str]]]]:
    """Reads mappings.tiny into {obfuscated_class: {semantic: [(raw, desc)]}}."""
    classes: dict[str, dict[str, list[tuple[str, str]]]] = {}
    current: dict[str, list[tuple[str, str]]] | None = None
    for line in path.read_text().splitlines():
        if line.startswith("c\t"):
            _, obfuscated, semantic = line.split("\t")[:3]
            current = {}
            classes[obfuscated] = current
        elif line.startswith("\tm\t") and current is not None:
            _, _, descriptor, raw, semantic = line.split("\t")[:5]
            current.setdefault(semantic, []).append((raw, descriptor))
    return classes


def compile_canonical(destination: Path) -> None:
    """Compiles the canonical tree against the declaration-only API stubs."""
    stubs = ROOT / "java/api-stubs"
    sources = sorted(stubs.rglob("*.java")) + sorted(
        (ROOT / "java/src/main/java/defpackage").glob("*.java")
    )
    subprocess.run(
        ["javac", "--release", "8", "-nowarn", "-d", str(destination),
         *[str(source) for source in sources]],
        check=True, capture_output=True, text=True,
    )


RATCHET = (
    Path(__file__).resolve().parents[2]
    / "java" / "reconstruction" / "mappings" / "m3g-n70" / "numeric-shape.toml"
)
RESOLUTIONS = RATCHET.with_name("numeric-shape-resolutions.toml")


def load_ratchet() -> dict[str, list[str]]:
    if not RATCHET.exists():
        return {}
    return tomllib.loads(RATCHET.read_text())


def load_resolutions() -> dict[tuple[str, str], dict[str, str]]:
    """Reads reviewed overload pairings: (method, original desc) -> entry."""
    if not RESOLUTIONS.exists():
        return {}
    resolutions: dict[tuple[str, str], dict[str, str]] = {}
    for entry in tomllib.loads(RESOLUTIONS.read_text()).get("resolved", []):
        resolutions[(entry["method"], entry["original"])] = entry
    return resolutions


def check_ratchet(reordered: list[str], ambiguous: list[str], update: bool) -> bool:
    """Holds the accepted reordered/ambiguous sets. True if the gate failed."""
    lines = [
        "# Methods whose arithmetic this gate cannot fully compare.",
        "#",
        "# `reordered`: the opcode multiset matches the original but the",
        "# sequence does not -- usually a benign branch inversion, but a",
        "# swapped i2b/i2s is multiset-identical and is exactly the defect this",
        "# tool exists to catch. The gate cannot tell them apart, so each",
        "# accepted entry is named here and a new one fails.",
        "#",
        "# `ambiguous`: same semantic name and arity, several descriptors, so",
        "# the match is skipped and the arithmetic compared to nothing.",
        "#",
        "# Two-sided: an increase fails, and so does an unrecorded decrease.",
        "# Update with --update-ratchet, after reviewing each new entry against",
        "# the original bytecode.",
        "",
    ]
    if update:
        lines.append("reordered = [")
        lines += [f'    "{name}",' for name in reordered]
        lines.append("]")
        lines.append("")
        lines.append("ambiguous = [")
        lines += [f'    "{name}",' for name in ambiguous]
        lines.append("]")
        RATCHET.write_text("\n".join(lines) + "\n")
        print(f"\nrecorded ratchet: {len(reordered)} reordered, "
              f"{len(ambiguous)} ambiguous")
        return False

    recorded = load_ratchet()
    if not recorded:
        print(f"\n{RATCHET}: no ratchet recorded; run with --update-ratchet",
              file=sys.stderr)
        return True

    failed = False
    for label, seen in (("reordered", reordered), ("ambiguous", ambiguous)):
        accepted = recorded.get(label, [])
        added = sorted(set(seen) - set(accepted))
        removed = sorted(set(accepted) - set(seen))
        if added:
            failed = True
            print(f"\nnew {label} methods -- review each against the original "
                  "bytecode before recording:", file=sys.stderr)
            for name in added:
                print(f"  {name}", file=sys.stderr)
        if removed:
            failed = True
            print(f"\n{label} improved; rerun with --update-ratchet to record:",
                  file=sys.stderr)
            for name in removed:
                print(f"  {name}", file=sys.stderr)
    return failed


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--update-ratchet",
        action="store_true",
        help="record the reordered/ambiguous sets after reviewing them",
    )
    parser.add_argument("--verbose", action="store_true",
                        help="report matched and skipped methods, not just failures")
    arguments = parser.parse_args()

    for tool in ("javap", "javac"):
        if shutil.which(tool) is None:
            print(f"error: {tool} not found; run inside `nix develop`", file=sys.stderr)
            return 2

    classes_toml = tomllib.loads((CANONICAL / "classes.toml").read_text())
    archive = ORIGINALS / classes_toml["archive"]
    mappings = parse_mappings(CANONICAL / "mappings.tiny")
    resolutions = load_resolutions()

    failures: list[str] = []
    reordered: list[str] = []
    reordered_names: list[str] = []
    ambiguous: list[str] = []
    ambiguous_names: list[str] = []
    compared = 0
    compared_classes = 0

    with tempfile.TemporaryDirectory() as scratch:
        scratch_path = Path(scratch)
        canonical_classes = scratch_path / "classes"
        canonical_classes.mkdir(parents=True)
        original_classes = scratch_path / "original"
        original_classes.mkdir(parents=True)

        compile_canonical(canonical_classes)

        with zipfile.ZipFile(archive) as jar:
            for entry in jar.namelist():
                if entry.endswith(".class"):
                    (original_classes / entry).write_bytes(jar.read(entry))

        for record in classes_toml["classes"]:
            obfuscated = record["obfuscated_name"]
            semantic = record["semantic_name"]

            original_file = original_classes / f"{obfuscated}.class"
            canonical_file = canonical_classes / "defpackage" / f"{semantic}.class"
            if not original_file.exists() or not canonical_file.exists():
                failures.append(
                    f"{semantic}: missing class file "
                    f"(original={original_file.exists()}, canonical={canonical_file.exists()})"
                )
                continue

            original_methods = disassemble(original_file, original_classes)
            canonical_methods = disassemble(canonical_file, canonical_classes)
            compared_classes += 1

            by_raw: dict[tuple[str, str], Method] = {
                (method.name, method.descriptor): method for method in original_methods
            }
            canonical_by_key: dict[tuple[str, int], list[Method]] = {}
            for method in canonical_methods:
                canonical_by_key.setdefault(method.key, []).append(method)

            for semantic_name, entries in mappings.get(obfuscated, {}).items():
                for raw_name, raw_descriptor in entries:
                    original = by_raw.get((raw_name, raw_descriptor))
                    if original is None:
                        continue

                    candidates = canonical_by_key.get(
                        (semantic_name, descriptor_arity(raw_descriptor)), []
                    )
                    if len(candidates) == 1:
                        canonical = candidates[0]
                    else:
                        resolution = resolutions.get(
                            (f"{semantic}.{semantic_name}", raw_descriptor)
                        )
                        if resolution is None:
                            ambiguous.append(
                                f"{semantic}.{semantic_name}/"
                                f"{descriptor_arity(raw_descriptor)} "
                                f"-> {len(candidates)} candidates"
                            )
                            ambiguous_names.append(
                                f"{semantic}.{semantic_name}/"
                                f"{descriptor_arity(raw_descriptor)}"
                            )
                            continue

                        bodies = [
                            method for method in candidates
                            if method.descriptor == resolution["canonical"]
                        ]
                        if len(bodies) != 1:
                            failures.append(
                                f"{semantic}.{semantic_name}: resolution names "
                                f"canonical {resolution['canonical']} but "
                                f"{len(bodies)} overloads match it"
                            )
                            continue
                        canonical = bodies[0]

                        adapter_descriptor = resolution.get("adapter")
                        if adapter_descriptor is not None:
                            adapters = [
                                method for method in candidates
                                if method.descriptor == adapter_descriptor
                            ]
                            if len(adapters) != 1:
                                failures.append(
                                    f"{semantic}.{semantic_name}: resolution "
                                    f"names adapter {adapter_descriptor} but "
                                    f"{len(adapters)} overloads match it"
                                )
                                continue
                            if adapters[0].opcodes:
                                # The adapter is the half of the split this
                                # gate never compares to the original, so any
                                # arithmetic it grows would be invisible.
                                failures.append(
                                    f"{semantic}.{semantic_name}: the "
                                    f"delegating adapter {adapter_descriptor} "
                                    "must stay free of numeric opcodes but "
                                    "has: "
                                    + " ".join(adapters[0].opcodes)
                                )
                                continue
                    compared += 1
                    if canonical.opcodes == original.opcodes:
                        if arguments.verbose:
                            print(f"ok {semantic}.{semantic_name} "
                                  f"({len(original.opcodes)} numeric opcodes)")
                        continue

                    report = (
                        f"{semantic}.{semantic_name} "
                        f"(original {obfuscated}.{raw_name}{raw_descriptor}):\n"
                        f"    original : {' '.join(original.opcodes) or '(none)'}\n"
                        f"    canonical: {' '.join(canonical.opcodes) or '(none)'}"
                    )

                    original_counts = Counter(original.opcodes)
                    canonical_counts = Counter(canonical.opcodes)
                    if original_counts == canonical_counts:
                        # Same arithmetic, different order. Reordering an
                        # if/else chain or writing `b > a` instead of `a < b`
                        # produces this, and neither changes the result for
                        # non-NaN operands. Recorded, not failed.
                        reordered.append(report)
                        reordered_names.append(f"{semantic}.{semantic_name}")
                        continue

                    missing = original_counts - canonical_counts
                    extra = canonical_counts - original_counts
                    detail = []
                    if missing:
                        detail.append("missing " + " ".join(
                            f"{op}x{count}" for op, count in sorted(missing.items())))
                    if extra:
                        detail.append("extra " + " ".join(
                            f"{op}x{count}" for op, count in sorted(extra.items())))
                    failures.append(report + "\n    delta    : " + "; ".join(detail))

    if arguments.verbose and ambiguous:
        print(f"\nskipped {len(ambiguous)} ambiguous matches:")
        for entry in sorted(set(ambiguous)):
            print(f"  {entry}")

    print(
        f"\ncompared {compared} methods across {compared_classes} classes; "
        f"{len(set(ambiguous))} ambiguous, {len(reordered)} reordered, "
        f"{len(failures)} with different arithmetic"
    )

    if reordered:
        print(f"\nreordered (same arithmetic, different order -- review, not a failure):")
        for entry in reordered:
            print(f"  {entry}")

    if check_ratchet(sorted(set(reordered_names)), sorted(set(ambiguous_names)),
                     arguments.update_ratchet):
        return 1

    if failures:
        print("\nnumeric shape mismatches:", file=sys.stderr)
        for failure in failures:
            print(f"  {failure}", file=sys.stderr)
        return 1

    return 0


if __name__ == "__main__":
    raise SystemExit(main())

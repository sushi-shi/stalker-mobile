#!/usr/bin/env python3
"""Extract numeric literals with syntactic context from named Java sources.

The canonical tree names every declared field and method, but recovered method
bodies still carry raw serialized codes. This module is the shared scanner used
both by the literal coverage report and by the literal validator, so the two
always classify the same tokens.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path


NUMERIC = re.compile(
    r"(?<![\w.])(?:0[xX][0-9a-fA-F]+|\d+)(?![\w.])"
)
CASE_LABEL = re.compile(r"\bcase\s+(-?\d+)\s*:")
METHOD_DECLARATION = re.compile(
    r"^\s{4}(?:@\w+\s+)*(?:public|private|protected|static|final|abstract|synchronized|native|\s)*"
    r"[\w\[\]<>., ]+?\s+(\w+)\s*\([^;]*\)\s*(?:throws [\w., ]+)?\{"
)
FIELD_DECLARATION = re.compile(
    r"^\s{4}(?:public|private|protected|static|final|volatile|transient|\s)+"
    r"[\w\[\]<>., ]+\s+(\w+)\s*(?:=|;)"
)

# Literals whose meaning is structural rather than a recovered serialized code.
# They are counted separately and never require a ledger entry.
STRUCTURAL_VALUES = {"0", "-0", "1", "2", "-1"}


@dataclass(frozen=True)
class Literal:
    """One numeric literal token in a canonical source file."""

    source: str
    line: int
    column: int
    value: str
    role: str
    context: str
    member: str

    @property
    def key(self) -> str:
        return f"{self.source}:{self.member}:{self.role}:{self.value}"


def strip_noise(text: str) -> str:
    """Blank out comments and string/char literals, preserving offsets."""
    output = list(text)
    index = 0
    length = len(text)
    while index < length:
        character = text[index]
        if character == "/" and index + 1 < length and text[index + 1] == "/":
            while index < length and text[index] != "\n":
                output[index] = " "
                index += 1
        elif character == "/" and index + 1 < length and text[index + 1] == "*":
            while index < length and not (
                text[index] == "*" and index + 1 < length and text[index + 1] == "/"
            ):
                if text[index] != "\n":
                    output[index] = " "
                index += 1
            for offset in range(index, min(index + 2, length)):
                output[offset] = " "
            index += 2
        elif character in "\"'":
            quote = character
            output[index] = " "
            index += 1
            while index < length and text[index] != quote:
                if text[index] == "\\":
                    output[index] = " "
                    index += 1
                    if index < length:
                        output[index] = " "
                        index += 1
                    continue
                if text[index] != "\n":
                    output[index] = " "
                index += 1
            if index < length:
                output[index] = " "
                index += 1
        else:
            index += 1
    return "".join(output)


def classify(line: str, start: int, end: int) -> tuple[str, str]:
    """Return a (role, context) pair describing how a literal is used."""
    before = line[:start]
    after = line[end:]
    stripped = line.strip()

    if re.search(r"\bcase\s+$", before) or re.search(r"\bcase\s+-$", before):
        return "case-label", stripped
    if re.search(r"=\s*$", before) and re.search(r"^\s*;", after):
        return "field-initializer", stripped
    if re.search(r"[=!<>]=\s*\(?\s*(?:byte|short|int|long|char)?\s*\)?\s*-?$", before):
        return "comparison", stripped
    if re.search(r"[<>]\s*\(?\s*(?:byte|short|int|long|char)?\s*\)?\s*-?$", before):
        return "comparison", stripped
    if re.search(r"\(\s*(?:byte|short|long|float|double)\s*\)\s*-?$", before):
        return "narrowing-cast", stripped
    if re.search(r"\[\s*-?$", before) and re.search(r"^\s*\]", after):
        return "array-index", stripped
    if re.search(r"[,(]\s*-?$", before):
        return "call-argument", stripped
    if re.search(r"[-+*/%]\s*-?$", before):
        return "arithmetic", stripped
    if re.search(r"\{\s*-?$", before) or re.search(r",\s*-?$", before):
        return "array-element", stripped
    return "other", stripped


def scan_source(path: Path) -> list[Literal]:
    """Return every numeric literal in one canonical Java source."""
    original = path.read_text()
    text = strip_noise(original)
    literals: list[Literal] = []
    member = "<class>"
    brace_depth = 0
    for line_number, line in enumerate(text.splitlines(), 1):
        declaration = METHOD_DECLARATION.match(line)
        if declaration and brace_depth <= 1:
            member = declaration.group(1)
        elif brace_depth <= 1:
            field = FIELD_DECLARATION.match(line)
            if field:
                member = field.group(1)
        for match in NUMERIC.finditer(line):
            role, context = classify(line, match.start(), match.end())
            value = match.group(0)
            if role in {"case-label", "comparison", "narrowing-cast", "arithmetic"}:
                if line[: match.start()].rstrip().endswith("-"):
                    value = f"-{value}"
            literals.append(
                Literal(
                    source=path.name,
                    line=line_number,
                    column=match.start() + 1,
                    value=value,
                    role=role,
                    context=context[:160],
                    member=member,
                )
            )
        brace_depth += line.count("{") - line.count("}")
    return literals


def scan_tree(source_root: Path) -> list[Literal]:
    literals: list[Literal] = []
    for path in sorted(source_root.rglob("*.java")):
        literals.extend(scan_source(path))
    return literals

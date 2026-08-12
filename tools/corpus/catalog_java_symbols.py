#!/usr/bin/env python3
"""Catalog Java bytecode symbols and cross-build correspondence candidates.

The original class files are authoritative.  CFR output is deliberately not an
input: decompiler formatting and invented local names must never become symbol
identity.  This tool parses the class-file structures needed by this CLDC-era
corpus, records provenance, and computes several increasingly normalized hashes.
"""

from __future__ import annotations

import argparse
import csv
import hashlib
import io
import json
import re
import sqlite3
import struct
import zipfile
from collections import Counter
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Iterable

from catalog_resources import jar_payloads, lineage


ROOT = Path(__file__).resolve().parents[2]
RESOURCE_LITERAL = re.compile(
    r"(?:^/|[/\\])|(?:\.(?:png|bmp|m3g|z1|mbac|mtra|mid|midi|amr|mmf|wav)$)",
    re.IGNORECASE,
)
REFERENCE_ARCHIVES = {
    "m3g": "Stalker_en_nok6630.jar",
    "custom-general": "Stalker_en_motrazrv3x.jar",
    "custom-se": "Stalker_en_SerK300.jar",
    "custom-low": "Stalker_en_lgc1100.jar",
}


class ClassFormatError(ValueError):
    """A malformed or unsupported class file."""


class Reader:
    def __init__(self, data: bytes):
        self.data = memoryview(data)
        self.offset = 0

    def take(self, size: int) -> bytes:
        end = self.offset + size
        if size < 0 or end > len(self.data):
            raise ClassFormatError(
                f"truncated class data at offset {self.offset}: need {size} bytes"
            )
        value = self.data[self.offset:end].tobytes()
        self.offset = end
        return value

    def u1(self) -> int:
        return self.take(1)[0]

    def u2(self) -> int:
        return struct.unpack(">H", self.take(2))[0]

    def u4(self) -> int:
        return struct.unpack(">I", self.take(4))[0]


@dataclass
class Attribute:
    name: str
    data: bytes


@dataclass
class FieldSymbol:
    ordinal: int
    name: str
    descriptor: str
    access_flags: int
    constant: Any = None


@dataclass
class MethodSymbol:
    ordinal: int
    name: str
    descriptor: str
    access_flags: int
    max_stack: int | None = None
    max_locals: int | None = None
    code_size: int = 0
    code_sha256: str | None = None
    opcode_sha256: str | None = None
    shape_sha256: str | None = None
    opcode_count: int = 0
    strings: list[str] = field(default_factory=list)
    numbers: list[int | float] = field(default_factory=list)
    calls: list[str] = field(default_factory=list)
    field_refs: list[str] = field(default_factory=list)
    resources: list[str] = field(default_factory=list)


@dataclass
class ClassSymbol:
    path: str
    internal_name: str
    access_flags: int
    super_name: str | None
    interfaces: list[str]
    minor_version: int
    major_version: int
    sha256: str
    fields: list[FieldSymbol]
    methods: list[MethodSymbol]
    strings: list[str]
    resources: list[str]
    shape_sha256: str


@dataclass
class BuildSymbols:
    archive: str
    sha256: str
    size: int
    lineage: str
    classes: list[ClassSymbol]


def sha256(data: bytes | str) -> str:
    if isinstance(data, str):
        data = data.encode("utf-8")
    return hashlib.sha256(data).hexdigest()


class ConstantPool:
    def __init__(self, entries: list[Any]):
        self.entries = entries

    def get(self, index: int) -> Any:
        if index <= 0 or index >= len(self.entries) or self.entries[index] is None:
            raise ClassFormatError(f"invalid constant-pool index {index}")
        return self.entries[index]

    def utf8(self, index: int) -> str:
        entry = self.get(index)
        if entry[0] != "Utf8":
            raise ClassFormatError(f"constant {index} is not UTF-8")
        return entry[1]

    def class_name(self, index: int) -> str:
        entry = self.get(index)
        if entry[0] != "Class":
            raise ClassFormatError(f"constant {index} is not a class")
        return self.utf8(entry[1])

    def name_and_type(self, index: int) -> tuple[str, str]:
        entry = self.get(index)
        if entry[0] != "NameAndType":
            raise ClassFormatError(f"constant {index} is not a name-and-type")
        return self.utf8(entry[1]), self.utf8(entry[2])

    def member(self, index: int) -> tuple[str, str, str, str]:
        entry = self.get(index)
        if entry[0] not in {"Fieldref", "Methodref", "InterfaceMethodref"}:
            raise ClassFormatError(f"constant {index} is not a member reference")
        owner = self.class_name(entry[1])
        name, descriptor = self.name_and_type(entry[2])
        return entry[0], owner, name, descriptor

    def literal(self, index: int) -> Any:
        entry = self.get(index)
        if entry[0] == "String":
            return self.utf8(entry[1])
        if entry[0] in {"Integer", "Float", "Long", "Double"}:
            return entry[1]
        if entry[0] == "Class":
            return ("Class", self.class_name(index))
        return (entry[0],)


def parse_constant_pool(reader: Reader) -> ConstantPool:
    count = reader.u2()
    entries: list[Any] = [None] * count
    index = 1
    while index < count:
        tag = reader.u1()
        if tag == 1:
            raw = reader.take(reader.u2())
            entries[index] = ("Utf8", raw.decode("utf-8", errors="surrogateescape"))
        elif tag == 3:
            entries[index] = ("Integer", struct.unpack(">i", reader.take(4))[0])
        elif tag == 4:
            entries[index] = ("Float", struct.unpack(">f", reader.take(4))[0])
        elif tag == 5:
            entries[index] = ("Long", struct.unpack(">q", reader.take(8))[0])
            index += 1
        elif tag == 6:
            entries[index] = ("Double", struct.unpack(">d", reader.take(8))[0])
            index += 1
        elif tag == 7:
            entries[index] = ("Class", reader.u2())
        elif tag == 8:
            entries[index] = ("String", reader.u2())
        elif tag in {9, 10, 11}:
            kind = {9: "Fieldref", 10: "Methodref", 11: "InterfaceMethodref"}[tag]
            entries[index] = (kind, reader.u2(), reader.u2())
        elif tag == 12:
            entries[index] = ("NameAndType", reader.u2(), reader.u2())
        elif tag == 15:
            entries[index] = ("MethodHandle", reader.u1(), reader.u2())
        elif tag == 16:
            entries[index] = ("MethodType", reader.u2())
        elif tag in {17, 18}:
            entries[index] = (
                "Dynamic" if tag == 17 else "InvokeDynamic",
                reader.u2(),
                reader.u2(),
            )
        elif tag in {19, 20}:
            entries[index] = ("Module" if tag == 19 else "Package", reader.u2())
        else:
            raise ClassFormatError(f"unsupported constant-pool tag {tag}")
        index += 1
    return ConstantPool(entries)


def parse_attributes(reader: Reader, pool: ConstantPool) -> list[Attribute]:
    attributes = []
    for _ in range(reader.u2()):
        name = pool.utf8(reader.u2())
        attributes.append(Attribute(name, reader.take(reader.u4())))
    return attributes


def canonical_type(name: str) -> str:
    return name if "/" in name else "<game>"


def canonical_descriptor(descriptor: str) -> str:
    return re.sub(
        r"L([^;]+);",
        lambda match: f"L{canonical_type(match.group(1))};",
        descriptor,
    )


FIXED_OPERANDS = {
    16: 1,
    17: 2,
    18: 1,
    19: 2,
    20: 2,
    **{opcode: 1 for opcode in range(21, 26)},
    **{opcode: 1 for opcode in range(54, 59)},
    132: 2,
    **{opcode: 2 for opcode in range(153, 169)},
    169: 1,
    **{opcode: 2 for opcode in range(178, 185)},
    185: 4,
    186: 4,
    187: 2,
    188: 1,
    189: 2,
    192: 2,
    193: 2,
    197: 3,
    198: 2,
    199: 2,
    200: 4,
    201: 4,
}
CP_U1 = {18}
CP_U2 = set(range(178, 185)) | {19, 20, 185, 186, 187, 189, 192, 193, 197}


def instructions(code: bytes) -> Iterable[tuple[int, int, bytes]]:
    offset = 0
    while offset < len(code):
        start = offset
        opcode = code[offset]
        offset += 1
        if opcode == 170:  # tableswitch
            padding = (-offset) % 4
            offset += padding
            if offset + 12 > len(code):
                raise ClassFormatError(f"truncated tableswitch at bytecode offset {start}")
            low, high = struct.unpack(">ii", code[offset + 4 : offset + 12])
            count = high - low + 1
            if count < 0 or count > len(code):
                raise ClassFormatError(f"invalid tableswitch range at {start}")
            offset += 12 + count * 4
        elif opcode == 171:  # lookupswitch
            padding = (-offset) % 4
            offset += padding
            if offset + 8 > len(code):
                raise ClassFormatError(f"truncated lookupswitch at bytecode offset {start}")
            count = struct.unpack(">i", code[offset + 4 : offset + 8])[0]
            if count < 0 or count > len(code):
                raise ClassFormatError(f"invalid lookupswitch count at {start}")
            offset += 8 + count * 8
        elif opcode == 196:  # wide
            if offset >= len(code):
                raise ClassFormatError(f"truncated wide instruction at {start}")
            modified = code[offset]
            offset += 5 if modified == 132 else 3
        else:
            offset += FIXED_OPERANDS.get(opcode, 0)
        if offset > len(code):
            raise ClassFormatError(f"truncated opcode {opcode:#x} at {start}")
        yield start, opcode, code[start + 1 : offset]


def canonical_constant(pool: ConstantPool, index: int) -> str:
    entry = pool.get(index)
    kind = entry[0]
    if kind in {"Fieldref", "Methodref", "InterfaceMethodref"}:
        _, owner, name, descriptor = pool.member(index)
        canonical_owner = canonical_type(owner)
        canonical_name = name if canonical_owner != "<game>" else "<member>"
        return f"{kind}:{canonical_owner}.{canonical_name}:{canonical_descriptor(descriptor)}"
    if kind == "Class":
        return f"Class:{canonical_type(pool.class_name(index))}"
    if kind == "String":
        value = pool.literal(index)
        return "String:resource" if RESOURCE_LITERAL.search(value) else "String:text"
    if kind in {"Integer", "Float", "Long", "Double"}:
        return f"{kind}:{pool.literal(index)!r}"
    if kind in {"Dynamic", "InvokeDynamic"}:
        name, descriptor = pool.name_and_type(entry[2])
        return f"{kind}:{name}:{canonical_descriptor(descriptor)}"
    return kind


def signed_immediate(opcode: int, operand: bytes) -> int | None:
    if opcode == 16:
        return struct.unpack(">b", operand)[0]
    if opcode == 17:
        return struct.unpack(">h", operand)[0]
    if 2 <= opcode <= 8:
        return opcode - 3
    return None


def analyze_code(code: bytes, pool: ConstantPool, method: MethodSymbol) -> None:
    opcode_bytes = bytearray()
    shape: list[str] = []
    strings: set[str] = set()
    numbers: set[int | float] = set()
    calls: set[str] = set()
    field_refs: set[str] = set()
    resources: set[str] = set()
    count = 0

    for _, opcode, operand in instructions(code):
        count += 1
        opcode_bytes.append(opcode)
        token = f"{opcode:02x}"
        cp_index = None
        if opcode in CP_U1:
            cp_index = operand[0]
        elif opcode in CP_U2:
            cp_index = struct.unpack(">H", operand[:2])[0]
        if cp_index is not None:
            token += ":" + canonical_constant(pool, cp_index)
            entry = pool.get(cp_index)
            if entry[0] in {"Methodref", "InterfaceMethodref"}:
                _, owner, name, descriptor = pool.member(cp_index)
                calls.add(f"{owner}.{name}:{descriptor}")
            elif entry[0] == "Fieldref":
                _, owner, name, descriptor = pool.member(cp_index)
                field_refs.add(f"{owner}.{name}:{descriptor}")
            elif entry[0] == "String":
                value = pool.literal(cp_index)
                strings.add(value)
                if RESOURCE_LITERAL.search(value):
                    resources.add(value)
            elif entry[0] in {"Integer", "Float", "Long", "Double"}:
                numbers.add(pool.literal(cp_index))
        immediate = signed_immediate(opcode, operand)
        if immediate is not None:
            numbers.add(immediate)
            token += f":{immediate}"
        shape.append(token)

    method.code_size = len(code)
    method.code_sha256 = sha256(code)
    method.opcode_sha256 = sha256(bytes(opcode_bytes))
    method.shape_sha256 = sha256("\n".join(shape))
    method.opcode_count = count
    method.strings = sorted(strings)
    method.numbers = sorted(numbers, key=lambda value: (type(value).__name__, value))
    method.calls = sorted(calls)
    method.field_refs = sorted(field_refs)
    method.resources = sorted(resources)


def parse_code_attribute(data: bytes, pool: ConstantPool, method: MethodSymbol) -> None:
    reader = Reader(data)
    method.max_stack = reader.u2()
    method.max_locals = reader.u2()
    code = reader.take(reader.u4())
    analyze_code(code, pool, method)
    for _ in range(reader.u2()):
        reader.take(8)
    parse_attributes(reader, pool)
    if reader.offset != len(reader.data):
        raise ClassFormatError("trailing bytes in Code attribute")


def parse_member(reader: Reader, pool: ConstantPool, ordinal: int, method: bool):
    access_flags = reader.u2()
    name = pool.utf8(reader.u2())
    descriptor = pool.utf8(reader.u2())
    attributes = parse_attributes(reader, pool)
    if method:
        symbol = MethodSymbol(ordinal, name, descriptor, access_flags)
        code_attributes = [attribute for attribute in attributes if attribute.name == "Code"]
        if len(code_attributes) > 1:
            raise ClassFormatError(f"method {name}{descriptor} has multiple Code attributes")
        if code_attributes:
            parse_code_attribute(code_attributes[0].data, pool, symbol)
        return symbol

    constant = None
    for attribute in attributes:
        if attribute.name == "ConstantValue":
            attribute_reader = Reader(attribute.data)
            constant = pool.literal(attribute_reader.u2())
    return FieldSymbol(ordinal, name, descriptor, access_flags, constant)


def class_shape(
    super_name: str | None,
    interfaces: list[str],
    fields: list[FieldSymbol],
    methods: list[MethodSymbol],
) -> str:
    field_tokens = sorted(
        f"{canonical_descriptor(item.descriptor)}:{item.access_flags & 0x005F:04x}"
        for item in fields
    )
    method_tokens = sorted(
        ":".join(
            [
                item.name if item.name in {"<init>", "<clinit>"} else "<method>",
                canonical_descriptor(item.descriptor),
                f"{item.access_flags & 0x0D7F:04x}",
                item.shape_sha256 or "no-code",
            ]
        )
        for item in methods
    )
    shape = {
        "super": canonical_type(super_name) if super_name else None,
        "interfaces": sorted(canonical_type(name) for name in interfaces),
        "fields": field_tokens,
        "methods": method_tokens,
    }
    return sha256(json.dumps(shape, sort_keys=True, separators=(",", ":")))


def parse_class(path: str, data: bytes) -> ClassSymbol:
    reader = Reader(data)
    if reader.u4() != 0xCAFEBABE:
        raise ClassFormatError(f"{path}: invalid class magic")
    minor_version = reader.u2()
    major_version = reader.u2()
    pool = parse_constant_pool(reader)
    access_flags = reader.u2()
    internal_name = pool.class_name(reader.u2())
    super_index = reader.u2()
    super_name = pool.class_name(super_index) if super_index else None
    interfaces = [pool.class_name(reader.u2()) for _ in range(reader.u2())]
    fields = [parse_member(reader, pool, ordinal, False) for ordinal in range(reader.u2())]
    methods = [parse_member(reader, pool, ordinal, True) for ordinal in range(reader.u2())]
    parse_attributes(reader, pool)
    if reader.offset != len(data):
        raise ClassFormatError(f"{path}: {len(data) - reader.offset} trailing bytes")
    strings = sorted({value for method in methods for value in method.strings})
    resources = sorted({value for method in methods for value in method.resources})
    return ClassSymbol(
        path=path,
        internal_name=internal_name,
        access_flags=access_flags,
        super_name=super_name,
        interfaces=interfaces,
        minor_version=minor_version,
        major_version=major_version,
        sha256=sha256(data),
        fields=fields,
        methods=methods,
        strings=strings,
        resources=resources,
        shape_sha256=class_shape(super_name, interfaces, fields, methods),
    )


def load_builds() -> list[BuildSymbols]:
    builds = []
    for archive, payload in jar_payloads():
        with zipfile.ZipFile(io.BytesIO(payload)) as jar:
            paths = sorted(name for name in jar.namelist() if name.endswith(".class"))
            classes = [parse_class(path, jar.read(path)) for path in paths]
            has_m3g = any(name.lower().endswith(".m3g") for name in jar.namelist())
        builds.append(
            BuildSymbols(
                archive=archive,
                sha256=sha256(payload),
                size=len(payload),
                lineage=lineage(len(classes), has_m3g),
                classes=classes,
            )
        )
    return builds


SCHEMA = """
PRAGMA foreign_keys = ON;

CREATE TABLE builds (
    id INTEGER PRIMARY KEY,
    archive TEXT NOT NULL UNIQUE,
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    lineage TEXT NOT NULL,
    class_count INTEGER NOT NULL
);

CREATE TABLE classes (
    id INTEGER PRIMARY KEY,
    build_id INTEGER NOT NULL REFERENCES builds(id),
    path TEXT NOT NULL,
    internal_name TEXT NOT NULL,
    access_flags INTEGER NOT NULL,
    super_name TEXT,
    interfaces_json TEXT NOT NULL,
    minor_version INTEGER NOT NULL,
    major_version INTEGER NOT NULL,
    sha256 TEXT NOT NULL,
    shape_sha256 TEXT NOT NULL,
    field_count INTEGER NOT NULL,
    method_count INTEGER NOT NULL,
    strings_json TEXT NOT NULL,
    resources_json TEXT NOT NULL,
    UNIQUE(build_id, internal_name)
);

CREATE TABLE fields (
    id INTEGER PRIMARY KEY,
    class_id INTEGER NOT NULL REFERENCES classes(id),
    ordinal INTEGER NOT NULL,
    obfuscated_name TEXT NOT NULL,
    descriptor TEXT NOT NULL,
    canonical_descriptor TEXT NOT NULL,
    access_flags INTEGER NOT NULL,
    constant_json TEXT,
    UNIQUE(class_id, ordinal)
);

CREATE TABLE methods (
    id INTEGER PRIMARY KEY,
    class_id INTEGER NOT NULL REFERENCES classes(id),
    ordinal INTEGER NOT NULL,
    obfuscated_name TEXT NOT NULL,
    descriptor TEXT NOT NULL,
    canonical_descriptor TEXT NOT NULL,
    access_flags INTEGER NOT NULL,
    max_stack INTEGER,
    max_locals INTEGER,
    code_size INTEGER NOT NULL,
    opcode_count INTEGER NOT NULL,
    code_sha256 TEXT,
    opcode_sha256 TEXT,
    shape_sha256 TEXT,
    strings_json TEXT NOT NULL,
    numbers_json TEXT NOT NULL,
    calls_json TEXT NOT NULL,
    field_refs_json TEXT NOT NULL,
    resources_json TEXT NOT NULL,
    UNIQUE(class_id, ordinal)
);

CREATE TABLE class_matches (
    id INTEGER PRIMARY KEY,
    source_class_id INTEGER NOT NULL REFERENCES classes(id),
    target_class_id INTEGER NOT NULL REFERENCES classes(id),
    scope TEXT NOT NULL,
    score REAL NOT NULL,
    mutual_best INTEGER NOT NULL,
    exact_shape INTEGER NOT NULL,
    UNIQUE(source_class_id, target_class_id, scope)
);

CREATE INDEX classes_shape_idx ON classes(shape_sha256);
CREATE INDEX methods_shape_idx ON methods(shape_sha256, canonical_descriptor);
CREATE INDEX class_matches_source_idx ON class_matches(source_class_id, scope);

CREATE VIEW repeated_class_shapes AS
SELECT shape_sha256, COUNT(*) AS occurrences, COUNT(DISTINCT build_id) AS builds
FROM classes GROUP BY shape_sha256 HAVING COUNT(DISTINCT build_id) > 1;

CREATE VIEW repeated_method_shapes AS
SELECT shape_sha256, canonical_descriptor, COUNT(*) AS occurrences,
       COUNT(DISTINCT class_id) AS classes
FROM methods WHERE shape_sha256 IS NOT NULL
GROUP BY shape_sha256, canonical_descriptor HAVING COUNT(*) > 1;
"""


def json_value(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))


def multiset_dice(left: Counter[str], right: Counter[str]) -> float:
    total = sum(left.values()) + sum(right.values())
    if total == 0:
        return 1.0
    overlap = sum((left & right).values())
    return 2.0 * overlap / total


def class_features(symbol: ClassSymbol) -> tuple[Counter[str], Counter[str]]:
    methods = Counter(
        f"{canonical_descriptor(method.descriptor)}:{method.shape_sha256 or 'no-code'}"
        for method in symbol.methods
    )
    fields = Counter(canonical_descriptor(field.descriptor) for field in symbol.fields)
    return methods, fields


def similarity(left: ClassSymbol, right: ClassSymbol) -> float:
    if left.shape_sha256 == right.shape_sha256:
        return 1.0
    left_methods, left_fields = class_features(left)
    right_methods, right_fields = class_features(right)
    method_score = multiset_dice(left_methods, right_methods)
    field_score = multiset_dice(left_fields, right_fields)
    super_score = float(
        (canonical_type(left.super_name) if left.super_name else None)
        == (canonical_type(right.super_name) if right.super_name else None)
    )
    interface_score = multiset_dice(
        Counter(map(canonical_type, left.interfaces)),
        Counter(map(canonical_type, right.interfaces)),
    )
    resource_score = multiset_dice(Counter(left.resources), Counter(right.resources))
    return (
        0.65 * method_score
        + 0.15 * field_score
        + 0.10 * super_score
        + 0.05 * interface_score
        + 0.05 * resource_score
    )


def choose_matches(
    source: list[tuple[int, ClassSymbol]],
    target: list[tuple[int, ClassSymbol]],
    scope: str,
    minimum: float,
) -> list[tuple[int, int, str, float, bool, bool]]:
    if not source or not target:
        return []
    scores = {
        (source_id, target_id): similarity(source_symbol, target_symbol)
        for source_id, source_symbol in source
        for target_id, target_symbol in target
    }
    source_best = {
        source_id: max(target, key=lambda item: (scores[source_id, item[0]], item[1].internal_name))[0]
        for source_id, _ in source
    }
    target_best = {
        target_id: max(source, key=lambda item: (scores[item[0], target_id], item[1].internal_name))[0]
        for target_id, _ in target
    }
    result = []
    for source_id, source_symbol in source:
        target_id = source_best[source_id]
        target_symbol = next(symbol for item_id, symbol in target if item_id == target_id)
        score = scores[source_id, target_id]
        if score >= minimum:
            result.append(
                (
                    source_id,
                    target_id,
                    scope,
                    score,
                    target_best[target_id] == source_id,
                    source_symbol.shape_sha256 == target_symbol.shape_sha256,
                )
            )
    return result


def insert_catalog(connection: sqlite3.Connection, builds: list[BuildSymbols]) -> None:
    class_ids: dict[tuple[str, str], int] = {}
    symbols_by_build: dict[str, list[tuple[int, ClassSymbol]]] = {}
    for build in builds:
        build_id = connection.execute(
            "INSERT INTO builds(archive, sha256, size, lineage, class_count) VALUES (?, ?, ?, ?, ?)",
            (build.archive, build.sha256, build.size, build.lineage, len(build.classes)),
        ).lastrowid
        symbols_by_build[build.archive] = []
        for symbol in build.classes:
            class_id = connection.execute(
                """INSERT INTO classes(
                       build_id, path, internal_name, access_flags, super_name,
                       interfaces_json, minor_version, major_version, sha256,
                       shape_sha256, field_count, method_count, strings_json,
                       resources_json
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                (
                    build_id,
                    symbol.path,
                    symbol.internal_name,
                    symbol.access_flags,
                    symbol.super_name,
                    json_value(symbol.interfaces),
                    symbol.minor_version,
                    symbol.major_version,
                    symbol.sha256,
                    symbol.shape_sha256,
                    len(symbol.fields),
                    len(symbol.methods),
                    json_value(symbol.strings),
                    json_value(symbol.resources),
                ),
            ).lastrowid
            class_ids[build.archive, symbol.internal_name] = class_id
            symbols_by_build[build.archive].append((class_id, symbol))
            connection.executemany(
                """INSERT INTO fields(
                       class_id, ordinal, obfuscated_name, descriptor,
                       canonical_descriptor, access_flags, constant_json
                   ) VALUES (?, ?, ?, ?, ?, ?, ?)""",
                [
                    (
                        class_id,
                        item.ordinal,
                        item.name,
                        item.descriptor,
                        canonical_descriptor(item.descriptor),
                        item.access_flags,
                        json_value(item.constant) if item.constant is not None else None,
                    )
                    for item in symbol.fields
                ],
            )
            connection.executemany(
                """INSERT INTO methods(
                       class_id, ordinal, obfuscated_name, descriptor,
                       canonical_descriptor, access_flags, max_stack, max_locals,
                       code_size, opcode_count, code_sha256, opcode_sha256,
                       shape_sha256, strings_json, numbers_json, calls_json,
                       field_refs_json, resources_json
                   ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)""",
                [
                    (
                        class_id,
                        item.ordinal,
                        item.name,
                        item.descriptor,
                        canonical_descriptor(item.descriptor),
                        item.access_flags,
                        item.max_stack,
                        item.max_locals,
                        item.code_size,
                        item.opcode_count,
                        item.code_sha256,
                        item.opcode_sha256,
                        item.shape_sha256,
                        json_value(item.strings),
                        json_value(item.numbers),
                        json_value(item.calls),
                        json_value(item.field_refs),
                        json_value(item.resources),
                    )
                    for item in symbol.methods
                ],
            )

    matches = []
    builds_by_lineage: dict[str, list[BuildSymbols]] = {}
    for build in builds:
        builds_by_lineage.setdefault(build.lineage, []).append(build)
    for family, family_builds in builds_by_lineage.items():
        reference_archive = REFERENCE_ARCHIVES[family]
        source = symbols_by_build[reference_archive]
        for build in family_builds:
            if build.archive != reference_archive:
                matches.extend(
                    choose_matches(source, symbols_by_build[build.archive], "same-lineage", 0.45)
                )

    reference_builds = [
        next(build for build in builds if build.archive == archive)
        for archive in REFERENCE_ARCHIVES.values()
    ]
    for source_index, source_build in enumerate(reference_builds):
        for target_build in reference_builds[source_index + 1 :]:
            matches.extend(
                choose_matches(
                    symbols_by_build[source_build.archive],
                    symbols_by_build[target_build.archive],
                    "cross-lineage",
                    0.30,
                )
            )
            matches.extend(
                choose_matches(
                    symbols_by_build[target_build.archive],
                    symbols_by_build[source_build.archive],
                    "cross-lineage",
                    0.30,
                )
            )
    connection.executemany(
        """INSERT OR IGNORE INTO class_matches(
               source_class_id, target_class_id, scope, score, mutual_best, exact_shape
           ) VALUES (?, ?, ?, ?, ?, ?)""",
        matches,
    )


def write_tsv(connection: sqlite3.Connection, methods_path: Path, matches_path: Path) -> None:
    methods_path.parent.mkdir(parents=True, exist_ok=True)
    with methods_path.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream, dialect="excel-tab", lineterminator="\n")
        writer.writerow(
            (
                "archive",
                "lineage",
                "class",
                "method",
                "descriptor",
                "code_bytes",
                "code_sha256",
                "opcode_sha256",
                "shape_sha256",
                "resources",
            )
        )
        writer.writerows(
            connection.execute(
                """SELECT b.archive, b.lineage, c.internal_name, m.obfuscated_name,
                          m.descriptor, m.code_size, COALESCE(m.code_sha256, ''),
                          COALESCE(m.opcode_sha256, ''), COALESCE(m.shape_sha256, ''),
                          m.resources_json
                   FROM methods m JOIN classes c ON c.id=m.class_id
                   JOIN builds b ON b.id=c.build_id
                   ORDER BY b.archive, c.internal_name, m.ordinal"""
            )
        )

    with matches_path.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream, dialect="excel-tab", lineterminator="\n")
        writer.writerow(
            (
                "scope",
                "source_archive",
                "source_lineage",
                "source_class",
                "target_archive",
                "target_lineage",
                "target_class",
                "score",
                "mutual_best",
                "exact_shape",
                "review_status",
                "semantic_name",
            )
        )
        writer.writerows(
            connection.execute(
                """SELECT cm.scope, sb.archive, sb.lineage, sc.internal_name,
                          tb.archive, tb.lineage, tc.internal_name,
                          printf('%.6f', cm.score), cm.mutual_best, cm.exact_shape,
                          '', ''
                   FROM class_matches cm
                   JOIN classes sc ON sc.id=cm.source_class_id
                   JOIN builds sb ON sb.id=sc.build_id
                   JOIN classes tc ON tc.id=cm.target_class_id
                   JOIN builds tb ON tb.id=tc.build_id
                   ORDER BY cm.scope, sb.archive, sc.internal_name, tb.archive"""
            )
        )


def build_catalog(output: Path, methods_tsv: Path, matches_tsv: Path) -> None:
    builds = load_builds()
    output.parent.mkdir(parents=True, exist_ok=True)
    output.unlink(missing_ok=True)
    connection = sqlite3.connect(output)
    try:
        connection.executescript(SCHEMA)
        insert_catalog(connection, builds)
        connection.commit()
        write_tsv(connection, methods_tsv, matches_tsv)
        counts = connection.execute(
            """SELECT (SELECT COUNT(*) FROM builds),
                      (SELECT COUNT(*) FROM classes),
                      (SELECT COUNT(*) FROM fields),
                      (SELECT COUNT(*) FROM methods),
                      (SELECT COUNT(*) FROM class_matches)"""
        ).fetchone()
    finally:
        connection.close()
    print(output)
    print(methods_tsv)
    print(matches_tsv)
    print(
        f"cataloged {counts[0]} builds, {counts[1]} classes, {counts[2]} fields, "
        f"{counts[3]} methods, and {counts[4]} class match candidates"
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--output", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--methods-tsv", type=Path, default=ROOT / "_reference/java-methods.tsv"
    )
    parser.add_argument(
        "--matches-tsv", type=Path, default=ROOT / "_reference/java-matches.tsv"
    )
    arguments = parser.parse_args()
    build_catalog(arguments.output, arguments.methods_tsv, arguments.matches_tsv)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

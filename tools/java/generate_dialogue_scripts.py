#!/usr/bin/env python3
"""Generate the typed shared dialogue database from canonical GameState."""

from __future__ import annotations

import argparse
import re
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
SPEAKERS = (
    (4, "wonk"),
    (5, "fence"),
    (6, "rusty"),
    (7, "galosh"),
    (8, "mole"),
    (9, "parent"),
    (10, "muzzle"),
    (11, "gutalin"),
    (12, "hose"),
    (13, "belomor"),
    (14, "kainazovskiy"),
    (15, "coward"),
    (16, "whistler"),
    (17, "manikovskiy"),
    (18, "cap"),
    (19, "kobold"),
    (20, "ghost"),
    (21, "radio"),
)


def parse_values(source: str, declaration: str, element_type: str) -> list[int]:
    pattern = re.compile(
        rf"public static final {element_type}\[\] {re.escape(declaration)} "
        rf"= (?:\{{([^}}]*)\}}|new {element_type}\[0\]);"
    )
    match = pattern.search(source)
    if match is None:
        raise ValueError(f"missing canonical declaration {declaration}")
    if match.group(1) is None or not match.group(1).strip():
        return []
    return [int(value.strip()) for value in match.group(1).split(",")]


def array_literal(kind: str, values: list[int]) -> str:
    if not values:
        return f"new {kind}[0]"
    return f"new {kind}[]{{{', '.join(str(value) for value in values)}}}"


def generate(source_path: Path) -> str:
    source = source_path.read_text()
    scripts: list[tuple[int, str, list[tuple[list[int], list[int]]]]] = []
    for speaker_id, name in SPEAKERS:
        phases = []
        phase = 0
        while True:
            layout_name = f"{name}DialogueChoiceLayoutPhase{phase}"
            if layout_name not in source:
                break
            phases.append(
                (
                    parse_values(source, layout_name, "byte"),
                    parse_values(source, f"{name}DialogueTextIdsPhase{phase}", "short"),
                )
            )
            phase += 1
        if not phases:
            raise ValueError(f"no phases found for {name}")
        scripts.append((speaker_id, name, phases))

    lines = [
        "package org.stalkermobile.preserved;",
        "",
        "/**",
        " * Immutable dialogue graphs shared by all 29 M3G/Mascot builds.",
        " *",
        " * <p>Generated from the completely named N70 evidence tree. The original",
        " * static initializer has one normalized shape across the entire rich-build",
        " * corpus; generated values are checked against every original class.</p>",
        " */",
        "public final class DialogueScripts {",
        "    public static final class Phase {",
        "        private final byte[] choiceLayout;",
        "        private final short[] textIds;",
        "",
        "        private Phase(byte[] choiceLayout, short[] textIds) {",
        "            this.choiceLayout = choiceLayout;",
        "            this.textIds = textIds;",
        "        }",
        "",
        "        public byte[] choiceLayout() { return choiceLayout; }",
        "        public short[] textIds() { return textIds; }",
        "    }",
        "",
        "    public static final class Script {",
        "        private final short speakerId;",
        "        private final String speakerName;",
        "        private final Phase[] phases;",
        "",
        "        private Script(int speakerId, String speakerName, Phase[] phases) {",
        "            this.speakerId = (short) speakerId;",
        "            this.speakerName = speakerName;",
        "            this.phases = phases;",
        "        }",
        "",
        "        public short speakerId() { return speakerId; }",
        "        public String speakerName() { return speakerName; }",
        "        public int phaseCount() { return phases.length; }",
        "        public Phase phase(int index) { return phases[index]; }",
        "    }",
        "",
        "    private static Phase phase(byte[] layout, short[] textIds) {",
        "        return new Phase(layout, textIds);",
        "    }",
        "",
        "    private static Script script(int id, String name, Phase[] phases) {",
        "        return new Script(id, name, phases);",
        "    }",
        "",
        "    private static final Script[] BY_SPEAKER_ID = new Script[22];",
        "",
    ]
    constants = []
    for speaker_id, name, phases in scripts:
        constant = name.upper()
        constants.append((speaker_id, constant))
        lines.extend(
            [
                f"    public static final Script {constant} = script(",
                f"        {speaker_id}, \"{name}\", new Phase[]{{",
            ]
        )
        for layout, texts in phases:
            lines.append(
                "            phase("
                f"{array_literal('byte', layout)}, {array_literal('short', texts)}),"
            )
        lines.extend(["        }", "    );", ""])
    lines.extend(["    static {"])
    for speaker_id, constant in constants:
        lines.append(f"        BY_SPEAKER_ID[{speaker_id}] = {constant};")
    lines.extend(
        [
            "    }",
            "",
            "    private DialogueScripts() { }",
            "",
            "    public static Script forSpeakerId(short speakerId) {",
            "        if (speakerId < 0 || speakerId >= BY_SPEAKER_ID.length) {",
            "            return null;",
            "        }",
            "        return BY_SPEAKER_ID[speakerId];",
            "    }",
            "}",
            "",
        ]
    )
    return "\n".join(lines)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--source",
        type=Path,
        default=ROOT / "java/src/main/java/defpackage/GameState.java",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=ROOT
        / "java/src/test/java/org/stalkermobile/preserved/DialogueScripts.java",
    )
    parser.add_argument("--check", action="store_true")
    arguments = parser.parse_args()
    generated = generate(arguments.source)
    if arguments.check:
        if not arguments.output.is_file() or arguments.output.read_text() != generated:
            raise ValueError(f"generated dialogue source is stale: {arguments.output}")
    else:
        arguments.output.parent.mkdir(parents=True, exist_ok=True)
        arguments.output.write_text(generated)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

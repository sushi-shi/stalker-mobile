#!/usr/bin/env python3
"""Reject raw literals for production domains that already have named APIs."""

from pathlib import Path
import re
import sys


ROOT = Path(__file__).resolve().parents[2]

# Only scan the production prefix of files that own these domains. Parser
# declarations and tests may state the actual wire values; consumers may not.
RULES = {
    "crates/stalker-scene/src/compose.rs": [
        (r"\.object_type\s*(?:==|!=)\s*-?\d+", "use object_type_kind()/LevelObjectType"),
    ],
    "crates/stalker-scene/src/lib.rs": [
        (r"track\.property_id\s*(?:==|!=)\s*\d+", "use m3g_objects::animation_property"),
        (r"\b(?:258|265|268|275)\s*=>", "use m3g_objects::animation_property"),
    ],
    "apps/stalker-site-export/src/main.rs": [
        (r"object_type\s*(?:==|!=)\s*-?\d+", "use LevelObjectType"),
    ],
    "crates/stalker-engine/src/gameplay.rs": [
        (r"\b(?:110\.\.=115|117\.\.=119|120\.\.=126|140\.\.=148)\b", "use item_class"),
        (r"\b3\.\.7\b", "use items::equipped_slot"),
    ],
}


def production_source(path: Path) -> str:
    source = path.read_text(encoding="utf-8")
    return source.split("#[cfg(test)]", 1)[0]


def main() -> int:
    failures: list[str] = []
    for relative, rules in RULES.items():
        source = production_source(ROOT / relative)
        for pattern, guidance in rules:
            for match in re.finditer(pattern, source):
                line = source.count("\n", 0, match.start()) + 1
                failures.append(
                    f"{relative}:{line}: raw semantic literal {match.group(0)!r}; {guidance}"
                )
    if failures:
        print("\n".join(failures), file=sys.stderr)
        return 1
    print(f"checked {len(RULES)} production Rust domains; no raw semantic literals")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

#!/usr/bin/env python3
"""Compare this port's AMR-NB decoder against the 3GPP fixed-point reference.

AMR-NB is specified as bit-exact integer arithmetic, so a conformant decoder
does not merely sound like the reference -- it produces identical samples.
This gate holds the port to that bar. It decodes every `.amr` payload in
every surviving distribution twice, once through
`crates/stalker-audio/src/bin/stalker-amr-decode.rs` (the code the game and
the browser actually run) and once through opencore-amrnb (the fixed-point
3GPP lineage, packaged as `opencore-amr` in the dev shell), and fails on the
first differing sample.

`--fuzz N` extends the same comparison to N synthetic frames of randomly
chosen parameter indices. That matters because the corpus, being five short
sound effects, selects only about a third of each LSF codebook: bit-exactness
on the corpus alone would leave most of the normative tables unproven. The
synthetic streams are legal by construction -- every field is drawn uniformly
from the values its bit width can hold -- and they drive the codebooks,
gains, and pitch lags across their full range.

It also re-derives the sha256 pins carried by
`crates/stalker-audio/tests/n70_audio.rs`, so those pins stay evidence
rather than assertion: `cargo test --workspace` checks the port against the
pins without the C library present, and this gate checks the pins against
the reference.

Missing tools are an error, not a skip -- run inside `nix develop`. A missing
corpus is a skip, since `_originals/` is intentionally undistributed.
"""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ORIGINALS = ROOT / "_originals"
PINS_SOURCE = ROOT / "crates" / "stalker-audio" / "tests" / "n70_audio.rs"

HARNESS = r"""
#include <stdio.h>
#include <string.h>
#include <opencore-amrnb/interf_dec.h>
static const int sizes[16] = {12,13,15,17,19,20,26,31,5,0,0,0,0,0,0,0};
int main(int argc, char **argv) {
    FILE *in = fopen(argv[1], "rb");
    FILE *out = fopen(argv[2], "wb");
    unsigned char header[6];
    if (!in || !out) return 2;
    if (fread(header, 1, 6, in) != 6 || memcmp(header, "#!AMR\n", 6)) return 3;
    void *state = Decoder_Interface_init();
    unsigned char frame[32];
    short pcm[160];
    while (fread(frame, 1, 1, in) == 1) {
        int type = (frame[0] >> 3) & 0x0f;
        int payload = (type <= 8) ? sizes[type] : 0;
        if (payload && fread(frame + 1, 1, payload, in) != (size_t)payload) break;
        Decoder_Interface_Decode(state, frame, pcm, 0);
        fwrite(pcm, 2, 160, out);
    }
    Decoder_Interface_exit(state);
    fclose(in);
    fclose(out);
    return 0;
}
"""


def fail(message: str) -> None:
    print(f"error: {message}", file=sys.stderr)
    raise SystemExit(1)


def require(*programs: str) -> None:
    for program in programs:
        if shutil.which(program) is None:
            fail(f"{program} is required; run inside `nix develop`")


def amr_payloads() -> list[tuple[str, bytes]]:
    """Every `.amr` entry in every distribution, nested archives included."""
    collected: list[tuple[str, bytes]] = []
    for archive in sorted(ORIGINALS.iterdir()):
        if archive.suffix.lower() not in (".jar", ".zip"):
            continue
        with zipfile.ZipFile(archive) as outer:
            for name in sorted(outer.namelist()):
                if name.lower().endswith(".amr"):
                    collected.append((f"{archive.name}!{name}", outer.read(name)))
                elif name.lower().endswith(".jar"):
                    with zipfile.ZipFile(io.BytesIO(outer.read(name))) as inner:
                        for member in sorted(inner.namelist()):
                            if member.lower().endswith(".amr"):
                                collected.append(
                                    (
                                        f"{archive.name}!{name}!{member}",
                                        inner.read(member),
                                    )
                                )
    return collected


def pinned_digests() -> dict[str, str]:
    """The `(payload sha256 -> pcm sha256)` table the corpus test carries."""
    source = PINS_SOURCE.read_text(encoding="utf-8")
    block = re.search(
        r"const REFERENCE: \[\(&str, usize, &str\); \d+\] = \[(.*?)\n    \];",
        source,
        re.S,
    )
    if not block:
        fail(f"could not find the REFERENCE pin table in {PINS_SOURCE}")
    digests = re.findall(r'"([0-9a-f]{64})",\s*\n\s*(\d+),\s*\n\s*"([0-9a-f]{64})"', block.group(1))
    if not digests:
        fail("the REFERENCE pin table parsed as empty")
    return {payload: pcm for payload, _frames, pcm in digests}


# MR122's bit allocation: five LSF fields, then per subframe a pitch lag, a
# pitch gain, ten codebook fields, and a code gain. Taken from the same
# reference table the decoder carries as `BITNO_MR122`.
BITNO_MR122 = (
    [7, 8, 9, 8, 6]
    + [9, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 5]
    + [6, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 5]
    + [9, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 5]
    + [6, 4, 4, 4, 4, 4, 4, 3, 3, 3, 3, 3, 5]
)


def reorder_table() -> list[int]:
    """`REORDER_MR122`, read back out of the decoder's own table module."""
    source = (
        ROOT / "crates" / "stalker-audio" / "src" / "amr" / "tables.rs"
    ).read_text(encoding="utf-8")
    block = re.search(r"pub const REORDER_MR122: \[i16; 244\] = \[(.*?)\];", source, re.S)
    if not block:
        fail("could not read REORDER_MR122 from the decoder's table module")
    values = [int(value) for value in block.group(1).replace("\n", " ").split(",") if value.strip()]
    if len(values) != 244:
        fail(f"REORDER_MR122 has {len(values)} entries, expected 244")
    return values


def synthetic_blob(frames: int, seed: int) -> bytes:
    """A storage blob of `frames` MR122 frames with random legal fields."""
    import random

    generator = random.Random(seed)
    reorder = reorder_table()
    blob = bytearray(b"#!AMR\n")
    for _ in range(frames):
        bits = [0] * 244
        offset = 0
        for width in BITNO_MR122:
            value = generator.getrandbits(width)
            for shift in range(width - 1, -1, -1):
                bits[offset] = (value >> shift) & 1
                offset += 1
        payload = bytearray(31)
        for index, position in enumerate(reorder):
            if bits[position]:
                payload[index >> 3] |= 1 << (~index & 7)
        blob.append((7 << 3) | 0x04)
        blob.extend(payload)
    return bytes(blob)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--print-pins",
        action="store_true",
        help="print the pin table the corpus test should carry, then exit",
    )
    parser.add_argument(
        "--fuzz",
        type=int,
        default=2000,
        metavar="N",
        help="also compare N synthetic frames of random parameter indices "
        "(default 2000, 0 to skip)",
    )
    arguments = parser.parse_args()

    if not ORIGINALS.exists():
        print("corpus absent; skipping the AMR reference comparison")
        return 0
    require("cc", "cargo", "pkg-config")
    if subprocess.run(
        ["pkg-config", "--exists", "opencore-amrnb"], check=False
    ).returncode:
        fail(
            "opencore-amrnb is required; it provides the 3GPP fixed-point "
            "reference decoder. Run inside `nix develop`."
        )

    payloads = amr_payloads()
    if not payloads:
        fail("the corpus holds no .amr entries")
    unique: dict[str, tuple[str, bytes]] = {}
    for label, blob in payloads:
        unique.setdefault(hashlib.sha256(blob).hexdigest(), (label, blob))
    print(f"{len(payloads)} AMR entries, {len(unique)} unique payloads")

    with tempfile.TemporaryDirectory(prefix="stalker-amr-oracle-") as scratch:
        work = Path(scratch)
        source = work / "reference.c"
        source.write_text(HARNESS, encoding="utf-8")
        binary = work / "reference"
        flags = subprocess.run(
            ["pkg-config", "--cflags", "--libs", "opencore-amrnb"],
            check=True,
            capture_output=True,
            text=True,
        ).stdout.split()
        subprocess.run(
            ["cc", "-O2", "-o", str(binary), str(source), *flags], check=True
        )
        subprocess.run(
            ["cargo", "build", "-q", "--release", "-p", "stalker-audio", "--bins"],
            cwd=ROOT,
            check=True,
        )
        ours_binary = ROOT / "target" / "release" / "stalker-amr-decode"

        pins = pinned_digests()
        derived: list[tuple[str, int, str]] = []
        failures = 0
        for digest, (label, blob) in sorted(unique.items()):
            blob_path = work / "input.amr"
            blob_path.write_bytes(blob)
            reference_pcm = work / "reference.pcm"
            ours_pcm = work / "ours.pcm"
            subprocess.run([str(binary), str(blob_path), str(reference_pcm)], check=True)
            subprocess.run(
                [str(ours_binary), str(blob_path), str(ours_pcm)],
                check=True,
                stderr=subprocess.DEVNULL,
            )
            reference = reference_pcm.read_bytes()
            ours = ours_pcm.read_bytes()
            frames = (len(blob) - 6) // 32
            pcm_digest = hashlib.sha256(reference).hexdigest()
            derived.append((digest, frames, pcm_digest))

            if len(reference) != len(ours):
                print(
                    f"FAIL {label}: {len(ours)//2} samples, reference has "
                    f"{len(reference)//2}"
                )
                failures += 1
                continue
            differing = [
                index
                for index in range(0, len(reference), 2)
                if reference[index : index + 2] != ours[index : index + 2]
            ]
            if differing:
                print(
                    f"FAIL {label}: {len(differing)} of {len(reference)//2} "
                    f"samples differ, first at {differing[0]//2}"
                )
                failures += 1
                continue
            if pins.get(digest) != pcm_digest:
                print(
                    f"FAIL {label}: the pinned PCM digest is "
                    f"{pins.get(digest)}, the reference produces {pcm_digest}"
                )
                failures += 1
                continue
            print(f"  ok {label}: {len(ours)//2} samples bit-exact, pin matches")

        if arguments.print_pins:
            print("\npin table for crates/stalker-audio/tests/n70_audio.rs:")
            for payload, frames, pcm in derived:
                print(f'        (\n            "{payload}",\n            {frames},\n            "{pcm}",\n        ),')
            return 0

        if arguments.fuzz > 0:
            # One long stream rather than many short ones: the decoder's
            # filter memory, pitch history, and gain predictor all carry
            # across frames, so a long run exercises state the corpus's
            # 5-to-54-frame effects never reach.
            blob = synthetic_blob(arguments.fuzz, seed=0x51A1_4E12)
            blob_path = work / "synthetic.amr"
            blob_path.write_bytes(blob)
            reference_pcm = work / "synthetic-reference.pcm"
            ours_pcm = work / "synthetic-ours.pcm"
            subprocess.run([str(binary), str(blob_path), str(reference_pcm)], check=True)
            subprocess.run(
                [str(ours_binary), str(blob_path), str(ours_pcm)],
                check=True,
                stderr=subprocess.DEVNULL,
            )
            reference = reference_pcm.read_bytes()
            ours = ours_pcm.read_bytes()
            if len(reference) != len(ours):
                print(
                    f"FAIL synthetic: {len(ours)//2} samples, reference has "
                    f"{len(reference)//2}"
                )
                failures += 1
            else:
                differing = [
                    index
                    for index in range(0, len(reference), 2)
                    if reference[index : index + 2] != ours[index : index + 2]
                ]
                if differing:
                    print(
                        f"FAIL synthetic: {len(differing)} of "
                        f"{len(reference)//2} samples differ, first at "
                        f"{differing[0]//2} (frame {differing[0]//320})"
                    )
                    failures += 1
                else:
                    print(
                        f"  ok synthetic: {arguments.fuzz} random frames, "
                        f"{len(ours)//2} samples bit-exact"
                    )

        missing = set(pins) - {entry[0] for entry in derived}
        if missing:
            print(f"FAIL: {len(missing)} pinned payloads are not in the corpus: {sorted(missing)}")
            failures += 1
        if failures:
            print(f"\n{failures} check(s) failed")
            return 1
    print(f"\nall {len(unique)} unique payloads are bit-exact against the reference")
    return 0


if __name__ == "__main__":
    sys.exit(main())

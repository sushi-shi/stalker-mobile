#!/usr/bin/env python3
"""Compare Java ME reference frames with the Rust port's, layer by layer.

Both runtimes are driven by the *same* route files in ``tools/transliteration/java-me/routes``
and both write one frame per ``shot`` label, so frames pair by label rather than
through a hand-maintained table.

Why the comparison is not one number
------------------------------------

FreeJ2ME-Plus implements **no lighting at all**. Its fragment colour is the
sampled texel: ``Graphics3D`` collects ``Light`` objects and never uses them,
there are no normals and no ``Material`` term anywhere in its raster path, and
vertex colour is marked "TODO". This port *does* implement those, recovered from
the original bytecode. So:

* **2D is compared exactly.** Screens, menus, HUD and text are pure LCDUI on
  both sides -- the main menu is already known to be byte-identical between them
  -- so any difference is a real defect.

* **3D is compared structurally.** Comparing 3D pixels exactly would have
  exactly one green state, the one where our lighting has been deleted. The 3D
  comparison is therefore built only out of quantities a *correctly lit*
  renderer preserves and a *wrongly shaped* one does not.

The 3D model, and why each part is sound
----------------------------------------

**The emulator frame is a texel map.** Because nothing shades it, a pixel that
is exactly one texture's texel and no other texture's is direct evidence that
the scene sampled that texture there. On the ``/l0`` player start that labels
71% of the frame with no inference at all.

**The port frame is attributed by direction.** Each port pixel is assigned to
the candidate texture holding the nearest colour under an *angular* distance in
RGB. Diffuse/ambient shading with a white or grey light multiplies a texel by a
scalar, which slides a colour along its own ray and cannot change its direction:
attribution is invariant under exactly the term the emulator is missing. It is
*not* invariant under geometry -- a displaced, mis-projected, wrongly culled or
wrongly depth-sorted surface stops covering the same pixels. The emulator's
missing perspective correction distorts texture *within* a triangle but cannot
change which texture that triangle binds, so it does not move attribution
either.

**Two agreements are reported.** ``attribution_agreement`` over every labelled
pixel is coarse: regions are large and smooth, so a small displacement barely
moves it. ``boundary_agreement`` is restricted to labelled pixels within two
pixels of a *different* label -- exactly the pixels a displacement moves -- and
is the sensitive number. Measured on the real corpus:

    control                        all      boundary
    the emulator against itself    1.000    1.000
    uniformly darkened 45%         0.978    0.991   <- the lighting the emulator lacks
    translated by 1 pixel          0.986    0.915
    translated by 2 pixels         0.975    0.870
    translated by 3 pixels         0.966    0.870

So a renderer that is correctly lit but wrongly shaped fails, and one that is
correctly shaped but lit does not. Deleting our lighting cannot turn a red run
green.

**Candidate textures are derived per frame** from the emulator's exact-membership
evidence, not from the whole archive. The archive holds 23 world textures whose
palettes overlap heavily -- two 128-colour object atlases between them span most
of the gamut -- and attributing against all of them makes every pixel ambiguous.
Both sides are attributed against the same derived set.

**Non-vacuity floors** exist because every structural metric above is trivially
satisfied by a blank frame: too few labelled pixels, too few boundary pixels or
too few distinct colours fails outright.

**Chromaticity agreement** -- the fraction of world pixels whose two colours
differ by less than a few degrees of angle -- is reported but never gated. A
coloured light legitimately breaks its scale-invariance argument.

The 2D overlay mask
-------------------

A gameplay frame is the world with the HUD composited over it, so it is both
layers at once. The port writes, beside each frame, the same 2D overlay drawn
over two different clear colours; the pixels that agree between those two are
exactly the pixels the overlay wrote. Inside that mask the comparison is exact,
outside it structural. Without the mask a ``3d`` frame is compared structurally
over its whole area, which is weaker, and the report says so.

The ratchet
-----------

The port does not yet agree with the emulator everywhere, and a suite that is
red everywhere is not a gate. ``tools/transliteration/java-me/agreement.toml`` records what each
label currently achieves. A run fails on **regression** and equally on an
**unrecorded improvement**, so a number can only move by someone looking at the
diff image and running ``--update-ratchet``. Do not raise a recorded number to
make a change pass.

Usage
-----

    tools/transliteration/compare_java_me_frames.py
    tools/transliteration/compare_java_me_frames.py --update-ratchet
"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
import pathlib
import struct
import sys
import zipfile
import zlib
from collections import Counter
from dataclasses import dataclass, field

REPO_ROOT = pathlib.Path(__file__).resolve().parents[2]
DEFAULT_JAR = REPO_ROOT / "_originals" / "nokia-n70_ru.jar"
ROUTE_DIR = REPO_ROOT / "tools/transliteration/java-me/routes"
RATCHET = REPO_ROOT / "tools/transliteration/java-me/agreement.toml"

# `World.backgroundColor` for /l0, measured from the emulator's own wireframe
# capture, where nothing but the clear colour and the wireframe lines is drawn.
# It joins attribution as a one-colour pseudo-texture so that silhouette and
# coverage differences appear through the same mechanism as texture differences.
DEFAULT_BACKGROUND = 0x4A749F

# The world textures a level can bind, by the archive's own naming. The UI
# images (`i*.png`, `fr_game.png`, `wm.png`, ...) are deliberately absent: they
# belong to the 2D layer, which is compared exactly, and including them would
# only add ambiguity to the 3D attribution.
WORLD_TEXTURE_PREFIXES = ("tex", "textree", "p", "sfire", "sglare", "sredglare", "blood")

# How far from a label change a pixel still counts as boundary. Two pixels is
# the smallest radius that reacts to a one-pixel displacement while still
# collecting enough pixels for the ratio to be stable.
BOUNDARY_RADIUS = 2


# ---------------------------------------------------------------------------
# PNG
# ---------------------------------------------------------------------------


@dataclass
class Image:
    width: int
    height: int
    # One 0xRRGGBB integer per pixel, row-major. Alpha is dropped: both runtimes
    # composite into one opaque LCDUI surface, so alpha carries no information
    # here and keeping it would make two identical-looking frames unequal.
    pixels: list
    indices: list | None = None
    transparent_indices: set = field(default_factory=set)


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def read_png(path: pathlib.Path) -> Image:
    """A minimal non-interlaced PNG reader.

    Deliberately dependency-free: the devshell has neither Pillow nor numpy, and
    a comparison gate that cannot run without an extra package is a gate that
    stops running. It handles what this corpus contains -- the runtimes' 8-bit
    RGB/RGBA captures and the archive's 1/2/4/8-bit indexed textures.
    """
    return decode_png(path.read_bytes(), str(path))


def decode_png(data: bytes, name: str) -> Image:
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{name}: not a PNG")
    pos = 8
    width = height = depth = colour = 0
    idat = bytearray()
    palette: list = []
    transparent: set = set()
    while pos < len(data):
        (length,) = struct.unpack(">I", data[pos : pos + 4])
        kind = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + length]
        pos += 12 + length
        if kind == b"IHDR":
            width, height, depth, colour, _, _, interlace = struct.unpack(">IIBBBBB", body)
            if depth not in (1, 2, 4, 8):
                raise ValueError(f"{name}: bit depth {depth} is not read")
            if interlace:
                raise ValueError(f"{name}: interlaced PNGs are not read")
        elif kind == b"PLTE":
            palette = [(body[i], body[i + 1], body[i + 2]) for i in range(0, len(body), 3)]
        elif kind == b"tRNS":
            if colour == 3:
                transparent = {index for index, alpha in enumerate(body) if alpha == 0}
        elif kind == b"IDAT":
            idat += body
        elif kind == b"IEND":
            break

    channels = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[colour]
    raw = zlib.decompress(bytes(idat))
    stride = (width * channels * depth + 7) // 8
    # PNG filters work on whole bytes; the "prior byte" distance is the sample
    # size rounded up to one byte for sub-byte depths.
    step = max(1, channels * depth // 8)
    rows = []
    previous = bytearray(stride)
    offset = 0
    for _ in range(height):
        filter_type = raw[offset]
        offset += 1
        line = bytearray(raw[offset : offset + stride])
        offset += stride
        if filter_type == 1:
            for i in range(step, stride):
                line[i] = (line[i] + line[i - step]) & 0xFF
        elif filter_type == 2:
            for i in range(stride):
                line[i] = (line[i] + previous[i]) & 0xFF
        elif filter_type == 3:
            for i in range(stride):
                left = line[i - step] if i >= step else 0
                line[i] = (line[i] + ((left + previous[i]) >> 1)) & 0xFF
        elif filter_type == 4:
            for i in range(stride):
                left = line[i - step] if i >= step else 0
                upper_left = previous[i - step] if i >= step else 0
                line[i] = (line[i] + _paeth(left, previous[i], upper_left)) & 0xFF
        elif filter_type != 0:
            raise ValueError(f"{name}: unknown PNG filter {filter_type}")
        rows.append(line)
        previous = line

    samples: list = []
    if depth == 8:
        for line in rows:
            samples.extend(line[: width * channels])
    else:
        mask = (1 << depth) - 1
        per_byte = 8 // depth
        for line in rows:
            row_samples = []
            for byte in line:
                for slot in range(per_byte):
                    row_samples.append((byte >> (8 - depth * (slot + 1))) & mask)
            samples.extend(row_samples[: width * channels])

    pixels = []
    indices = None
    if colour == 2:
        for i in range(0, len(samples), 3):
            pixels.append((samples[i] << 16) | (samples[i + 1] << 8) | samples[i + 2])
    elif colour == 6:
        for i in range(0, len(samples), 4):
            pixels.append((samples[i] << 16) | (samples[i + 1] << 8) | samples[i + 2])
    elif colour == 0:
        scale = 255 // ((1 << depth) - 1)
        for value in samples:
            value *= scale
            pixels.append((value << 16) | (value << 8) | value)
    elif colour == 4:
        for i in range(0, len(samples), 2):
            value = samples[i]
            pixels.append((value << 16) | (value << 8) | value)
    elif colour == 3:
        indices = samples
        for index in samples:
            red, green, blue = palette[index]
            pixels.append((red << 16) | (green << 8) | blue)
    else:
        raise ValueError(f"{name}: unsupported colour type {colour}")
    return Image(width, height, pixels, indices, transparent)


def write_png(path: pathlib.Path, width: int, height: int, pixels: list) -> None:
    raw = bytearray()
    for row in range(height):
        raw.append(0)
        for value in pixels[row * width : (row + 1) * width]:
            raw += bytes(((value >> 16) & 0xFF, (value >> 8) & 0xFF, value & 0xFF))

    def chunk(kind: bytes, body: bytes) -> bytes:
        return (
            struct.pack(">I", len(body))
            + kind
            + body
            + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)
        )

    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0))
        + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
        + chunk(b"IEND", b"")
    )


# ---------------------------------------------------------------------------
# routes
# ---------------------------------------------------------------------------


@dataclass
class Shot:
    label: str
    route: str
    layer: str = "2d"
    port_unreachable: bool = False
    reason: str = ""
    same_as: str = ""

    @property
    def key(self) -> str:
        return f"{self.route}/{self.label}"


def read_routes(route_dir: pathlib.Path, only: set | None = None) -> tuple:
    """Every ``shot`` in the selected routes, plus each route's `#!` directives.

    A directive is a comment to the emulator's driver and an instruction to the
    other consumers. ``port-skip-to-gameplay`` is the one that matters here: it
    records that the port could not be driven into the world by the route's own
    keystrokes and entered through `Application.resumeGameplay` instead. That is
    a declared deviation, so the report names it rather than letting a run look
    like a clean like-for-like comparison.
    """
    shots = []
    directives = {}
    for path in sorted(route_dir.glob("*.txt")):
        route = path.stem
        if only and route not in only:
            continue
        for raw in path.read_text().splitlines():
            if raw.strip().startswith("#!"):
                directives.setdefault(route, []).append(raw.strip()[2:].strip())
            line = raw.strip()
            if not line.startswith("shot"):
                continue
            tokens = line.split()
            named = {}
            positional = []
            for token in tokens[1:]:
                if "=" in token:
                    key, _, value = token.partition("=")
                    named[key] = value
                else:
                    positional.append(token)
            shots.append(
                Shot(
                    label=positional[0],
                    route=route,
                    layer=named.get("layer", "2d"),
                    port_unreachable=named.get("port") == "unreachable",
                    reason=named.get("reason", "").replace("_", " "),
                    same_as=named.get("same-as", ""),
                )
            )
    return shots, directives


# ---------------------------------------------------------------------------
# capture provenance
# ---------------------------------------------------------------------------
#
# Both capture scripts write a `manifest.tsv` beside their frames recording what
# produced them: the archive, the routes, the emulator revision and its patches.
# Until this check existed nothing read either file, so the whole comparison
# rested on an assumption its own evidence could already have contradicted --
# and did. The claim this suite makes is "the same keystrokes into both
# runtimes"; a capture whose recorded route hash no longer matches the route on
# disk is not that, however green its labels come out.
#
# A recorded provenance nobody verifies is worse than none, because it reads as
# evidence. So this is fail-closed: a missing or disagreeing manifest stops the
# run before any frame is compared, rather than being reported as a caveat.

PATCH_DIR = REPO_ROOT / "tools/transliteration/java-me"


def sha256_of(path: pathlib.Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for block in iter(lambda: handle.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def read_manifest(path: pathlib.Path) -> dict:
    """A capture manifest as ``key -> list of value tuples``.

    Rows are `key<TAB>value` or `key<TAB>name<TAB>value`; comments start with
    `#`. Repeated keys accumulate, which is how `route_sha256` and
    `emulator_patch` record one row per file.
    """
    rows: dict = {}
    for line in path.read_text().splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        key, *rest = line.split("\t")
        if not rest:
            continue
        rows.setdefault(key.strip(), []).append(tuple(part.strip() for part in rest))
    return rows


def single(rows: dict, key: str) -> str | None:
    values = rows.get(key)
    if not values or len(values[0]) != 1:
        return None
    return values[0][0]


def check_capture_provenance(
    roots: dict, jar: pathlib.Path, routes: set, expected_passes: dict
) -> list:
    """Verify each capture root's manifest against the repository as it is now."""

    failures: list = []
    manifests: dict = {}
    for side, root in roots.items():
        path = root / "manifest.tsv"
        if not path.is_file():
            failures.append(
                f"{side}: no manifest.tsv under {root}; captures without recorded "
                "provenance cannot be shown to match these routes -- recapture with "
                f"tools/transliteration/capture_{'java_me_reference' if side == 'emulator' else 'port_frames'}.sh"
            )
            continue
        manifests[side] = read_manifest(path)
    if failures:
        return failures

    # The archive both sides were driven with, and the one being read here.
    jar_digest = sha256_of(jar) if jar.is_file() else None
    for side, rows in manifests.items():
        recorded = single(rows, "jar_sha256")
        if recorded is None:
            failures.append(f"{side}: manifest records no jar_sha256")
        elif jar_digest is not None and recorded != jar_digest:
            failures.append(
                f"{side}: captured from archive {recorded[:12]}, comparing against "
                f"{jar_digest[:12]} ({jar.name})"
            )

    # The keystrokes. This is the suite's central claim, so both sides must
    # record it and both must agree with the routes actually being read.
    for side, rows in manifests.items():
        recorded = {
            name: digest for name, digest in rows.get("route_sha256", []) if digest
        }
        if not recorded:
            failures.append(
                f"{side}: manifest records no route_sha256 rows, so nothing proves "
                "these frames came from the routes being compared"
            )
            continue
        for route in sorted(routes):
            source = ROUTE_DIR / f"{route}.txt"
            if not source.is_file():
                failures.append(f"{route}: no route file at {source}")
                continue
            current = sha256_of(source)
            if route not in recorded:
                failures.append(
                    f"{side}: {route} was never captured (no route_sha256 row)"
                )
            elif recorded[route] != current:
                failures.append(
                    f"{side}: {route} was captured from route {recorded[route][:12]}, "
                    f"the route on disk is {current[:12]} -- these frames answer "
                    "different keystrokes"
                )

    # The emulator build. A patch added, removed or edited since the capture
    # changes what the reference runtime does, which is the whole point of the
    # second opinion.
    emulator = manifests.get("emulator", {})
    if single(emulator, "emulator_commit") is None:
        failures.append("emulator: manifest records no emulator_commit")
    recorded_patches = {
        pathlib.PurePosixPath(name).name: digest
        for name, digest in emulator.get("emulator_patch", [])
        if digest
    }
    current_patches = {path.name: sha256_of(path) for path in sorted(PATCH_DIR.glob("*.patch"))}
    if recorded_patches != current_patches:
        added = sorted(set(current_patches) - set(recorded_patches))
        removed = sorted(set(recorded_patches) - set(current_patches))
        changed = sorted(
            name
            for name in set(recorded_patches) & set(current_patches)
            if recorded_patches[name] != current_patches[name]
        )
        failures.append(
            "emulator: the captures were made with a different patched emulator; "
            f"applied since={added}, no longer applied={removed}, edited={changed}"
        )

    # A manifest claiming more passes than exist would let a single-pass capture
    # present itself as a stability-checked one.
    for side, rows in manifests.items():
        recorded = single(rows, "passes")
        found = expected_passes.get(side, 0)
        if recorded is None:
            failures.append(f"{side}: manifest records no pass count")
        elif not recorded.isdigit() or int(recorded) != found:
            failures.append(
                f"{side}: manifest records {recorded} passes, {found} are on disk"
            )
    return failures


# ---------------------------------------------------------------------------
# texture palettes and attribution
# ---------------------------------------------------------------------------


def load_world_palettes(jar: pathlib.Path) -> dict:
    """Every distinct opaque texel of every world texture in the archive."""
    palettes = {}
    with zipfile.ZipFile(jar) as archive:
        for entry in archive.namelist():
            if not entry.endswith(".png"):
                continue
            stem = entry[:-4]
            if not any(stem.startswith(prefix) for prefix in WORLD_TEXTURE_PREFIXES):
                continue
            image = decode_png(archive.read(entry), entry)
            if image.indices is not None and image.transparent_indices:
                # A fully transparent texel is never sampled, so it must not
                # join a palette used for attribution. Dropped by *index*, not
                # by colour, because a transparent entry may repeat an opaque
                # entry's RGB.
                colours = {
                    colour
                    for colour, index in zip(image.pixels, image.indices)
                    if index not in image.transparent_indices
                }
            else:
                colours = set(image.pixels)
            palettes[stem] = colours
    return palettes


class Attributor:
    """Labels a colour with one of a small set of candidate textures.

    Two different questions, deliberately:

    * ``exclusive(colour)`` -- the emulator's side. A colour that is exactly a
      texel of one candidate and of no other **is** that texture, with no
      inference. Anything else is unlabelled.
    * ``nearest(colour)`` -- the port's side. The candidate holding the closest
      colour by angular distance, which is invariant under the scalar a
      diffuse/ambient term applies.
    """

    def __init__(self, palettes: dict, background: int | None):
        self.palettes = dict(palettes)
        if background is not None:
            self.palettes["<background>"] = {background}
        self.names = sorted(self.palettes)
        self.directions = []
        for name in self.names:
            rays = []
            for colour in self.palettes[name]:
                red, green, blue = (colour >> 16) & 0xFF, (colour >> 8) & 0xFF, colour & 0xFF
                length = math.sqrt(red * red + green * green + blue * blue)
                if length >= 1e-6:
                    rays.append((red / length, green / length, blue / length))
            self.directions.append(rays)
        self._exclusive: dict = {}
        self._nearest: dict = {}

    def exclusive(self, colour: int):
        hit = self._exclusive.get(colour, 0)
        if hit != 0:
            return hit
        owners = [
            index for index, name in enumerate(self.names) if colour in self.palettes[name]
        ]
        answer = owners[0] if len(owners) == 1 else None
        self._exclusive[colour] = answer
        return answer

    def nearest(self, colour: int):
        hit = self._nearest.get(colour, 0)
        if hit != 0:
            return hit
        red, green, blue = (colour >> 16) & 0xFF, (colour >> 8) & 0xFF, colour & 0xFF
        length = math.sqrt(red * red + green * green + blue * blue)
        if length < 1e-6:
            # Pure black has no direction. Every palette has dark entries, so
            # the pixel is left unlabelled rather than attributed to noise.
            self._nearest[colour] = None
            return None
        ray = (red / length, green / length, blue / length)
        best_index, best = None, 2.0
        for index, rays in enumerate(self.directions):
            closest = 2.0
            for direction in rays:
                distance = 1.0 - (
                    ray[0] * direction[0] + ray[1] * direction[1] + ray[2] * direction[2]
                )
                if distance < closest:
                    closest = distance
                    if closest <= 0.0:
                        break
            if closest < best:
                best, best_index = closest, index
        self._nearest[colour] = best_index
        return best_index


def candidate_textures(reference: Image, palettes: dict, floor: float, mask=None) -> list:
    """Which textures this frame demonstrably samples.

    Taken from the *emulator* frame, because its fragment colour is the raw
    texel: a pixel exactly in one palette and no other proves the scene binds
    that texture. Both sides are then attributed against the same set, so this
    narrows the question to "which of the textures this scene uses" without
    telling either side where they belong.
    """
    counts: Counter = Counter()
    for index, colour in enumerate(reference.pixels):
        if mask and mask[index]:
            continue
        counts[colour] += 1
    exclusive: Counter = Counter()
    for colour, count in counts.items():
        owners = [name for name, palette in palettes.items() if colour in palette]
        if len(owners) == 1:
            exclusive[owners[0]] += count
    total = sum(counts.values()) or 1
    return sorted(name for name, count in exclusive.items() if count / total >= floor)


# ---------------------------------------------------------------------------
# comparisons
# ---------------------------------------------------------------------------


@dataclass
class Result:
    label: str
    route: str
    layer: str
    verdict: str  # compared | declared-absent | port-missing | emulator-missing
    ok: bool = True
    detail: str = ""
    metrics: dict = field(default_factory=dict)
    diff_image: str = ""

    @property
    def key(self) -> str:
        return f"{self.route}/{self.label}"


def compare_exact(emulator: Image, port: Image) -> dict:
    differing = 0
    squared = 0
    for left, right in zip(emulator.pixels, port.pixels):
        if left == right:
            continue
        differing += 1
        for shift in (16, 8, 0):
            delta = ((left >> shift) & 0xFF) - ((right >> shift) & 0xFF)
            squared += delta * delta
    total = len(emulator.pixels)
    return {
        "differing_pixels": differing,
        "differing_fraction": round(differing / total, 6),
        "rmse": round(math.sqrt(squared / (total * 3)), 4),
    }


def angular_distance(left: int, right: int) -> float:
    lr, lg, lb = (left >> 16) & 0xFF, (left >> 8) & 0xFF, left & 0xFF
    rr, rg, rb = (right >> 16) & 0xFF, (right >> 8) & 0xFF, right & 0xFF
    la = math.sqrt(lr * lr + lg * lg + lb * lb)
    ra = math.sqrt(rr * rr + rg * rg + rb * rb)
    if la < 1e-6 or ra < 1e-6:
        return 0.0 if la == ra else 1.0
    return 1.0 - (lr * rr + lg * rg + lb * rb) / (la * ra)


def compare_structural(emulator: Image, port: Image, mask, attributor: Attributor) -> tuple:
    width, height = emulator.width, emulator.height
    total = width * height

    labels = [None] * total
    for index in range(total):
        if mask and mask[index]:
            continue
        labels[index] = attributor.exclusive(emulator.pixels[index])

    labelled = [index for index in range(total) if labels[index] is not None]
    boundary = []
    for index in labelled:
        y, x = divmod(index, width)
        found = False
        for dy in range(-BOUNDARY_RADIUS, BOUNDARY_RADIUS + 1):
            ny = y + dy
            if not 0 <= ny < height:
                continue
            for dx in range(-BOUNDARY_RADIUS, BOUNDARY_RADIUS + 1):
                nx = x + dx
                if not 0 <= nx < width:
                    continue
                other = labels[ny * width + nx]
                if other is not None and other != labels[index]:
                    found = True
                    break
            if found:
                break
        if found:
            boundary.append(index)

    agreed = agreed_boundary = 0
    disagreement = []
    port_counts: Counter = Counter()
    emulator_counts: Counter = Counter()
    for index in labelled:
        got = attributor.nearest(port.pixels[index])
        emulator_counts[attributor.names[labels[index]]] += 1
        if got is not None:
            port_counts[attributor.names[got]] += 1
        if got == labels[index]:
            agreed += 1
        else:
            disagreement.append(index)
    boundary_set = set(boundary)
    agreed_boundary = sum(
        1 for index in boundary if attributor.nearest(port.pixels[index]) == labels[index]
    )

    world = [index for index in range(total) if not (mask and mask[index])]
    chromatic = sum(
        1
        for index in world
        if angular_distance(emulator.pixels[index], port.pixels[index]) < 0.01
    )
    metrics = {
        "textures": [name for name in attributor.names if name != "<background>"],
        "world_pixels": len(world),
        "labelled_pixels": len(labelled),
        "labelled_fraction": round(len(labelled) / len(world), 4) if world else 0.0,
        "boundary_pixels": len(boundary),
        "attribution_agreement": round(agreed / len(labelled), 4) if labelled else 0.0,
        "boundary_agreement": round(agreed_boundary / len(boundary), 4) if boundary else 0.0,
        "chromaticity_agreement": round(chromatic / len(world), 4) if world else 0.0,
        "emulator_distinct_colours": len({emulator.pixels[i] for i in world}),
        "port_distinct_colours": len({port.pixels[i] for i in world}),
        "emulator_labels": dict(emulator_counts.most_common()),
        "port_labels": dict(port_counts.most_common()),
    }
    return metrics, labels, boundary_set, disagreement


# ---------------------------------------------------------------------------
# diff images
# ---------------------------------------------------------------------------

PANEL_GAP = 4
LABEL_COLOURS = [
    0xE6194B,
    0x3CB44B,
    0xFFE119,
    0x4363D8,
    0xF58231,
    0x911EB4,
    0x46F0F0,
    0xF032E6,
    0xBCF60C,
    0x008080,
    0x9A6324,
    0x808000,
    0x000075,
    0x808080,
]


def write_diff(
    path: pathlib.Path,
    emulator: Image,
    port: Image,
    mask,
    attributor: Attributor | None = None,
    labels=None,
    boundary=None,
    disagreement=None,
) -> None:
    """Panels: emulator | port | amplified difference | attribution.

    A number alone is not reviewable; someone has to be able to look. The fourth
    panel is what makes a structural failure legible -- the emulator's own
    exclusive-texel labels drawn in distinct colours, the pixels where the port's
    attribution disagrees drawn magenta over them, and boundary pixels (the ones
    the sensitive metric is measured on) outlined in white.
    """
    width, height = emulator.width, emulator.height
    panels = 4 if attributor else 3
    out_width = width * panels + PANEL_GAP * (panels - 1)
    canvas = [0x101010] * (out_width * height)

    def blit(panel: int, pixels: list) -> None:
        x0 = panel * (width + PANEL_GAP)
        for y in range(height):
            row = y * out_width + x0
            canvas[row : row + width] = pixels[y * width : (y + 1) * width]

    blit(0, emulator.pixels)
    blit(1, port.pixels)

    amplified = []
    for left, right in zip(emulator.pixels, port.pixels):
        value = 0
        for shift in (16, 8, 0):
            delta = abs(((left >> shift) & 0xFF) - ((right >> shift) & 0xFF))
            value |= min(255, delta * 4) << shift
        amplified.append(value)
    blit(2, amplified)

    if attributor:
        disagreeing = set(disagreement or ())
        attribution = []
        for index in range(width * height):
            if index in disagreeing:
                attribution.append(0xFF00FF)
            elif mask and mask[index]:
                attribution.append(0x303030)
            elif labels and labels[index] is not None:
                colour = LABEL_COLOURS[labels[index] % len(LABEL_COLOURS)]
                if boundary and index in boundary:
                    colour = 0xFFFFFF
                attribution.append(colour)
            else:
                attribution.append(0x000000)
        blit(3, attribution)

    write_png(path, out_width, height, canvas)


# ---------------------------------------------------------------------------
# capture directories
# ---------------------------------------------------------------------------


def passes_of(root: pathlib.Path) -> list:
    if not root.exists():
        return []
    return sorted(root.glob("pass-*"), key=lambda path: int(path.name.split("-")[1]))


def frame_path(pass_dir: pathlib.Path, shot: Shot) -> pathlib.Path:
    return pass_dir / shot.route / f"{shot.label}.png"


def check_stability(root: pathlib.Path, shots: list) -> tuple[list, list]:
    """Every pass must produce the same bytes for the same label.

    Averaging an unstable frame away would hide exactly the class of defect this
    suite exists to find, so instability is a failure of its own. The port is
    deterministic by construction; the emulator runs on wall time, so this is
    where that assumption is actually tested rather than assumed.
    """
    unstable = []
    missing = []
    dirs = passes_of(root)
    if len(dirs) < 2:
        return unstable, missing
    for shot in shots:
        digests = []
        for pass_dir in dirs:
            path = frame_path(pass_dir, shot)
            if path.exists():
                digests.append((pass_dir.name, f"{zlib.crc32(path.read_bytes()):08x}"))
            else:
                missing.append((shot.key, pass_dir.name))
        if len({digest for _, digest in digests}) > 1:
            unstable.append((shot.key, digests))
    return unstable, missing


def derive_mask(pass_dir: pathlib.Path, shot: Shot):
    """The 2D overlay's own pixels, from the port's two clear-colour renders.

    The port draws the frame's 2D overlay twice, over black and over white. A
    pixel the overlay wrote opaquely is identical in both; a pixel it blended
    differs from both clear colours; a pixel it never touched is black in one and
    white in the other. That covers all three cases without assuming anything
    about the overlay's own colours.
    """
    black = pass_dir / shot.route / f"{shot.label}.overlay-black.png"
    white = pass_dir / shot.route / f"{shot.label}.overlay-white.png"
    if not (black.exists() and white.exists()):
        return None
    first, second = read_png(black), read_png(white)
    return [
        left == right or (left != 0x000000 and right != 0xFFFFFF)
        for left, right in zip(first.pixels, second.pixels)
    ]


# ---------------------------------------------------------------------------
# ratchet
# ---------------------------------------------------------------------------

RATCHET_METRICS_3D = ("attribution_agreement", "boundary_agreement")
RATCHET_METRICS_2D = ("differing_pixels",)


def load_ratchet(path: pathlib.Path) -> dict:
    if not path.exists():
        return {}
    import tomllib

    return tomllib.loads(path.read_text()).get("shots", {})


def write_ratchet(path: pathlib.Path, results: list, preserve_existing: bool = False) -> None:
    lines = [
        "# Per-label agreement between FreeJ2ME-Plus and this port.",
        "#",
        "# Regenerate with `tools/transliteration/compare_java_me_frames.py --update-ratchet` and",
        "# only after looking at every diff image the run wrote. A run fails on a",
        "# regression AND on an unrecorded improvement, so a number here can only",
        "# move deliberately. Never raise one to make a change pass.",
        "#",
        "# `2d` labels are compared exactly: `differing_pixels = 0` is the only",
        "# clean state, and anything else is a recorded defect, not a tolerance.",
        "# `3d` labels are compared structurally; see the tool's module docstring",
        "# for why, and for the control measurements that show the metric reacts",
        "# to geometry and not to lighting.",
        "",
    ]
    entries = load_ratchet(path) if preserve_existing else {}
    for result in results:
        entry = {"layer": result.layer, "verdict": result.verdict}
        if result.verdict == "compared":
            keys = RATCHET_METRICS_2D if result.layer == "2d" else RATCHET_METRICS_3D
            for key in keys:
                value = result.metrics.get(key)
                if value is not None:
                    entry[key] = value
        entries[result.key] = entry
    for key, entry in sorted(entries.items()):
        lines.append(f'[shots."{key}"]')
        lines.append(f'layer = "{entry["layer"]}"')
        lines.append(f'verdict = "{entry["verdict"]}"')
        if entry["verdict"] == "compared":
            metric_keys = (
                RATCHET_METRICS_2D if entry["layer"] == "2d" else RATCHET_METRICS_3D
            )
            for metric_key in metric_keys:
                if metric_key in entry:
                    lines.append(f"{metric_key} = {entry[metric_key]}")
        lines.append("")
    path.write_text("\n".join(lines))


# ---------------------------------------------------------------------------
# main
# ---------------------------------------------------------------------------


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument(
        "--emulator", default=str(REPO_ROOT / "_reference/java-me-captures/emulator")
    )
    parser.add_argument("--port", default=str(REPO_ROOT / "_reference/java-me-captures/port"))
    parser.add_argument("--out", default=str(REPO_ROOT / "_reference/java-me-captures/diff"))
    parser.add_argument("--jar", default=str(DEFAULT_JAR))
    parser.add_argument("--routes", default="", help="comma-separated route stems")
    parser.add_argument("--background", default=f"{DEFAULT_BACKGROUND:06X}")
    parser.add_argument(
        "--candidate-floor",
        type=float,
        default=0.005,
        help="a texture joins the attribution set when this fraction of the emulator "
        "frame's world pixels is exactly and exclusively one of its texels",
    )
    parser.add_argument("--minimum-labelled", type=float, default=0.30)
    parser.add_argument("--minimum-boundary", type=int, default=200)
    parser.add_argument("--minimum-colours", type=int, default=16)
    # Both sides are deterministic *given fixed captures* -- the emulator's own
    # reproducibility is checked separately, and a label that stops reproducing
    # becomes `unstable` before it is ever compared -- so these bands are small
    # on purpose. Anything that moves a 3D agreement at all is a renderer change
    # somebody should look at.
    parser.add_argument(
        "--tolerance",
        type=float,
        default=0.002,
        help="how far a 3D agreement may fall below its recorded value",
    )
    parser.add_argument(
        "--improvement",
        type=float,
        default=0.005,
        help="how far a 3D agreement may rise above its recorded value before the "
        "run demands the ratchet be updated",
    )
    parser.add_argument("--update-ratchet", action="store_true")
    parser.add_argument("--allow-single-pass", action="store_true")
    parser.add_argument("--json", default="")
    options = parser.parse_args()

    emulator_root = pathlib.Path(options.emulator)
    port_root = pathlib.Path(options.port)
    out_root = pathlib.Path(options.out)
    only = set(filter(None, options.routes.split(","))) or None

    shots, directives = read_routes(ROUTE_DIR, only)
    if not shots:
        print("no shots in the selected routes", file=sys.stderr)
        return 2

    # ---------------------------------------------------------- provenance
    # Before anything is compared, and before `--update-ratchet` can record a
    # number: do these captures answer the routes and the emulator we have?
    provenance = check_capture_provenance(
        {"emulator": emulator_root, "port": port_root},
        pathlib.Path(options.jar),
        {shot.route for shot in shots},
        {
            "emulator": len(passes_of(emulator_root)),
            "port": len(passes_of(port_root)),
        },
    )
    if provenance:
        print("capture provenance does not match this repository:", file=sys.stderr)
        for failure in provenance:
            print(f"  {failure}", file=sys.stderr)
        print(
            "\nComparing these frames would report label agreement for inputs that no\n"
            "longer exist. Recapture with `just java-me-frames`.",
            file=sys.stderr,
        )
        return 2

    background = int(options.background, 16) if options.background else None
    palettes = load_world_palettes(pathlib.Path(options.jar))
    attributors: dict = {}

    def attributor_for(names) -> Attributor:
        key = tuple(names)
        if key not in attributors:
            attributors[key] = Attributor({name: palettes[name] for name in names}, background)
        return attributors[key]

    failures = []
    unstable_labels: dict = {}
    print(f"routes    : {len({shot.route for shot in shots})}")
    print(f"labels    : {len(shots)}")
    print(f"palettes  : {len(palettes)} world textures + <background>")
    for route, lines in sorted(directives.items()):
        for line in lines:
            print(f"deviation : {route}: {line}")

    # ------------------------------------------------------------ stability
    for side, root in (("emulator", emulator_root), ("port", port_root)):
        passes = passes_of(root)
        if not passes:
            print(f"{side:9} : no captures under {root}")
            failures.append(f"{side}: no captures under {root}")
            continue
        if len(passes) < 2:
            message = f"{side}: only one capture pass, so instability is undetectable"
            print(f"{side:9} : 1 pass -- stability NOT checked")
            if not options.allow_single_pass:
                failures.append(message)
            continue
        unstable, missing = check_stability(root, shots)
        print(f"{side:9} : {len(passes)} passes, {len(unstable)} unstable labels")
        for key, pass_name in missing:
            failures.append(f"{side}: {key} is missing from {pass_name}")
        for key, digests in unstable:
            unstable_labels.setdefault(key, []).append(f"{side} {digests}")

    emulator_passes = passes_of(emulator_root)
    if not emulator_passes:
        return 2
    emulator_pass = emulator_passes[0]
    port_passes = passes_of(port_root)
    port_pass = port_passes[0] if port_passes else None

    # ------------------------------------- declared identical-frame checks
    by_label = {shot.label: shot for shot in shots}
    for shot in shots:
        if not shot.same_as:
            continue
        other = by_label.get(shot.same_as)
        if other is None:
            failures.append(f"{shot.key}: same-as names an unknown label {shot.same_as}")
            continue
        # `same-as` records what the *reference* runtime does -- "opening and
        # closing the menu is a no-op on the framebuffer", "the aim lock holds
        # against further input". On the emulator that is a gate. On the port it
        # is an observation: a port that disagrees is already going to fail the
        # label's own comparison, and failing twice for one cause buries the
        # finding rather than sharpening it.
        for side, pass_dir, fatal in (
            ("emulator", emulator_pass, True),
            ("port", port_pass, False),
        ):
            if pass_dir is None:
                continue
            first, second = frame_path(pass_dir, shot), frame_path(pass_dir, other)
            if first.exists() and second.exists() and first.read_bytes() != second.read_bytes():
                message = f"{side}: {shot.key} is not identical to {other.key}"
                if fatal:
                    failures.append(message)
                else:
                    print(f"   note             {message}")

    # ------------------------------------------------------------ comparison
    results = []
    for shot in shots:
        emulator_file = frame_path(emulator_pass, shot)
        port_file = frame_path(port_pass, shot) if port_pass else None

        if shot.key in unstable_labels:
            # Not averaged away and not silently tolerated: a label that is not
            # reproducible on one side cannot witness anything, so it is recorded
            # as unstable and a label that *becomes* unstable fails the verdict
            # comparison below.
            results.append(
                Result(
                    shot.label,
                    shot.route,
                    shot.layer,
                    "unstable",
                    True,
                    "; ".join(unstable_labels[shot.key]),
                )
            )
            continue
        if not emulator_file.exists():
            results.append(
                Result(
                    shot.label,
                    shot.route,
                    shot.layer,
                    "emulator-missing",
                    False,
                    "the route did not reach this label in the emulator",
                )
            )
            continue
        if port_file is None or not port_file.exists():
            results.append(
                Result(
                    shot.label,
                    shot.route,
                    shot.layer,
                    "port-unreachable" if shot.port_unreachable else "port-missing",
                    shot.port_unreachable,
                    shot.reason or "the port produced no frame for this label",
                )
            )
            continue
        if shot.port_unreachable:
            # The port always writes *a* frame -- it runs the script to the end
            # -- so "unreachable" means it showed a different state, not that it
            # produced nothing. A byte-identical frame would mean the declaration
            # is stale, and that must fail rather than quietly under-report.
            identical = emulator_file.read_bytes() == port_file.read_bytes()
            results.append(
                Result(
                    shot.label,
                    shot.route,
                    shot.layer,
                    "port-unreachable",
                    not identical,
                    shot.reason
                    if not identical
                    else "declared unreachable, but the port's frame is byte-identical; "
                    "the declaration is stale",
                )
            )
            continue

        emulator_image = read_png(emulator_file)
        port_image = read_png(port_file)
        if (emulator_image.width, emulator_image.height) != (
            port_image.width,
            port_image.height,
        ):
            results.append(
                Result(
                    shot.label,
                    shot.route,
                    shot.layer,
                    "compared",
                    False,
                    f"canvas {emulator_image.width}x{emulator_image.height} vs "
                    f"{port_image.width}x{port_image.height}",
                )
            )
            continue

        mask = derive_mask(port_pass, shot)
        if shot.layer == "2d":
            metrics = compare_exact(emulator_image, port_image)
            detail = (
                "byte-identical"
                if metrics["differing_pixels"] == 0
                else f"{metrics['differing_pixels']} pixels differ, RMSE {metrics['rmse']}"
            )
            result = Result(shot.label, shot.route, shot.layer, "compared", True, detail, metrics)
            if metrics["differing_pixels"]:
                path = out_root / shot.route / f"{shot.label}.diff.png"
                write_diff(path, emulator_image, port_image, mask)
                result.diff_image = str(path.relative_to(REPO_ROOT))
            results.append(result)
            continue

        names = candidate_textures(emulator_image, palettes, options.candidate_floor, mask)
        if not names:
            results.append(
                Result(
                    shot.label,
                    shot.route,
                    shot.layer,
                    "compared",
                    False,
                    "no source texture explains any of the emulator frame; there is "
                    "nothing to attribute against",
                )
            )
            continue
        attributor = attributor_for(names)
        metrics, labels, boundary, disagreement = compare_structural(
            emulator_image, port_image, mask, attributor
        )
        metrics["mask"] = "derived from the port's overlay renders" if mask else "none"
        # Which side is vacuous decides what the label *is*. If the emulator
        # frame carries no attributable texels it cannot witness anything -- on
        # this corpus that happens after FreeJ2ME-Plus stops rendering the world
        # entirely, and blaming the port for it would be backwards. If the
        # emulator is fine and the port's frame is flat, that is a real failure.
        blind = []
        if metrics["labelled_fraction"] < options.minimum_labelled:
            blind.append(
                f"only {metrics['labelled_fraction']:.1%} of the emulator's world pixels "
                f"carry an exclusive texel label (floor {options.minimum_labelled:.0%})"
            )
        if metrics["boundary_pixels"] < options.minimum_boundary:
            blind.append(
                f"only {metrics['boundary_pixels']} boundary pixels "
                f"(floor {options.minimum_boundary})"
            )
        if metrics["emulator_distinct_colours"] < options.minimum_colours:
            blind.append(
                f"the emulator drew {metrics['emulator_distinct_colours']} distinct colours"
            )
        detail = (
            f"attribution {metrics['attribution_agreement']:.3f}, boundary "
            f"{metrics['boundary_agreement']:.3f} over {metrics['boundary_pixels']} px, "
            f"chromaticity {metrics['chromaticity_agreement']:.3f}"
        )
        if blind:
            result = Result(
                shot.label,
                shot.route,
                shot.layer,
                "no-reference",
                True,
                "; ".join(blind),
                metrics,
            )
        elif metrics["port_distinct_colours"] < options.minimum_colours:
            result = Result(
                shot.label,
                shot.route,
                shot.layer,
                "compared",
                False,
                f"the port drew only {metrics['port_distinct_colours']} distinct colours "
                "against a textured reference frame",
                metrics,
            )
        else:
            result = Result(
                shot.label, shot.route, shot.layer, "compared", True, detail, metrics
            )
        path = out_root / shot.route / f"{shot.label}.diff.png"
        write_diff(
            path, emulator_image, port_image, mask, attributor, labels, boundary, disagreement
        )
        result.diff_image = str(path.relative_to(REPO_ROOT))
        results.append(result)

    # ------------------------------------------------------------ ratchet
    if options.update_ratchet:
        write_ratchet(RATCHET, results, preserve_existing=only is not None)
        print(f"\nratchet rewritten: {RATCHET.relative_to(REPO_ROOT)}")
    else:
        recorded = load_ratchet(RATCHET)
        for result in results:
            entry = recorded.get(result.key)
            if entry is None:
                failures.append(
                    f"{result.key}: no ratchet entry; review the frame and run "
                    "--update-ratchet"
                )
                continue
            was_verdict = entry.get("verdict")
            if was_verdict != result.verdict:
                # A label recorded `unstable` that happens to be stable this run
                # is not a regression: "unstable" records that a side *sometimes*
                # flakes, and one steady run is no evidence against that. Promoting
                # it to `compared` would fail the next run that flakes, so the
                # recorded verdict stays and the comparison proceeds if there is
                # something recorded to hold it to.
                #
                # The reverse is a real failure and still is: a label recorded
                # `compared` that becomes `unstable` has lost its comparison.
                tolerated = was_verdict == "unstable" and result.verdict == "compared"
                if not tolerated:
                    failures.append(
                        f"{result.key}: verdict {result.verdict}, ratchet says "
                        f"{was_verdict}"
                    )
                    continue
                if "differing_pixels" not in entry and "attribution_agreement" not in entry:
                    print(
                        f"   note {result.key}: recorded unstable, stable this run; "
                        "no agreement recorded to hold it to"
                    )
                    continue
            if result.verdict != "compared":
                continue
            if result.layer == "2d":
                was, now = entry.get("differing_pixels", 0), result.metrics["differing_pixels"]
                if now > was:
                    failures.append(
                        f"{result.key}: {now} pixels differ, up from {was}; the 2D layer "
                        "regressed"
                    )
                elif now < was:
                    failures.append(
                        f"{result.key}: {now} pixels differ, down from {was}; an "
                        "improvement, so review the diff and run --update-ratchet"
                    )
            else:
                for key in RATCHET_METRICS_3D:
                    was, now = entry.get(key), result.metrics.get(key)
                    if was is None or now is None:
                        continue
                    if now < was - options.tolerance:
                        failures.append(
                            f"{result.key}: {key} {now:.3f}, down from {was:.3f}; a "
                            f"structural regression -- see {result.diff_image}"
                        )
                    elif now > was + options.improvement:
                        failures.append(
                            f"{result.key}: {key} {now:.3f}, up from {was:.3f}; an "
                            "improvement, so review the diff and run --update-ratchet"
                        )

    # ------------------------------------------------------------ report
    print()
    width = max((len(result.label) for result in results), default=10)
    for result in results:
        flag = "  " if result.ok else "!!"
        print(f"{flag} {result.verdict:16} {result.layer:3} {result.label:{width}}  {result.detail}")
        if result.diff_image:
            print(f"   {'':16} {'':3} {'':{width}}  {result.diff_image}")
        if not result.ok and result.verdict in (
            "compared",
            "port-missing",
            "emulator-missing",
            "port-unreachable",
        ):
            failures.append(f"{result.key}: {result.detail}")

    counts = Counter(result.verdict for result in results)
    print()
    print("  ".join(f"{verdict}={count}" for verdict, count in sorted(counts.items())))

    if options.json:
        pathlib.Path(options.json).write_text(
            json.dumps(
                {
                    "results": [
                        {
                            "key": result.key,
                            "layer": result.layer,
                            "verdict": result.verdict,
                            "ok": result.ok,
                            "detail": result.detail,
                            "metrics": result.metrics,
                            "diff_image": result.diff_image,
                        }
                        for result in results
                    ],
                    "failures": failures,
                },
                indent=2,
            )
        )

    if failures:
        print()
        for failure in dict.fromkeys(failures):
            print(f"FAIL {failure}")
        return 1
    print("\nevery label matches its recorded layer agreement")
    return 0


if __name__ == "__main__":
    sys.exit(main())

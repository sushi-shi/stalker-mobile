#!/usr/bin/env python3
"""Compile the reconstructed Java application and optionally package its JAR.

The Java ME API stubs are compiled into a separate temporary class path.  They
are never copied into the application classes or the resulting JAR: a phone or
emulator must provide those APIs at runtime, just as it did for the original
game.
"""

from __future__ import annotations

import argparse
import shutil
import subprocess
import tempfile
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
DEFAULT_SOURCE_ROOT = ROOT / "java/src/main/java"
DEFAULT_STUB_ROOT = ROOT / "java/api-stubs"


def java_sources(root: Path) -> list[Path]:
    sources = sorted(root.rglob("*.java"))
    if not sources:
        raise ValueError(f"no Java sources found under {root}")
    return sources


def run_javac(sources: list[Path], destination: Path, class_path: Path | None = None) -> None:
    command = [
        "javac",
        "-encoding",
        "UTF-8",
        "--release",
        "8",
        "-d",
        str(destination),
    ]
    if class_path is not None:
        command.extend(["-classpath", str(class_path)])
    command.extend(map(str, sources))
    subprocess.run(command, check=True)


def compile_source(source_root: Path, stub_root: Path, emit_classes: Path | None = None) -> None:
    with tempfile.TemporaryDirectory(prefix="stalker-java-build-") as temporary:
        temporary_root = Path(temporary)
        stub_classes = temporary_root / "stub-classes"
        application_classes = temporary_root / "application-classes"
        stub_classes.mkdir()
        application_classes.mkdir()

        run_javac(java_sources(stub_root), stub_classes)
        run_javac(java_sources(source_root), application_classes, stub_classes)

        if emit_classes is not None:
            if emit_classes.exists():
                shutil.rmtree(emit_classes)
            shutil.copytree(application_classes, emit_classes)


def write_jar(classes_root: Path, destination: Path) -> None:
    """Write a deterministic JAR containing application classes only."""
    destination.parent.mkdir(parents=True, exist_ok=True)
    temporary = destination.with_suffix(destination.suffix + ".tmp")
    if temporary.exists():
        temporary.unlink()

    with zipfile.ZipFile(temporary, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        manifest = zipfile.ZipInfo("META-INF/MANIFEST.MF", date_time=(1980, 1, 1, 0, 0, 0))
        manifest.external_attr = 0o100644 << 16
        archive.writestr(manifest, b"Manifest-Version: 1.0\r\n\r\n")
        for source in sorted(classes_root.rglob("*.class")):
            entry = zipfile.ZipInfo(
                source.relative_to(classes_root).as_posix(),
                date_time=(1980, 1, 1, 0, 0, 0),
            )
            entry.external_attr = 0o100644 << 16
            archive.writestr(entry, source.read_bytes())
    temporary.replace(destination)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source-root", type=Path, default=DEFAULT_SOURCE_ROOT)
    parser.add_argument("--stub-root", type=Path, default=DEFAULT_STUB_ROOT)
    parser.add_argument(
        "--emit-classes",
        type=Path,
        help="retain only the compiled application classes in this directory",
    )
    parser.add_argument("--jar", type=Path, help="write a linkable application JAR")
    arguments = parser.parse_args()

    if arguments.jar is not None:
        with tempfile.TemporaryDirectory(prefix="stalker-java-classes-") as temporary:
            classes = Path(temporary) / "classes"
            compile_source(arguments.source_root, arguments.stub_root, classes)
            write_jar(classes, arguments.jar)
        print(f"built Java application JAR: {arguments.jar}")
    else:
        compile_source(arguments.source_root, arguments.stub_root, arguments.emit_classes)
        print(f"type-checked Java application source: {arguments.source_root}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())

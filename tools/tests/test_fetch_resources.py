import hashlib
import io
import json
from pathlib import Path
import sys
import tarfile
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "originals"))
import fetch


class ResourceFetchTest(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.source = self.root / "source"
        self.repo = self.root / "repo"
        self.files = {"originals/test.jar": b"original", "audio/test.wav": b"audio", "fixtures/test": b"fixture"}
        self.manifest = {"files": {name: hashlib.sha256(data).hexdigest() for name, data in self.files.items()}}
        for name, data in self.files.items():
            path = self.source / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        self.repo.mkdir()

    def bundle(self, files=None, symlink=False):
        archive = self.root / "bundle.tar.xz"
        with tarfile.open(archive, "w:xz") as bundle:
            for name, data in (files or self.files).items():
                member = tarfile.TarInfo(name)
                member.size = len(data)
                if symlink:
                    member.type = tarfile.SYMTYPE
                    member.linkname = "/tmp/outside"
                    member.size = 0
                bundle.addfile(member, io.BytesIO(data))
        self.manifest["sha256"] = fetch.sha256(archive)
        return archive

    def test_download_install_and_offline_repeat(self):
        archive = self.bundle()
        self.manifest["url"] = archive.as_uri()
        manifest_path = self.repo / "tools/originals/resources.json"
        manifest_path.parent.mkdir(parents=True)
        manifest_path.write_text(json.dumps(self.manifest))
        with patch.object(fetch, "verify", return_value=0):
            fetch.fetch(self.repo)
            self.assertTrue(fetch.validate(self.repo, self.manifest, installed=True))
            archive.unlink()
            with patch.object(fetch, "download", side_effect=AssertionError("must work offline")):
                fetch.fetch(self.repo)

    def test_missing_file_is_restored_from_cached_bundle(self):
        archive = self.bundle()
        self.manifest["url"] = archive.as_uri()
        cached = fetch.download(self.repo, self.manifest)
        archive.unlink()
        self.assertEqual(fetch.download(self.repo, self.manifest), cached)
        staging = self.root / "staging"
        fetch.unpack(cached, staging, self.manifest)
        with patch.object(fetch, "verify", return_value=0):
            fetch.materialize(staging, self.repo, self.manifest)
            (self.repo / "_originals/test.jar").unlink()
            fetch.materialize(staging, self.repo, self.manifest)
        self.assertEqual((self.repo / "_originals/test.jar").read_bytes(), b"original")

    def test_conflicting_evidence_is_preserved_before_any_copy(self):
        originals = self.repo / "_originals"
        originals.mkdir()
        (originals / "test.jar").write_bytes(b"different evidence")
        with patch.object(fetch, "verify", return_value=0), self.assertRaisesRegex(ValueError, "mismatch"):
            fetch.materialize(self.source, self.repo, self.manifest)
        self.assertEqual((originals / "test.jar").read_bytes(), b"different evidence")
        self.assertFalse((self.repo / "crates").exists())

    def test_incomplete_or_changed_source_cannot_modify_checkout(self):
        (self.source / "audio/test.wav").unlink()
        with self.assertRaisesRegex(ValueError, "missing resources"):
            fetch.materialize(self.source, self.repo, self.manifest)
        self.assertEqual(list(self.repo.iterdir()), [])

    def test_bad_bundle_hash_is_rejected_before_extraction(self):
        archive = self.bundle()
        archive.write_bytes(archive.read_bytes()[:-4])
        staging = self.root / "staging"
        with self.assertRaisesRegex(ValueError, "SHA-256 mismatch"):
            fetch.unpack(archive, staging, self.manifest)
        self.assertFalse(staging.exists())

    def test_valid_bundle_hash_does_not_hide_changed_resource_bytes(self):
        archive = self.bundle({**self.files, "audio/test.wav": b"changed audio"})
        with self.assertRaisesRegex(ValueError, "resource SHA-256 mismatch"):
            fetch.unpack(archive, self.root / "staging", self.manifest)
        self.assertEqual(list(self.repo.iterdir()), [])

    def test_unsafe_and_incomplete_members_are_rejected(self):
        for files in ({"../escape": b"bad"}, {"originals/test.jar": b"original"}):
            with self.subTest(files=files):
                archive = self.bundle(files)
                with self.assertRaisesRegex(ValueError, "inventory"):
                    fetch.unpack(archive, self.root / "staging", self.manifest)
        archive = self.bundle(symlink=True)
        with self.assertRaisesRegex(ValueError, "non-regular"):
            fetch.unpack(archive, self.root / "staging", self.manifest)

    def test_symlinked_destination_is_rejected(self):
        try:
            (self.repo / "_originals").symlink_to(self.source / "originals", target_is_directory=True)
        except OSError as error:
            if getattr(error, "winerror", None) == 1314:
                self.skipTest("Windows runner lacks the privilege to create symlinks")
            raise
        with patch.object(fetch, "verify", return_value=0), self.assertRaisesRegex(ValueError, "symlink"):
            fetch.materialize(self.source, self.repo, self.manifest)

    def test_provenance_failure_cannot_modify_checkout(self):
        with patch.object(fetch, "verify", return_value=1), self.assertRaisesRegex(ValueError, "provenance"):
            fetch.materialize(self.source, self.repo, self.manifest)
        self.assertEqual(list(self.repo.iterdir()), [])


if __name__ == "__main__":
    unittest.main()

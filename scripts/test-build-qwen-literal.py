"""Offline checks for the Qwen literal builder using a synthetic distribution."""

import contextlib
import importlib.util
import io
import json
from pathlib import Path
import tempfile
import unittest


spec = importlib.util.spec_from_file_location(
    "builder", Path(__file__).with_name("build-qwen-literal.py")
)
builder = importlib.util.module_from_spec(spec)
spec.loader.exec_module(builder)


class LiteralBuildTest(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.source = self.root / "source"
        self.output = self.root / "output"
        self.chunk = self.source / builder.CHUNK
        self.launcher = self.source / builder.LAUNCHER
        self.chunk.parent.mkdir(parents=True)
        self.launcher.parent.mkdir(parents=True)
        self.chunk.write_bytes(builder.ORIGINAL + builder.HEADLESS_ENTRY)
        self.launcher.write_bytes(builder.EXEC)
        self.launcher.chmod(0o755)
        builder.SOURCE_HASH = builder.sha256(self.chunk.read_bytes())
        builder.LAUNCHER_HASH = builder.sha256(self.launcher.read_bytes())
        (self.source / "manifest.json").write_text(
            json.dumps({"version": "0.28.4", "target": "darwin-arm64"})
        )

    def build(self):
        with contextlib.redirect_stdout(io.StringIO()):
            builder.build(self.source, self.output)

    def test_build_leaves_source_unchanged(self):
        self.build()
        self.assertEqual(builder.sha256(self.chunk.read_bytes()), builder.SOURCE_HASH)
        self.assertEqual(self.launcher.read_bytes(), builder.EXEC)
        self.assertIn(builder.LITERAL, (self.output / builder.CHUNK).read_bytes())
        self.assertTrue((self.output / builder.LAUNCHER).stat().st_mode & 0o100)
        self.assertTrue((self.output / "alt-ai-build.json").is_file())

    def assert_rejected(self, target):
        original = target.read_bytes()
        with self.assertRaises(ValueError):
            self.build()
        self.assertEqual(target.read_bytes(), original)
        self.assertFalse(self.output.exists())

    def test_linked_chunk(self):
        target = self.chunk.rename(self.root / "original.js")
        self.chunk.symlink_to(target)
        self.assert_rejected(target)

    def test_linked_launcher_directory(self):
        target = self.launcher.parent.rename(self.root / "original-bin")
        self.launcher.parent.symlink_to(target, target_is_directory=True)
        self.assert_rejected(target / self.launcher.name)

    def test_linked_build_record(self):
        target = self.root / "original.json"
        target.write_text("{}")
        (self.source / "alt-ai-build.json").symlink_to(target)
        self.assert_rejected(target)


if __name__ == "__main__":
    unittest.main()

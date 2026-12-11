#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-only
"""Tests for fetching a byte-pinned standalone native runtime."""

import hashlib
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from fetch_model import fetch_runtime


class StandaloneRuntimeTests(unittest.TestCase):
    platform = "harmony-arm64"
    library = "libonnxruntime.so"
    payload = b"test runtime"
    url = "https://example.invalid/runtime/libonnxruntime.so"
    manifest = {
        "runtime": {
            "version": "test",
            platform: {
                "url": url,
                "format": "raw",
                "library": library,
                "bytes": len(payload),
                "sha256": hashlib.sha256(payload).hexdigest(),
            },
        }
    }

    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        self.output = root / "out"
        self.cache = root / "cache"

    def fetch(self):
        fetch_runtime(self.manifest, self.platform, self.output, self.cache)

    def test_clean_download_then_offline_reuse(self):
        def download(url, target):
            self.assertEqual(url, self.url)
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(self.payload)

        with patch("fetch_model.download", side_effect=download) as mocked:
            self.fetch()
            mocked.assert_called_once()
        target = self.output / self.library
        self.assertEqual(target.read_bytes(), self.payload)
        target.unlink()
        with patch("fetch_model.download", side_effect=AssertionError("offline")):
            self.fetch()
        self.assertEqual(target.read_bytes(), self.payload)

    def test_same_size_digest_mismatch_is_not_installed(self):
        def download(_url, target):
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_bytes(b"x" * len(self.payload))

        with patch("fetch_model.download", side_effect=download):
            with self.assertRaisesRegex(SystemExit, "expected sha256"):
                self.fetch()
        self.assertFalse((self.output / self.library).exists())


if __name__ == "__main__":
    unittest.main()

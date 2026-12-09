#!/usr/bin/env python3
"""Contract tests for qmllint's structured diagnostics and exit statuses."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

from check_qml_required import check_required


class QmlRequiredTests(unittest.TestCase):
    def run_lint(self, warnings, returncode=0, omit_file=False):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "Fixture.qml"
            source.write_text("import QtQuick\nItem {}\n", encoding="utf-8")

            def lint(command, **_):
                report = Path(command[command.index("--json") + 1])
                self.assertIn("--required=warning", command)
                report.write_text(json.dumps({
                    "revision": 3,
                    "files": [] if omit_file else [{
                        "filename": str(source),
                        "warnings": warnings,
                    }],
                }), encoding="utf-8")
                return subprocess.CompletedProcess(command, returncode, "", "")

            with patch("check_qml_required.subprocess.run", side_effect=lint):
                return check_required("/fixture/qmllint", root)

    def test_required_warning_fails_even_with_zero_exit(self):
        _, failures, _ = self.run_lint([
            {"id": "required", "type": "warning", "line": 2, "message": "missing title"},
        ])
        self.assertRegex(failures[0], r"Fixture.qml:2: \[required\] missing title")

    def test_critical_syntax_diagnostic_fails(self):
        _, failures, _ = self.run_lint([
            {"id": "syntax", "type": "critical", "line": 2, "message": "unexpected token"},
        ], returncode=255)
        self.assertIn("[syntax]", failures[0])

    def test_unrelated_diagnostics_are_not_confused_with_missing_bindings(self):
        count, failures, imports = self.run_lint([
            {"id": "unqualified", "type": "warning"},
            {"id": "import", "type": "warning"},
        ])
        self.assertEqual((count, failures, imports), (1, [], 1))

    def test_refuses_incomplete_diagnostics(self):
        with self.assertRaisesRegex(RuntimeError, "未报告全部"):
            self.run_lint([], omit_file=True)

    def test_unexplained_tool_failure_is_not_accepted(self):
        with self.assertRaisesRegex(RuntimeError, "异常退出"):
            self.run_lint([], returncode=2)


if __name__ == "__main__":
    unittest.main()

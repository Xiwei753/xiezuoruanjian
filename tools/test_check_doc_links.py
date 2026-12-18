#!/usr/bin/env python3
"""Tests for check_doc_links.py legacy context whitelist logic.

Covers:
  - AGENTS.md: "document_handler.rs 已删除（legacy），不得恢复" → PASS
  - docs/foo.md: "请修改 SmoothCursor.qml" → FAIL
  - docs/foo.md: "SmoothCursor.qml 已删除，不得恢复" → PASS
  - docs/foo.md: "document_handler.rs is deprecated" → PASS
  - docs/foo.md: "apps/Linux_qt/src/document_handler.rs is deleted" → PASS
  - docs/foo.md: "EditorPage.qml is legacy, must not restore" → PASS
  - docs/foo.md: "Use EditorPage.qml for editing" → FAIL
  - AGENTS.md: "EditorPage.qml" (no keyword on same line) → PASS (AGENTS.md always passes)
  - docs/foo.md: "apps/Linux_qt/src/document_handler.rs" (no keyword) → FAIL
"""
import os
import sys
import tempfile
from contextlib import redirect_stdout
from io import StringIO
from pathlib import Path

# Import the module under test
sys.path.insert(0, os.path.dirname(__file__))
import check_doc_links as cdl


def test_is_legacy_context():
    """Test the is_legacy_context helper function."""
    # Condition A: AGENTS.md always passes
    assert cdl.is_legacy_context('AGENTS.md', 'some random line') is True
    assert cdl.is_legacy_context('path/to/AGENTS.md', 'some random line') is True

    # Condition B: keywords in line
    assert cdl.is_legacy_context('docs/foo.md', 'document_handler.rs 已删除（legacy），不得恢复') is True
    assert cdl.is_legacy_context('docs/foo.md', 'This is deleted') is True
    assert cdl.is_legacy_context('docs/foo.md', 'This is legacy') is True
    assert cdl.is_legacy_context('docs/foo.md', 'This is deprecated') is True
    assert cdl.is_legacy_context('docs/foo.md', 'must not restore this') is True
    assert cdl.is_legacy_context('docs/foo.md', 'This is 废弃') is True
    assert cdl.is_legacy_context('docs/foo.md', 'This is DELETED') is True  # case-insensitive
    assert cdl.is_legacy_context('docs/foo.md', 'This is LEGACY') is True  # case-insensitive

    # No keyword, not AGENTS.md
    assert cdl.is_legacy_context('docs/foo.md', '请修改 SmoothCursor.qml') is False
    assert cdl.is_legacy_context('docs/foo.md', 'Use EditorPage.qml for editing') is False
    assert cdl.is_legacy_context('README.md', 'document_handler.rs is important') is False


def _run_check_in_tmpdir(files):
    """Create a temp repo with the given files and run check_links.

    Returns (broken_count, output_lines).
    """
    fixtures = {
        'core/writer_core/src/facade.rs': '// real file\n',
        'Cargo.toml': '[workspace]\n',
        **files,
    }
    with tempfile.TemporaryDirectory(prefix='test_doc_links_') as tmpdir:
        for rel_path, content in fixtures.items():
            path = Path(tmpdir, rel_path)
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content, encoding='utf-8')
        with redirect_stdout(StringIO()) as capture:
            try:
                cdl.check_links(tmpdir)
            except SystemExit:
                pass
        output = capture.getvalue()
        return output.count('Broken '), output.splitlines()


def test_agents_md_legacy_pass():
    """AGENTS.md: 'document_handler.rs 已删除（legacy），不得恢复' → PASS"""
    broken, _ = _run_check_in_tmpdir({
        'AGENTS.md': '# Rules\n| document_handler.rs 已删除（legacy），不得恢复 |\n',
    })
    # Should not report document_handler.rs as broken (AGENTS.md context)
    # Note: there may be other broken references in the test content, but
    # document_handler.rs should NOT be among them
    assert broken == 0, f"Expected 0 broken references, got {broken}"


def test_docs_plain_reference_fail():
    """docs/foo.md: '请修改 SmoothCursor.qml' → FAIL"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\n请修改 SmoothCursor.qml\n',
    })
    assert broken >= 1, f"Expected >= 1 broken reference, got {broken}"
    found = any('SmoothCursor.qml' in line for line in output)
    assert found, "Expected SmoothCursor.qml to be reported as broken"


def test_docs_legacy_keyword_pass():
    """docs/foo.md: 'SmoothCursor.qml 已删除，不得恢复' → PASS"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\nSmoothCursor.qml 已删除，不得恢复\n',
    })
    # SmoothCursor.qml should NOT be reported as broken
    found = any('SmoothCursor.qml' in line for line in output)
    assert not found, "SmoothCursor.qml should NOT be reported as broken when legacy keyword present"


def test_docs_deprecated_keyword_pass():
    """docs/foo.md: 'document_handler.rs is deprecated' → PASS"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\ndocument_handler.rs is deprecated\n',
    })
    found = any('document_handler.rs' in line for line in output)
    assert not found, "document_handler.rs should NOT be reported as broken when deprecated keyword present"


def test_docs_legacy_path_with_keyword_pass():
    """docs/foo.md: 'apps/Linux_qt/src/document_handler.rs is deleted' → PASS"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\napps/Linux_qt/src/document_handler.rs is deleted\n',
    })
    found = any('document_handler.rs' in line for line in output)
    assert not found, "Legacy path should NOT be reported when deleted keyword present"


def test_docs_editor_page_legacy_pass():
    """docs/foo.md: 'EditorPage.qml is legacy, must not restore' → PASS"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\nEditorPage.qml is legacy, must not restore\n',
    })
    found = any('EditorPage.qml' in line for line in output)
    assert not found, "EditorPage.qml should NOT be reported as broken when legacy keyword present"


def test_docs_editor_page_plain_fail():
    """docs/foo.md: 'Use EditorPage.qml for editing' → FAIL"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\nUse EditorPage.qml for editing\n',
    })
    assert broken >= 1, f"Expected >= 1 broken reference, got {broken}"
    found = any('EditorPage.qml' in line for line in output)
    assert found, "EditorPage.qml should be reported as broken without legacy keyword"


def test_agents_md_always_pass():
    """AGENTS.md: 'EditorPage.qml' (no keyword on same line) → PASS (AGENTS.md always passes)"""
    broken, output = _run_check_in_tmpdir({
        'AGENTS.md': '# Rules\n| EditorPage.qml |\n',
    })
    found = any('EditorPage.qml' in line for line in output)
    assert not found, "EditorPage.qml in AGENTS.md should NOT be reported as broken"


def test_docs_legacy_path_no_keyword_fail():
    """docs/foo.md: 'apps/Linux_qt/src/document_handler.rs' (no keyword) → FAIL"""
    broken, output = _run_check_in_tmpdir({
        'docs/foo.md': '# Guide\nSee apps/Linux_qt/src/document_handler.rs for details\n',
    })
    assert broken >= 1, f"Expected >= 1 broken reference, got {broken}"
    found = any('document_handler.rs' in line for line in output)
    assert found, "Legacy path without keyword should be reported as broken"


# ── Forbidden phrase tests ──

def test_forbidden_phrase_in_normal_doc_fails():
    """Normal doc with forbidden phrase should be reported"""
    broken, output = _run_check_in_tmpdir({
        'docs/guide.md': '# Guide\nUse DocumentHandler for editing\n',
    })
    # Should report a forbidden phrase (check for the error line, not the summary)
    found = any('Forbidden phrase in ' in line for line in output)
    assert found, "DocumentHandler in normal doc should be reported as forbidden phrase"


def test_forbidden_phrase_in_agents_md_passes():
    """AGENTS.md with forbidden phrase should pass (AGENTS.md is always allowed)"""
    broken, output = _run_check_in_tmpdir({
        'AGENTS.md': '# Rules\n| DocumentHandler | 已删除（legacy），不得恢复 |\n',
    })
    # AGENTS.md is always allowed for forbidden phrases (check for the error line, not the summary)
    found = any('Forbidden phrase in ' in line for line in output)
    assert not found, "Forbidden phrase in AGENTS.md should NOT be reported"


def test_forbidden_phrase_with_legacy_keyword_passes():
    """Doc with forbidden phrase + legacy keyword on same line should pass"""
    broken, output = _run_check_in_tmpdir({
        'docs/guide.md': '# Guide\nDocumentHandler is deprecated and deleted\n',
    })
    # Legacy keyword on same line should allow the forbidden phrase (check for the error line, not the summary)
    found = any('Forbidden phrase in ' in line for line in output)
    assert not found, "Forbidden phrase with legacy keyword should NOT be reported"


def test_forbidden_code_pattern_in_qml_fails():
    """QML file with DocumentHandler should be reported"""
    _, output = _run_check_in_tmpdir({
        'apps/desktop/qml/Test.qml': 'import QtQuick 2.0\nDocumentHandler {\n}\n',
    })
    assert any('Forbidden code pattern in ' in line for line in output)


def test_qml_identifiers_use_boundaries():
    """A property name containing SmoothCursor is allowed; the type is not."""
    _, output = _run_check_in_tmpdir({
        'apps/Linux_qt/qml/Test.qml': (
            'property bool editorSmoothCursorEnabled: true\n'
            'SmoothCursor {}\n'
        ),
    })
    findings = [line for line in output if line.startswith('Forbidden code pattern')]
    assert len(findings) == 1 and findings[0].endswith('Test.qml:2:'), findings


def test_relative_links_are_checked_once():
    """Relative link destinations use the Markdown file's directory."""
    broken, output = _run_check_in_tmpdir({
        'apps/windows/qt/README.md': (
            '[Valid](<scripts/setup guide.md#start> "title")\n'
            '[Broken](scripts/missing.md#start)\n'
            'Alternate spelling: scripts/setup.ps1\n'
        ),
        'apps/windows/qt/scripts/setup guide.md': '# Start\n',
        'apps/windows/qt/scripts/setup.ps1': '',
    })
    assert broken == 1, output
    assert any('Broken link in ' in line for line in output), output


def test_link_labels_and_external_urls_are_not_repo_paths():
    broken, output = _run_check_in_tmpdir({
        'docs/guide.md': (
            '[serde.rs](https://example.com/tools/remote.rs)\n'
            'See https://example.com/docs/spec.md and <https://example.com/core/tool.rs>.\n'
            '[docs/old.md](../Cargo.toml)\n'
        ),
    })
    assert broken == 0, output


def test_inline_repo_glob_matches_existing_paths():
    broken, output = _run_check_in_tmpdir({
        'AGENTS.md': 'Use tools/build_*.sh, not tools/nonexistent_*.sh.\n',
        'tools/build_harmony.sh': '',
    })
    assert broken == 1, output
    assert any("Reference: 'tools/nonexistent_*.sh'" in line for line in output), output


def test_vendor_sources_are_not_scanned():
    broken, output = _run_check_in_tmpdir({
        'README.md': '[Vendor manual](third_party/example/README.md)\n',
        'third_party/example/README.md': 'Use DocumentHandler and [missing](missing.md)\n',
        'third_party/example/Test.qml': 'SmoothCursor {}\n',
    })
    assert broken == 0, output
    assert not any(line.startswith('Forbidden ') for line in output), output


def test_generated_model_filenames_are_only_allowed_as_prose_in_model_docs():
    broken, output = _run_check_in_tmpdir({
        'packaging/correction/README.md': (
            'Downloaded tokenizer.json and config.json.\n'
            '[Actually missing](config.json)\n'
        ),
        'docs/other.md': 'Missing config.json.\n',
    })
    assert broken == 2, output
    assert any('Broken link in packaging/correction/README.md:' in line for line in output), output
    assert any('Broken filename reference in docs/other.md:' in line for line in output), output


def test_link_regex_supports_nested_labels_and_avoids_backtracking():
    """Nested image labels still match; repeated bracket text must stay linear."""
    matches = cdl.LINK_REGEX.findall('[![alt](image.png)](docs/guide.md)')
    assert matches == [('![alt](image.png)', 'docs/guide.md')], matches
    assert cdl.LINK_REGEX.findall('[' + '[]()' * 40 + '] trailing') == []


def test_skill_installed_script_path_whitelisted():
    """DevEco skill 安装的 scripts/connect-api-cli.js 引用不应判为断链"""
    _, output = _run_check_in_tmpdir({
        'docs/harmonyos/DEVECO_CLI.md': (
            '# CLI\n'
            '本仓库由 DevEco skill 安装的 '
            '`hmos-connect-api-cli-skill/scripts/connect-api-cli.js`；\n'
        ),
    })
    found = any('Broken path reference' in line for line in output)
    assert not found, "skill 安装的脚本路径不应被报告为断链"


def test_runtime_file_allowance_is_scoped_and_does_not_hide_bad_links():
    """Runtime names in prose are valid only in the owning docs, not as links."""
    doc = 'core/writer_core/src/settings/README.md'
    broken, _ = _run_check_in_tmpdir({doc: '设备信息落盘到 `device/current_device.json`。'})
    assert broken == 0
    broken, output = _run_check_in_tmpdir({
        doc: '设备信息落盘到 `device/current_device.json`。[坏链接](current_device.json)',
        'docs/another.md': '修改源文件 `current_device.json`。',
    })
    assert broken == 2, output
    assert any(f'Broken link in {doc}' in line for line in output)
    assert any('Broken filename reference in docs/another.md' in line for line in output)


def main():
    tests = [
        test_is_legacy_context,
        test_agents_md_legacy_pass,
        test_docs_plain_reference_fail,
        test_docs_legacy_keyword_pass,
        test_docs_deprecated_keyword_pass,
        test_docs_legacy_path_with_keyword_pass,
        test_docs_editor_page_legacy_pass,
        test_docs_editor_page_plain_fail,
        test_agents_md_always_pass,
        test_docs_legacy_path_no_keyword_fail,
        test_forbidden_phrase_in_normal_doc_fails,
        test_forbidden_phrase_in_agents_md_passes,
        test_forbidden_phrase_with_legacy_keyword_passes,
        test_forbidden_code_pattern_in_qml_fails,
        test_qml_identifiers_use_boundaries,
        test_relative_links_are_checked_once,
        test_link_labels_and_external_urls_are_not_repo_paths,
        test_inline_repo_glob_matches_existing_paths,
        test_vendor_sources_are_not_scanned,
        test_generated_model_filenames_are_only_allowed_as_prose_in_model_docs,
        test_skill_installed_script_path_whitelisted,
        test_runtime_file_allowance_is_scoped_and_does_not_hide_bad_links,
        test_link_regex_supports_nested_labels_and_avoids_backtracking,
    ]

    passed = 0
    failed = 0
    for test in tests:
        name = test.__doc__ or test.__name__
        try:
            test()
            print(f"  PASS: {name}")
            passed += 1
        except AssertionError as e:
            print(f"  FAIL: {name}")
            print(f"        {e}")
            failed += 1
        except Exception as e:
            print(f"  ERROR: {name}")
            print(f"        {type(e).__name__}: {e}")
            failed += 1

    print(f"\n{passed} passed, {failed} failed out of {len(tests)} tests")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())

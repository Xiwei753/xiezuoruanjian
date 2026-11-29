#!/usr/bin/env python3
"""tools/test_check_qt_cxxqt_surface.py — CXX-Qt 迁移面守卫自测。

用 importlib 加载 tools/check_qt_cxxqt_surface.py，在临时目录里造最小仓库，
验证两类只在运行期/链接期才暴露的坑确实会被拦住：

1. 方法写进 `impl qobject::X` 却漏了 bridge 的 `#[qinvokable]` 声明；
2. 含 `#[cxx_qt::bridge]` 的文件没登记进 Linux/Windows 的
   `CxxQtBuilder::files([...])`。
"""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import unittest
from pathlib import Path


MODULE_PATH = Path(__file__).with_name("check_qt_cxxqt_surface.py")
SPEC = importlib.util.spec_from_file_location("check_qt_cxxqt_surface", MODULE_PATH)
assert SPEC is not None and SPEC.loader is not None
MODULE = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = MODULE
SPEC.loader.exec_module(MODULE)


BRIDGE = """#[cxx_qt::bridge]
pub mod qobject {
    extern "RustQt" {
        #[qobject]
        type FakeBackend = super::FakeBackendRust;

        #[qinvokable]
        fn declared_one(self: Pin<&mut FakeBackend>);

        #[qsignal]
        fn thing_changed(self: Pin<&mut FakeBackend>);
    }
}

impl qobject::FakeBackend {
    fn declared_one(mut self: Pin<&mut Self>) {}
}
"""

QML_CLEAN = """Item {
    function go() {
        fakeBackendRef.declared_one()
    }
    Connections {
        target: fakeBackendRef
        function onThing_changed() { console.log("changed") }
    }
}
"""

QML_GHOST = """Item {
    function go() {
        fakeBackendRef.hidden_two()
    }
}
"""

LINUX_BUILD = """fn main() {
    cxx_qt_build::CxxQtBuilder::new()
        .files(["src/backend/fake_backend.rs"])
        .build();
}
"""

WINDOWS_BUILD = """fn main() {
    cxx_qt_build::CxxQtBuilder::new()
        .files(["src/shared/backend/fake_backend.rs"])
        .build();
}
"""


class QtCxxQtSurfaceGuardTests(unittest.TestCase):
    def setUp(self) -> None:
        self._tmp = tempfile.TemporaryDirectory()
        self.root = Path(self._tmp.name)
        bridge = self.root / "apps/Linux_qt/src/backend/fake_backend.rs"
        bridge.parent.mkdir(parents=True)
        bridge.write_text(BRIDGE, encoding="utf-8")
        qml = self.root / "apps/Linux_qt/qml"
        qml.mkdir(parents=True)
        (qml / "Page.qml").write_text(QML_CLEAN, encoding="utf-8")
        (self.root / "apps/Linux_qt/build.rs").write_text(LINUX_BUILD, encoding="utf-8")
        windows = self.root / "apps/windows/qt"
        windows.mkdir(parents=True)
        (windows / "build.rs").write_text(WINDOWS_BUILD, encoding="utf-8")

    def tearDown(self) -> None:
        self._tmp.cleanup()

    def test_passes_on_clean_fixture(self) -> None:
        self.assertEqual(MODULE.check(self.root), [])

    def test_flags_impl_method_without_qinvokable(self) -> None:
        (self.root / "apps/Linux_qt/qml/Page.qml").write_text(QML_GHOST, encoding="utf-8")
        problems = MODULE.check(self.root)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("hidden_two", problems[0])

    def test_flags_missing_windows_build_registration(self) -> None:
        (self.root / "apps/windows/qt/build.rs").write_text(
            LINUX_BUILD.replace("fake_backend.rs", "other.rs"), encoding="utf-8"
        )
        problems = MODULE.check(self.root)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("apps/windows/qt/build.rs", problems[0])

    def test_flags_stale_connections_handler(self) -> None:
        """信号被改名后 QML 的 handler 仍监听旧名（Issue #1072 评论 B6 的坑）。"""
        (self.root / "apps/Linux_qt/qml/Page.qml").write_text(
            QML_CLEAN.replace("onThing_changed", "onRenamed_changed"), encoding="utf-8"
        )
        problems = MODULE.check(self.root)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("renamed_changed", problems[0])

    def test_flags_legacy_binding_in_migrated_file(self) -> None:
        """迁到 CXX-Qt 的文件里又出现 qt_method! 时守卫必须报错。"""
        bridge = self.root / "apps/Linux_qt/src/backend/fake_backend.rs"
        bridge.write_text(
            BRIDGE + "\nfn legacy_marker() { qt_method!(fn(&mut self)); }\n",
            encoding="utf-8",
        )
        problems = MODULE.check(self.root)
        self.assertTrue(any("旧绑定" in problem for problem in problems), problems)

    def test_flags_qml_member_missing_entirely(self) -> None:
        (self.root / "apps/Linux_qt/qml/Page.qml").write_text(
            QML_GHOST.replace("hidden_two", "no_such_member"), encoding="utf-8"
        )
        problems = MODULE.check(self.root)
        self.assertEqual(len(problems), 1, problems)
        self.assertIn("no_such_member", problems[0])


if __name__ == "__main__":
    unittest.main()

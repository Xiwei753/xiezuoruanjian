//! Temporary Windows runner probe: synthetic chapter, production editor event filter,
//! native WM_KEYDOWN and separate durable Core checkpoint.

use crate::editor::input::install_event_filter;
use crate::sujian_editor_item::SujianEditorItem;
use cpp::cpp;
use qmetaobject::QString;
use std::{ffi::c_void, path::Path};
use writer_core::api::WriterCoreApi;
use writer_core::storage::{ensure_workspace_repo, git_repo_layout::GitRepoLayout};

cpp! {{
    #include <QCoreApplication>
    #include <QQuickItem>
    #include <QQuickWindow>
    #include <windows.h>
}}

struct Surface {
    window: *mut c_void,
    item: *mut c_void,
}

impl Surface {
    fn new(editor: &mut SujianEditorItem) -> Self {
        // The QQuickWindow owns the item; both are created and dropped on Qt's GUI thread.
        let window = cpp!(unsafe [] -> *mut c_void as "QQuickWindow*" {
            auto *window = new QQuickWindow();
            window->resize(640, 400);
            return window;
        });
        let item = cpp!(unsafe [window as "QQuickWindow*"] -> *mut c_void as "QQuickItem*" {
            auto *item = new QQuickItem(window->contentItem());
            item->setWidth(640);
            item->setHeight(400);
            return item;
        });
        install_event_filter(item, (editor as *mut SujianEditorItem).cast());
        cpp!(unsafe [window as "QQuickWindow*", item as "QQuickItem*"] {
            window->show();
            window->requestActivate();
            item->forceActiveFocus();
            QCoreApplication::processEvents();
        });
        Self { window, item }
    }

    fn key(&self, virtual_key: u32) -> Result<(), String> {
        let window = self.window;
        let item = self.item;
        let sent = cpp!(unsafe [
            window as "QQuickWindow*", item as "QQuickItem*", virtual_key as "unsigned int"
        ] -> bool as "bool" {
            if (!item->hasActiveFocus()) return false;
            const auto hwnd = reinterpret_cast<HWND>(window->winId());
            const auto scan = MapVirtualKeyW(virtual_key, MAPVK_VK_TO_VSC);
            const LPARAM bits = 1 | (static_cast<LPARAM>(scan) << 16)
                | (virtual_key == VK_DELETE ? (1L << 24) : 0);
            SendMessageW(hwnd, WM_KEYDOWN, virtual_key, bits);
            SendMessageW(hwnd, WM_KEYUP, virtual_key, bits | 0xC0000000);
            QCoreApplication::processEvents();
            return true;
        });
        sent.then_some(()).ok_or_else(|| "fixture editor did not acquire focus".to_string())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        let window = self.window;
        cpp!(unsafe [window as "QQuickWindow*"] { delete window; });
    }
}

pub(super) fn run(root: &Path) -> Result<(), String> {
    writer_core::storage::git_runtime::ensure_initialized().map_err(|e| e.to_string())?;
    std::fs::create_dir(root).map_err(|e| format!("create fresh fixture: {e}"))?;
    let projects = root.join("projects");
    std::fs::create_dir(&projects).map_err(|e| e.to_string())?;
    ensure_workspace_repo(&GitRepoLayout::new(root.to_path_buf())).map_err(|e| e.to_string())?;
    let api = WriterCoreApi::new(root, &projects);
    let project = api.create_project("Windows synthetic work").map_err(|e| e.to_string())?.id;
    let volume = api.create_volume(&project, "Fixture volume").map_err(|e| e.to_string())?.id;
    let chapter = api.create_chapter(&project, &volume, "Fixture chapter").map_err(|e| e.to_string())?.id;
    let body = "甲乙丙丁";
    api.save_chapter_content(&project, &volume, &chapter, body).map_err(|e| e.to_string())?;
    let base = api.read_chapter_version(&project, &volume, &chapter).map_err(|e| e.to_string())?;

    let mut editor = SujianEditorItem::default();
    editor.set_editor_enabled(true);
    editor.set_typing_animation_enabled(false);
    editor.set_plain_text(QString::from(body));
    assert!(editor.set_cursor_position_chars(1));
    let surface = Surface::new(&mut editor);
    surface.key(0x2e)?; // VK_DELETE: remove the character to the right.
    let actual = editor.get_plain_text().to_string();
    if actual != "甲丙丁" {
        return Err(format!("VK_DELETE did not produce the expected text: {actual:?}"));
    }
    eprintln!("DELETE_KEY_OK");
    assert!(editor.set_cursor_position_chars(3));
    surface.key(0x08)?; // VK_BACK: remove the character to the left.
    let actual = editor.get_plain_text().to_string();
    if actual != "甲丙" {
        return Err(format!("VK_BACK did not produce the expected text: {actual:?}"));
    }
    eprintln!("BACKSPACE_KEY_OK");
    api.save_chapter_content_versioned(
        &project, &volume, &chapter, &actual, Some(base), Some(body.to_string()),
    ).map_err(|e| format!("Core versioned save: {e}"))?;
    drop(api);
    let reopened = WriterCoreApi::new(root, &projects);
    let committed = reopened.open_chapter(&project, &volume, &chapter)
        .map_err(|e| format!("Core reopen: {e}"))?.content;
    if committed != actual {
        return Err(format!("Core reopen returned unexpected text: {committed:?}"));
    }
    eprintln!("DELETE_CORE_SAVE_REOPEN_OK");
    Ok(())
}

//! GPUI tests: an item with nothing to read shows the picture the list shows for it (a program's
//! own icon, a shortcut's), not the theme's generic page — in the preview pane and in Quick Look.

use super::*;
use crate::explorer::PreviewBody;
use crate::settings::SettingsStore;

/// Redraws until the icon under `selector` is drawn, or fails: the shell reads it on a background
/// thread, so it arrives a frame or more after the preview.
fn draw_until_icon(cx: &mut VisualTestContext, selector: &'static str, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        if cx.debug_bounds(selector).is_some() {
            return;
        }
        assert!(Instant::now() < deadline, "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn nothing_previewed(name: &'static str) -> impl Fn(&Explorer, &App) -> bool {
    move |v: &Explorer, cx: &App| {
        v.preview.read(cx).shown().is_some_and(|p| {
            p.entry.name.as_ref() == name && matches!(p.body, PreviewBody::Nothing)
        })
    }
}

/// A program and a shortcut have nothing to read: the pane's title and its frame show the icon the
/// list has for each (the shell's own, per file), where the theme's page would stand otherwise;
/// Quick Look's empty card too.
#[gpui::test]
fn files_with_nothing_to_read_show_their_list_icon(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\p",
        vec![file("app.exe", 1024), file("shortcut.lnk", 1200)],
    );
    fs.set_content(Path::new(r"C:\p\app.exe"), vec![0u8; 1024]);
    fs.set_content(Path::new(r"C:\p\shortcut.lnk"), vec![0u8; 1200]);
    let shell = Arc::new(FakeShell::default());
    let (view, cx) = setup(cx, fs, Arc::clone(&shell), r"C:\p");
    wait_until(cx, &view, "load", loaded(r"C:\p"));
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(900.)));
    cx.update(|_, cx| crate::prefs::set_preview_width(Some(gpui::px(360.)), cx));
    // In the settings too: saving anything there syncs the pane from them.
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |s, cx| s.update(|st| st.preview_pane = true, cx));
    });
    view.update(cx, |v, cx| {
        v.display.preview_pane = true;
        cx.notify();
    });

    // The program: the pane takes its own icon (asked of the shell for this file) once it loads.
    cx.simulate_keystrokes("down");
    wait_until_app(cx, &view, "app.exe", nothing_previewed("app.exe"));
    draw_until_icon(cx, "preview-file-icon", "the program's own icon");
    assert!(
        shell.icons.lock().iter().any(|p| p.ends_with("app.exe")),
        "the icon is the file's, from the shell"
    );

    // Quick Look's empty card shows it too.
    cx.simulate_keystrokes("space");
    wait_until_app(cx, &view, "Quick Look", |v, _| v.quick_look.open);
    draw_until_icon(cx, "quick-look-file-icon", "the card's own icon");
    cx.simulate_keystrokes("space");

    // The shortcut, the item in the report: its icon is its own too.
    cx.simulate_keystrokes("down");
    wait_until_app(cx, &view, "shortcut.lnk", nothing_previewed("shortcut.lnk"));
    draw_until_icon(cx, "preview-file-icon", "the shortcut's own icon");
    assert!(
        shell
            .icons
            .lock()
            .iter()
            .any(|p| p.ends_with("shortcut.lnk")),
        "the shortcut's icon is its own, from the shell"
    );
}

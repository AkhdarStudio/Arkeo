//! "Open PDFs in Arkeo" (`arkeo_core::pdf_viewer`): keeps Arkeo's entry in Windows' "Open with"
//! list in step with the setting, on a thread of its own.
//!
//! The registry work is Arkeo's own: `HKCU\Software\Classes` only, through the same
//! [`Registry`](arkeo_core::folder_handler::Registry) the folder handler uses, which refuses every
//! key outside it. Like the folder handler, nothing happens in a portable copy or where a live
//! check or a test asks the shell to be left alone.

use std::path::Path;

use arkeo_core::pdf_viewer;
use gpui::{App, Entity};

use crate::settings::SettingsStore;

/// Makes the registry say what `wanted` asks: Arkeo in "Open with" for PDFs, or nothing of Arkeo's
/// there. Blocking (it is called on a thread of its own); safe to repeat.
fn sync(wanted: bool, exe: &Path) {
    if wanted {
        match pdf_viewer::install(&super::registry::UserRegistry, exe) {
            Ok(0) => log::debug!("pdf viewer: already in Open with"),
            Ok(written) => log::info!("pdf viewer: in Open with for PDFs ({written} values)"),
            Err(err) => log::warn!("pdf viewer: registration failed: {err}"),
        }
    } else {
        match pdf_viewer::remove(&super::registry::UserRegistry, exe) {
            Ok(()) => log::debug!("pdf viewer: not in Open with"),
            Err(err) => log::warn!("pdf viewer: removing the registration failed: {err}"),
        }
    }
}

/// Follows the setting for the rest of the run; the registry work happens on its own thread and
/// only the latest wish counts. At startup with the setting on, an entry this exe moved away from
/// is repaired; with it off, a leftover one is removed.
pub(crate) fn follow_setting(store: &Entity<SettingsStore>, cx: &mut App) {
    // A portable copy leaves the registry alone, even to undo.
    if crate::paths::is_portable() {
        log::info!("portable: no PDF viewer registration");
        return;
    }
    if !super::folder_handler::shell_allowed() {
        log::info!("pdf viewer: disabled by the environment");
        return;
    }
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let (tx, rx) = flume::unbounded::<bool>();
    crate::platform::spawn_thread("pdf-viewer-registration", move || {
        while let Ok(mut wanted) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                wanted = newer;
            }
            sync(wanted, &exe);
        }
    });
    let mut applied: Option<bool> = None;
    let mut follow = move |store: &SettingsStore| {
        // Before settings load the values are defaults.
        if !store.loaded {
            return;
        }
        let wanted = store.settings.pdf_open_with;
        if applied.replace(wanted) != Some(wanted) {
            let _ = tx.send(wanted);
        }
    };
    follow(store.read(cx));
    cx.observe(store, move |store, cx| follow(store.read(cx)))
        .detach();
}

/// Takes Arkeo out of "Open with" for PDFs (the uninstaller's step). Blocking.
pub(crate) fn unregister() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    sync(false, &exe);
}

/// Whether Arkeo is in "Open with" for PDFs now, and where its command points (read only, for a
/// bug report). Reads the registry.
pub(crate) fn describe() -> Option<String> {
    let exe = std::env::current_exe().ok()?;
    let there = pdf_viewer::installed(&super::registry::UserRegistry, &exe);
    Some(format!("- PDF viewer in Open with: {there}"))
}

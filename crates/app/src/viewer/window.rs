//! Opening the viewer's window: how big it starts, and the one window per document.

use std::path::{Path, PathBuf};

use gpui::{
    App, Bounds, Size, TitlebarOptions, WindowBounds, WindowHandle, WindowOptions, prelude::*, px,
    size,
};

use super::Viewer;
use crate::explorer::Services;
use crate::theme;

/// The window it starts as (at 100%): a page at a comfortable width.
const WIDTH: f32 = 900.;
const HEIGHT: f32 = 1000.;
/// The smallest it goes.
const MIN: f32 = 420.;
/// How much of the screen it leaves free around itself.
const SCREEN_MARGIN: f32 = 64.;

/// Opens `path` in a viewer window (a document already open comes forward instead).
pub(crate) fn open(
    services: Services,
    path: PathBuf,
    cx: &mut App,
) -> Option<WindowHandle<Viewer>> {
    if let Some(open) = find(&path, cx) {
        show(open, cx);
        return Some(open);
    }
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let title = super::title(&name);
    let bounds = Bounds::centered(None, start_size(cx), cx);
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            // Like the main window: the title bar is drawn by us.
            titlebar: Some(TitlebarOptions {
                title: Some(title.into()),
                appears_transparent: true,
                ..Default::default()
            }),
            focus: true,
            window_min_size: Some(size(theme::scaled_px(MIN), theme::scaled_px(MIN))),
            window_background: if theme::mica() {
                gpui::WindowBackgroundAppearance::MicaBackdrop
            } else {
                gpui::WindowBackgroundAppearance::Opaque
            },
            ..Default::default()
        },
        move |window, cx| {
            // Pinned from its taskbar button, it starts Arkeo too (#589).
            if let Some(hwnd) = crate::shell::window_ref(window) {
                crate::platform::sys::label_app_window(hwnd);
            }
            cx.new(|cx| Viewer::new(services, path, window, cx))
        },
    );
    match opened {
        Ok(handle) => {
            cx.activate(true);
            Some(handle)
        }
        Err(err) => {
            log::error!("cannot open the PDF viewer window: {err:#}");
            None
        }
    }
}

/// The window's starting size: a page's, but never more than the screen leaves room for.
fn start_size(cx: &App) -> Size<gpui::Pixels> {
    let mut start = size(theme::scaled_px(WIDTH), theme::scaled_px(HEIGHT));
    if let Some(screen) = cx.primary_display().map(|d| d.visible_bounds().size) {
        start.width = start.width.min(screen.width - px(SCREEN_MARGIN));
        start.height = start.height.min(screen.height - px(SCREEN_MARGIN * 2.));
    }
    start
}

/// A viewer window already showing `path`.
fn find(path: &Path, cx: &App) -> Option<WindowHandle<Viewer>> {
    cx.windows()
        .into_iter()
        .filter_map(|window| window.downcast::<Viewer>())
        .find(|handle| {
            handle
                .read_with(cx, |viewer, _| viewer.shows(path))
                .unwrap_or(false)
        })
}

/// Brings a window to the front, as Windows would for the program the file was opened with.
fn show(handle: WindowHandle<Viewer>, cx: &mut App) {
    let _ = handle.update(cx, |_, window, _| window.activate_window());
    cx.activate(true);
}

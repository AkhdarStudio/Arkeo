//! The PDF viewer window: one document in a window of its own, for reading without the file
//! manager around it (and what Windows' "Open with" starts: `arkeo_core::pdf_viewer`).
//!
//! Every page sits in one column of the same width, scrolled through; only the slots in view are
//! built. Pages are rendered by Windows itself (`Shell::render_pdf`, `platform/src/windows/pdf.rs`)
//! on background threads, two at a time, at the size the window draws them: the pages in view and
//! one on each side are kept, and the pixels of the pages scrolled away are freed. A document of
//! five pages and one of five hundred cost the same.
//!
//! Keys (the window has the focus itself, so they work wherever the pointer is): Up and Down scroll
//! most of a screen, Page Up, Page Down and Left and Right turn a page, Home and End go to the
//! first and the last, Ctrl+= and Ctrl+- zoom (Ctrl+0 fits the width, Ctrl+1 the page), and Ctrl+W
//! or Escape closes.

use std::cell::Cell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, Context, FocusHandle, Focusable, KeyBinding, Pixels, RenderImage, SharedString, Size,
    UniformListScrollHandle, Window, actions, point, px, size,
};
use rust_i18n::t;

use crate::explorer::Services;

mod render;
mod window;

pub(crate) use window::open;

actions!(
    viewer,
    [
        /// Ctrl+W or Escape: closes the window.
        CloseViewer,
        /// Ctrl+=: a step larger.
        ZoomIn,
        /// Ctrl+-: a step smaller.
        ZoomOut,
        /// Ctrl+0: the window's width.
        FitWidth,
        /// Ctrl+1: the whole page.
        FitPage,
        /// Page Down, Right: the page after.
        NextPage,
        /// Page Up, Left: the page before.
        PrevPage,
        /// Home: the first page of the document.
        FirstPage,
        /// End: the last page of the document.
        LastPage,
        /// Up: most of a screen back.
        ScrollUp,
        /// Down: most of a screen on.
        ScrollDown
    ]
);

/// The window's key context (`bind_keys`), so its keys are its own.
const CONTEXT: &str = "PdfViewer";

/// How much of the window Up and Down move.
const SCREEN_STEP: f32 = 0.85;
/// The shape assumed before the first page arrives (A4).
const A4: f32 = 1.414;
/// One zoom step, and how far it goes either way (over the fitted size).
const ZOOM_STEP: f32 = 1.25;
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 3.;

pub(crate) fn bind_keys(cx: &mut App) {
    let key = Some(CONTEXT);
    cx.bind_keys([
        KeyBinding::new("ctrl-w", CloseViewer, key),
        KeyBinding::new("escape", CloseViewer, key),
        KeyBinding::new("ctrl-=", ZoomIn, key),
        KeyBinding::new("ctrl--", ZoomOut, key),
        KeyBinding::new("ctrl-0", FitWidth, key),
        KeyBinding::new("ctrl-1", FitPage, key),
        KeyBinding::new("pagedown", NextPage, key),
        KeyBinding::new("right", NextPage, key),
        KeyBinding::new("pageup", PrevPage, key),
        KeyBinding::new("left", PrevPage, key),
        KeyBinding::new("home", FirstPage, key),
        KeyBinding::new("end", LastPage, key),
        KeyBinding::new("up", ScrollUp, key),
        KeyBinding::new("down", ScrollDown, key),
    ]);
}

/// Whether a path is a PDF, whatever the case of its extension.
#[must_use]
pub(crate) fn is_pdf(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

/// A page rendered and ready to draw: its pixels, and the page's shape.
pub(crate) struct Page {
    image: Arc<RenderImage>,
    width: u32,
    height: u32,
}

/// What a background render brings back.
struct Rendered {
    /// The page (0-based).
    page: u32,
    /// The box, in device pixels, it was rendered for.
    target: (u32, u32),
    /// `None`: it didn't render.
    image: Option<Page>,
    /// Pages in the document (0 when it could not be opened).
    pages: u32,
}

/// How a page is fitted before the zoom: to the window's width, or whole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fit {
    Width,
    Page,
}

/// A PDF in a window.
pub(crate) struct Viewer {
    services: Services,
    path: PathBuf,
    /// The file's name, for the title bar.
    name: SharedString,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
    /// The scrollbar's thumb while it is dragged (`scrollbar::scrollbar`).
    scrollbar: crate::scrollbar::ScrollbarDrag,
    /// Pages rendered and kept, with the box each was rendered for: after a resize or a zoom the
    /// older one stands in, drawn scaled, until the page comes again.
    kept: Vec<(u32, (u32, u32), Page)>,
    /// Pages being rendered, with their box.
    pending: Vec<(u32, (u32, u32))>,
    /// Pages that didn't render at all.
    failed: Vec<u32>,
    /// The document's pages, and the shape of a page (height over width): both from the first
    /// page that rendered.
    pages: u32,
    aspect: Option<f32>,
    /// The box the pages were last asked for, and the pages the last frame showed.
    target: (u32, u32),
    visible: Range<u32>,
    /// The window's page area on the last frame, and the page nearest its middle: what the keys
    /// scroll by and the bar names.
    area: Cell<Size<Pixels>>,
    shown: Cell<u32>,
    zoom: f32,
    fit: Fit,
    /// What went wrong opening the document, shown instead of the pages.
    error: Option<SharedString>,
    /// Where the renders report back.
    tx: flume::Sender<Rendered>,
}

impl Focusable for Viewer {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Viewer {
    pub(crate) fn new(
        services: Services,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // Light or dark, the accent and the material, as the main window has them.
        crate::workspace::apply_theme(window, cx);
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let (tx, rx) = flume::unbounded::<Rendered>();
        let mut this = Self {
            services,
            path,
            name: name.into(),
            focus,
            scroll: UniformListScrollHandle::new(),
            scrollbar: crate::scrollbar::ScrollbarDrag::default(),
            kept: Vec::new(),
            pending: Vec::new(),
            failed: Vec::new(),
            pages: 0,
            aspect: None,
            target: (0, 0),
            visible: 0..0,
            area: Cell::new(size(px(0.), px(0.))),
            shown: Cell::new(0),
            zoom: 1.,
            fit: Fit::Width,
            error: None,
            tx,
        };
        // The light and the accent again when the system's change.
        cx.observe_window_appearance(window, |_, window, cx| {
            crate::workspace::apply_theme(window, cx);
            window.refresh();
        })
        .detach();
        cx.spawn(async move |this, cx| {
            while let Ok(rendered) = rx.recv_async().await {
                if this
                    .update(cx, |this, cx| this.handle(rendered, cx))
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();
        // The first page, to learn the document's length and the shape of a page before the first
        // frame; the pages are asked for again at the size the window shows them.
        let first = opening_target(window);
        this.request(0, first);
        this
    }

    /// Whether this window shows `path`.
    pub(crate) fn shows(&self, path: &Path) -> bool {
        self.path.as_path() == path
    }

    /// Asks for one page at `target` on a background thread.
    fn request(&mut self, page: u32, target: (u32, u32)) {
        if self.pending.contains(&(page, target)) {
            return;
        }
        self.pending.push((page, target));
        let shell = Arc::clone(&self.services.shell);
        let path = self.path.clone();
        let tx = self.tx.clone();
        crate::explorer::spawn_thread("pdf-viewer-page", move || {
            let (image, pages) = match shell.render_pdf(&path, page, target) {
                Ok(render) => {
                    let (width, height, pages) =
                        (render.image.width, render.image.height, render.pages);
                    let image = crate::media::to_render_image(render.image).map(|image| Page {
                        image,
                        width,
                        height,
                    });
                    (image, pages)
                }
                Err(err) => {
                    log::info!(
                        "pdf viewer: page {} of {} failed: {err}",
                        page + 1,
                        path.display()
                    );
                    (None, 0)
                }
            };
            let _ = tx.send(Rendered {
                page,
                target,
                image,
                pages,
            });
        });
    }

    /// A page came back from its thread.
    fn handle(&mut self, rendered: Rendered, cx: &mut Context<Self>) {
        let Rendered {
            page,
            target,
            image,
            pages,
        } = rendered;
        self.pending.retain(|&(p, t)| (p, t) != (page, target));
        if pages > 0 {
            self.pages = pages;
        }
        match image {
            None => {
                if !self.failed.contains(&page) {
                    self.failed.push(page);
                }
                // Nothing at all opened: not a PDF this Windows can read.
                if self.pages == 0 && page == 0 {
                    self.error = Some(SharedString::from(t!("viewer.unreadable").into_owned()));
                }
            }
            Some(image) => {
                if self.aspect.is_none() {
                    self.aspect = Some(image.height as f32 / image.width.max(1) as f32);
                }
                // The same page at another size: the older pixels go.
                for (_, _, old) in self.kept.extract_if(.., |(p, _, _)| *p == page) {
                    crate::media::drop_image_later(old.image, cx);
                }
                self.kept.push((page, target, image));
                self.evict(cx);
            }
        }
        cx.notify();
    }

    /// The pages worth keeping: the ones in view and one on each side.
    fn keep(&self) -> Range<u32> {
        if self.visible.is_empty() {
            return 0..self.pages.min(2);
        }
        let start = self.visible.start.saturating_sub(1);
        start..(self.visible.end + 1).min(self.pages).max(start)
    }

    /// Whether `page` is rendered for the box the window asks for now.
    fn fresh(&self, page: u32) -> bool {
        self.kept
            .iter()
            .any(|(p, target, _)| *p == page && *target == self.target)
    }

    /// The best pixels for `page`: the ones rendered for the current box, or for an older one
    /// meanwhile.
    fn image(&self, page: u32) -> Option<&Page> {
        let mut found = self.kept.iter().filter(|(p, _, _)| *p == page);
        let first = found.next()?;
        Some(
            &std::iter::once(first)
                .chain(found)
                .find(|(_, target, _)| *target == self.target)
                .unwrap_or(first)
                .2,
        )
    }

    /// How many pages are worth keeping: [`render::MAX_KEPT`], or more when the window shows, and
    /// its neighbours make, more than that at once.
    fn cap(&self) -> usize {
        let keep = self.keep();
        let shown = keep.end.saturating_sub(keep.start) as usize;
        render::MAX_KEPT.max(shown + 2)
    }

    /// Frees the pages scrolled away from, and the farthest ones past [`Self::cap`].
    fn evict(&mut self, cx: &mut Context<Self>) {
        let keep = self.keep();
        let cap = self.cap();
        let mut gone: Vec<Page> = self
            .kept
            .extract_if(.., |(page, _, _)| !keep.contains(page))
            .map(|(_, _, page)| page)
            .collect();
        if self.kept.len() > cap {
            let middle = i64::from(self.visible.start + self.visible.end) / 2;
            self.kept
                .sort_by_key(|(page, _, _)| (i64::from(*page) - middle).abs());
            gone.extend(self.kept.drain(cap..).map(|(_, _, page)| page));
        }
        for page in gone {
            crate::media::drop_image_later(page.image, cx);
        }
    }

    /// Asks for the pages in view and their neighbours, a few at a time.
    fn request_near(&mut self, visible: Range<u32>, target: (u32, u32)) {
        let keep = self.keep();
        let wanted = (visible.start..visible.end)
            .chain(visible.end..keep.end)
            .chain((keep.start..visible.start).rev());
        for page in wanted {
            if self.pending.len() >= render::IN_FLIGHT {
                break;
            }
            if self.fresh(page)
                || self.failed.contains(&page)
                || self.pending.iter().any(|(p, _)| *p == page)
            {
                continue;
            }
            self.request(page, target);
        }
    }

    /// The page nearest the middle of the window, 0-based: what the bar names, and where the page
    /// keys count from.
    fn page_at_middle(&self, top: Pixels, area: Size<Pixels>, slot: Pixels) -> u32 {
        if self.pages == 0 {
            return 0;
        }
        let middle = (top + area.height / 2.).max(px(0.));
        let item = (slot + render::gap()).max(px(1.));
        let page = (f32::from(middle) / f32::from(item)).floor().max(0.) as u32;
        page.min(self.pages - 1)
    }

    // ───────────────────────────── Actions ─────────────────────────────

    // The listener `cx.listener(Self::close)` builds demands `&mut self`; the closing itself is
    // the window's.
    #[expect(
        clippy::unused_self,
        reason = "a listener's signature takes &mut self; closing belongs to the window"
    )]
    fn close(&mut self, _: &CloseViewer, window: &mut Window, _: &mut Context<Self>) {
        window.remove_window();
    }

    fn zoom_in(&mut self, _: &ZoomIn, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_step(ZOOM_STEP, cx);
    }

    fn zoom_out(&mut self, _: &ZoomOut, _: &mut Window, cx: &mut Context<Self>) {
        self.zoom_step(1. / ZOOM_STEP, cx);
    }

    fn fit_width(&mut self, _: &FitWidth, _: &mut Window, cx: &mut Context<Self>) {
        self.set_fit(Fit::Width, cx);
    }

    fn fit_page(&mut self, _: &FitPage, _: &mut Window, cx: &mut Context<Self>) {
        self.set_fit(Fit::Page, cx);
    }

    fn next_page(&mut self, _: &NextPage, _: &mut Window, cx: &mut Context<Self>) {
        self.step_page(1, cx);
    }

    fn prev_page(&mut self, _: &PrevPage, _: &mut Window, cx: &mut Context<Self>) {
        self.step_page(-1, cx);
    }

    fn first_page(&mut self, _: &FirstPage, _: &mut Window, cx: &mut Context<Self>) {
        self.go_to(0, cx);
    }

    fn last_page(&mut self, _: &LastPage, _: &mut Window, cx: &mut Context<Self>) {
        self.go_to(self.pages.saturating_sub(1), cx);
    }

    fn scroll_up(&mut self, _: &ScrollUp, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_by(-SCREEN_STEP, cx);
    }

    fn scroll_down(&mut self, _: &ScrollDown, _: &mut Window, cx: &mut Context<Self>) {
        self.scroll_by(SCREEN_STEP, cx);
    }

    /// "Zoom in" and "Zoom out" from the bar, `by` over 1.
    pub(crate) fn zoom_step(&mut self, by: f32, cx: &mut Context<Self>) {
        self.zoom = (self.zoom * by).clamp(ZOOM_MIN, ZOOM_MAX);
        cx.notify();
    }

    /// "Fit the width" or "Fit the page", back at 100%.
    pub(crate) fn set_fit(&mut self, fit: Fit, cx: &mut Context<Self>) {
        self.fit = fit;
        self.zoom = 1.;
        cx.notify();
    }

    /// The other fit, from the bar's button.
    pub(crate) fn toggle_fit(&mut self, cx: &mut Context<Self>) {
        let fit = match self.fit {
            Fit::Width => Fit::Page,
            Fit::Page => Fit::Width,
        };
        self.set_fit(fit, cx);
    }

    /// Moves `by` pages from the one in the middle of the window.
    fn step_page(&mut self, by: i64, cx: &mut Context<Self>) {
        if self.pages == 0 {
            return;
        }
        let now = i64::from(self.shown.get());
        let last = i64::from(self.pages) - 1;
        self.go_to(now.saturating_add(by).clamp(0, last) as u32, cx);
    }

    /// Puts `page` at the top of the window.
    pub(crate) fn go_to(&mut self, page: u32, cx: &mut Context<Self>) {
        if self.pages == 0 {
            return;
        }
        let page = page.min(self.pages - 1);
        self.scroll
            .scroll_to_item_strict(page as usize, gpui::ScrollStrategy::Top);
        self.shown.set(page);
        cx.notify();
    }

    /// Moves the pages `fraction` of the window's height, negative for back.
    fn scroll_by(&mut self, fraction: f32, cx: &mut Context<Self>) {
        let base = self.scroll.0.borrow().base_handle.clone();
        let offset = base.offset();
        let step = self.area.get().height * fraction;
        base.set_offset(point(offset.x, offset.y - step));
        cx.notify();
    }
}

/// The box the first page is rendered for: the window's page area as it is now, in device pixels.
fn opening_target(window: &Window) -> (u32, u32) {
    let viewport = window.viewport_size();
    let scale = window.scale_factor();
    let area = size(
        viewport.width,
        (viewport.height - render::bar_h()).max(px(0.)),
    );
    let slot = render::page_slot(area, A4, Fit::Width, 1.);
    (device(slot.width, scale), device(slot.height, scale))
}

/// Device pixels for a logical length.
pub(crate) fn device(value: Pixels, scale: f32) -> u32 {
    (f32::from(value) * scale).round().max(1.) as u32
}

/// The window's title: the file, then what it is open in.
pub(crate) fn title(name: &str) -> String {
    format!("{name} - {}", t!("viewer.window"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_pdf_files_open_here() {
        assert!(is_pdf(Path::new(r"C:\docs\Report.PDF")));
        assert!(is_pdf(Path::new("manual.pdf")));
        assert!(!is_pdf(Path::new(r"C:\docs\report.docx")));
        assert!(!is_pdf(Path::new(r"C:\docs\pdf")));
        assert!(!is_pdf(Path::new(r"C:\pdf\report")));
    }

    #[test]
    fn device_pixels_follow_the_scale() {
        assert_eq!(device(px(100.), 1.5), 150);
        assert_eq!(device(px(100.), 1.), 100);
        assert_eq!(device(px(0.), 1.), 1, "never a zero-sized render");
    }

    #[test]
    fn the_title_names_the_file_and_the_viewer() {
        // The locale is the process's (another test sets it): the shape, not the words.
        let title = title("report.pdf");
        assert!(
            title.starts_with("report.pdf - "),
            "the file first: {title}"
        );
        assert!(
            title.len() > "report.pdf - ".len(),
            "then the viewer: {title}"
        );
    }

    #[test]
    fn zoom_stays_between_its_ends() {
        // The steps the bar and the keys take, clamped at both ends.
        let mut zoom = 1.;
        for _ in 0..20 {
            zoom = (zoom * ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
        }
        assert_eq!(
            zoom.to_bits(),
            ZOOM_MAX.to_bits(),
            "no further than the end"
        );
        for _ in 0..40 {
            zoom = (zoom / ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
        }
        assert_eq!(zoom.to_bits(), ZOOM_MIN.to_bits(), "and no further back");
        const {
            assert!(ZOOM_MIN < 1. && 1. < ZOOM_MAX, "100% is inside the range");
        }
    }
}

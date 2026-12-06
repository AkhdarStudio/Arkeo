//! Drawing the viewer: the window's bar (the file's name, the page, the zoom, the window's
//! buttons) and the pages under it.

use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;

use gpui::{
    AnyElement, Context, IntoElement, ObjectFit, Pixels, Render, SharedString, Size, Window,
    WindowControlArea, div, img, prelude::*, px, size, svg, uniform_list,
};
use rust_i18n::t;

use super::{Fit, Page, Viewer, device};
use crate::assets::Icon;
use crate::components::{IconButton, IconButtonSize};
use crate::explorer::caption_buttons;
use crate::theme::{self, UiDirection as _, UiFont as _};
use crate::workspace::TooltipBelowExt as _;

/// The bar at the top: as tall as the window's own bars elsewhere.
pub(super) fn bar_h() -> Pixels {
    theme::h_bar()
}

/// The space below each page.
pub(super) fn gap() -> Pixels {
    theme::s_12()
}

/// Pages rendered at the same time.
pub(super) const IN_FLIGHT: usize = 2;
/// Most pages kept whatever the layout (a zoomed-out window fits many).
pub(super) const MAX_KEPT: usize = 8;
/// The room around the pages.
const MARGIN: f32 = 24.;
/// The narrowest a page is drawn, however far the zoom goes out.
const MIN_PAGE: f32 = 120.;

/// The box one page takes in a frame `area` shows: its shape, how it is fitted, and the zoom.
pub(crate) fn page_slot(area: Size<Pixels>, aspect: f32, fit: Fit, zoom: f32) -> Size<Pixels> {
    let margin = theme::scaled_px(MARGIN);
    let avail_w = (area.width - margin * 2.).max(px(MIN_PAGE));
    let avail_h = (area.height - margin * 2.).max(px(MIN_PAGE));
    // A page size Windows reports as nothing, or as a banner, still draws a page.
    let aspect = aspect.clamp(0.05, 20.);
    let base = match fit {
        Fit::Width => avail_w,
        Fit::Page => (avail_h / aspect).min(avail_w),
    };
    let width = (base * zoom).max(px(MIN_PAGE / 2.));
    size(width, width * aspect)
}

/// The slots `item_h` apart that a frame `frame_h` tall shows when scrolled `top` down.
fn in_view(top: Pixels, frame_h: Pixels, item_h: Pixels, pages: u32) -> Range<u32> {
    let (top, frame_h, item_h) = (
        f32::from(top),
        f32::from(frame_h),
        f32::from(item_h).max(1.),
    );
    let start = ((top / item_h).floor().max(0.) as u32).min(pages);
    let end = (((top + frame_h) / item_h).ceil().max(0.) as u32).clamp(start, pages);
    start..end
}

impl Render for Viewer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport = window.viewport_size();
        let area = size(viewport.width, (viewport.height - bar_h()).max(px(0.)));
        self.area.set(area);
        let scale = window.scale_factor();
        div()
            .id("pdf-viewer")
            .key_context(super::CONTEXT)
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::close))
            .on_action(cx.listener(Self::zoom_in))
            .on_action(cx.listener(Self::zoom_out))
            .on_action(cx.listener(Self::fit_width))
            .on_action(cx.listener(Self::fit_page))
            .on_action(cx.listener(Self::next_page))
            .on_action(cx.listener(Self::prev_page))
            .on_action(cx.listener(Self::first_page))
            .on_action(cx.listener(Self::last_page))
            .on_action(cx.listener(Self::scroll_up))
            .on_action(cx.listener(Self::scroll_down))
            .size_full()
            .flex()
            .flex_col()
            .bg(theme::frame())
            .ui_font()
            .ui_text()
            .text_size(theme::fs_13())
            .text_color(theme::text())
            .child(self.title_bar(window, cx))
            .child(self.pages(area, scale, cx))
    }
}

impl Viewer {
    /// The file's name over the pages, the page on screen, and the zoom; the window's buttons at
    /// the trailing end.
    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        div()
            .flex_none()
            .h(bar_h())
            .ui_row()
            .items_center()
            .child(
                div()
                    .id("viewer-titlebar")
                    .window_control_area(WindowControlArea::Drag)
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .px(theme::s_16())
                    .ui_row()
                    .items_center()
                    .gap(theme::s_8())
                    .child(
                        svg()
                            .path(Icon::FtPdf.path())
                            .size(theme::icon())
                            .flex_none()
                            .text_color(theme::text_muted()),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .truncate()
                            .text_size(theme::fs_13())
                            .text_color(theme::text_muted())
                            .child(self.name.clone()),
                    ),
            )
            .child(self.page_label())
            .child(self.zoom_controls(cx))
            .child(
                div()
                    .map(|d| {
                        if theme::is_rtl() {
                            d.pl(theme::s_8())
                        } else {
                            d.pr(theme::s_8())
                        }
                    })
                    .child(caption_buttons(window)),
            )
            .into_any_element()
    }

    /// "3 / 12": the page in the middle of the window, and how many the document has.
    fn page_label(&self) -> AnyElement {
        let pages = self.pages;
        let now = if pages == 0 {
            0
        } else {
            self.shown.get().min(pages - 1) + 1
        };
        div()
            .flex_none()
            .px(theme::s_8())
            .text_size(theme::fs_12())
            .text_color(theme::text_muted())
            .child(
                t!(
                    "viewer.page_of",
                    page = arkeo_core::format::format_count(now as usize),
                    pages = arkeo_core::format::format_count(pages as usize)
                )
                .into_owned(),
            )
            .into_any_element()
    }

    /// Zoom out, the zoom, zoom in, and the fitting the buttons switch.
    fn zoom_controls(&self, cx: &mut Context<Self>) -> AnyElement {
        let percent = format!("{}%", (self.zoom * 100.).round().clamp(1., 999.) as u32);
        let can_out = self.zoom > super::ZOOM_MIN;
        let can_in = self.zoom < super::ZOOM_MAX;
        let out_label = SharedString::from(t!("viewer.zoom_out").into_owned());
        let in_label = SharedString::from(t!("viewer.zoom_in").into_owned());
        let fit_label = SharedString::from(
            match self.fit {
                Fit::Width => t!("viewer.fit_page"),
                Fit::Page => t!("viewer.fit_width"),
            }
            .into_owned(),
        );
        div()
            .flex_none()
            .ui_row()
            .items_center()
            .gap(theme::s_2())
            .child(
                IconButton::new("viewer-zoom-out", Icon::ZoomOut, out_label.clone())
                    .size(IconButtonSize::Medium)
                    .quiet()
                    .disabled(!can_out)
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
                        this.zoom_step(1. / super::ZOOM_STEP, cx);
                    }))
                    .into_div()
                    .tooltip_below(out_label),
            )
            .child(
                div()
                    .w(px(44.))
                    .flex_none()
                    .text_center()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(percent),
            )
            .child(
                IconButton::new("viewer-zoom-in", Icon::ZoomIn, in_label.clone())
                    .size(IconButtonSize::Medium)
                    .quiet()
                    .disabled(!can_in)
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _, cx| {
                        this.zoom_step(super::ZOOM_STEP, cx);
                    }))
                    .into_div()
                    .tooltip_below(in_label),
            )
            .child(
                IconButton::new("viewer-fit", Icon::Dimensions, fit_label.clone())
                    .size(IconButtonSize::Medium)
                    .quiet()
                    .selected(self.fit == Fit::Page)
                    .on_click(cx.listener(|this, _: &gpui::ClickEvent, _, cx| this.toggle_fit(cx)))
                    .into_div()
                    .tooltip_below(fit_label),
            )
            .into_any_element()
    }

    /// The pages, scrolled through.
    fn pages(&mut self, area: Size<Pixels>, scale: f32, cx: &mut Context<Self>) -> AnyElement {
        if let Some(error) = self.error.clone() {
            return self.unreadable(error);
        }
        if self.pages == 0 {
            return opening(area);
        }
        let aspect = self.aspect.unwrap_or(super::A4);
        let slot = page_slot(area, aspect, self.fit, self.zoom);
        let target = (device(slot.width, scale), device(slot.height, scale));
        self.target = target;
        let base = self.scroll.0.borrow().base_handle.clone();
        let top = -base.offset().y;
        let visible = in_view(top, area.height, slot.height + gap(), self.pages);
        self.visible = visible.clone();
        self.shown.set(self.page_at_middle(top, area, slot.height));
        self.request_near(visible, target);
        // The pages scrolled away from go after this frame: the one being drawn can't.
        let keep = self.keep();
        let stray = self.kept.len() > self.cap()
            || self.kept.iter().any(|(page, _, _)| !keep.contains(page));
        if stray {
            let this = cx.entity();
            cx.defer(move |cx| this.update(cx, Self::evict));
        }
        let (width, height) = (slot.width, slot.height);
        let list = uniform_list(
            "viewer-pages",
            self.pages as usize,
            cx.processor(move |this, range: Range<usize>, _window, _cx| {
                this.rows(range, width, height)
            }),
        )
        .track_scroll(&self.scroll)
        .size_full();
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .bg(theme::stage())
            .debug_selector(|| "viewer-stage".to_owned())
            .child(list)
            .child(crate::scrollbar::scrollbar(
                base,
                Rc::clone(&self.scrollbar),
            ))
            .into_any_element()
    }

    /// The slots the list builds: each page centered, or a sheet of its size while it renders.
    fn rows(&self, range: Range<usize>, width: Pixels, height: Pixels) -> Vec<AnyElement> {
        range
            .map(|ix| {
                let page = u32::try_from(ix).unwrap_or(u32::MAX);
                let failed = self.failed.contains(&page);
                div()
                    .w_full()
                    .h(height + gap())
                    .pb(gap())
                    .flex()
                    .justify_center()
                    .debug_selector(move || format!("viewer-page-{}", page + 1))
                    .child(match self.image(page) {
                        Some(image) => page_sheet(image, width, height),
                        None => sheet(width, height, failed),
                    })
                    .into_any_element()
            })
            .collect()
    }

    /// A document Windows could not render: what it is, and which file it was.
    fn unreadable(&self, error: SharedString) -> AnyElement {
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(theme::s_8())
            .bg(theme::stage())
            .child(
                svg()
                    .path(Icon::FtPdf.path())
                    .size(theme::icon_hero())
                    .flex_none()
                    .text_color(theme::text_subtle()),
            )
            .child(
                div()
                    .text_size(theme::fs_14())
                    .text_color(theme::text())
                    .child(error),
            )
            .child(
                div()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_muted())
                    .child(self.name.clone()),
            )
            .into_any_element()
    }
}

/// Before the document is known: a sheet of the shape it is expected to have.
fn opening(area: Size<Pixels>) -> AnyElement {
    let slot = page_slot(area, super::A4, Fit::Width, 1.);
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme::stage())
        .child(
            div()
                .w(slot.width)
                .h(slot.height)
                .max_h(area.height)
                .flex_none()
                .rounded(theme::r_4())
                .border_1()
                .border_color(theme::line())
                .bg(theme::wash()),
        )
        .into_any_element()
}

/// A page's pixels on a sheet of paper its size.
fn page_sheet(page: &Page, width: Pixels, height: Pixels) -> AnyElement {
    div()
        .w(width)
        .h(height)
        .flex_none()
        .rounded(theme::r_4())
        .overflow_hidden()
        .bg(theme::page_colors().0)
        .shadow(theme::elev_1())
        .child(
            img(Arc::clone(&page.image))
                .size_full()
                .object_fit(ObjectFit::Contain),
        )
        .into_any_element()
}

/// Where a page will be until it renders (and when it can't be shown).
fn sheet(width: Pixels, height: Pixels, failed: bool) -> AnyElement {
    div()
        .w(width)
        .h(height)
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(theme::r_4())
        .border_1()
        .border_color(theme::line())
        .bg(theme::wash())
        .when(failed, |d| {
            d.child(
                div()
                    .text_size(theme::fs_12())
                    .text_color(theme::text_subtle())
                    .child(t!("viewer.page_failed").into_owned()),
            )
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::scaled_px;

    #[test]
    fn a_page_is_fitted_to_the_frame() {
        let area = size(scaled_px(800.), scaled_px(600.));
        // Fit the width: the frame less the margins, at the page's shape.
        let fitted = page_slot(area, 1.414, Fit::Width, 1.);
        assert_eq!(fitted.width, scaled_px(800.) - scaled_px(MARGIN) * 2.);
        assert!(fitted.height > fitted.width, "an upright page");
        assert_eq!(fitted.height, fitted.width * 1.414);
        // Fit the page: no taller than the frame.
        let whole = page_slot(area, 1.414, Fit::Page, 1.);
        assert!(whole.height <= area.height);
        assert!(whole.width < fitted.width);
        // Zooming in makes it larger, and it never shrinks out of sight.
        let zoomed = page_slot(area, 1.414, Fit::Width, 2.);
        assert_eq!(zoomed.width, fitted.width * 2.);
        assert_eq!(zoomed.height, zoomed.width * 1.414);
        assert_eq!(
            page_slot(area, 1.414, Fit::Width, 0.).width,
            px(MIN_PAGE / 2.)
        );
        // A landscape page fits the width by being shorter than it is wide.
        let wide = page_slot(area, 0.5, Fit::Width, 1.);
        assert_eq!(wide.height, wide.width * 0.5);
    }

    #[test]
    fn the_pages_in_view_follow_the_scroll() {
        let item = scaled_px(100.);
        let frame = scaled_px(250.);
        assert_eq!(in_view(px(0.), frame, item, 10), 0..3);
        assert_eq!(in_view(scaled_px(150.), frame, item, 10), 1..4);
        assert_eq!(in_view(scaled_px(900.), frame, item, 10), 9..10);
        // Past the end (before the list clamps its offset), and an empty document.
        assert_eq!(in_view(scaled_px(5000.), frame, item, 10), 10..10);
        assert_eq!(in_view(px(0.), frame, item, 0), 0..0);
    }
}

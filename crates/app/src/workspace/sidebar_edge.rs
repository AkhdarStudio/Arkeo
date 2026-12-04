//! The sidebar's dividers: its right edge, dragged to resize it or double-clicked back to the
//! default width, and the places' height the line above the tabs was dragged to.

use gpui::{Context, MouseDownEvent, MouseMoveEvent, div, prelude::*, px};

use super::Workspace;
use crate::settings::SettingsStore;
use crate::splitter::{DragEnd, Splitter};
use crate::theme;

impl Workspace {
    /// Saves the sidebar width the drag ended on (if one was under way).
    pub(crate) fn finish_sidebar_drag(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.dividers.sidebar) {
            log::debug!(target: "arkeo::splitter", "sidebar-edge: no drag under way");
            return;
        }
        let width = theme::sidebar_base();
        log::debug!(target: "arkeo::splitter", "sidebar-edge: drag ended, width {width} saved");
        SettingsStore::global(cx).update(cx, |s, cx| s.update(|st| st.sidebar_width = width, cx));
        cx.notify();
    }

    /// Saves the places' height the drag of the line above the tabs ended on (at 100% scale), as
    /// tall as they were drawn: a drag past what the tabs leave stops where they stopped. A press
    /// that didn't move saves nothing.
    pub(crate) fn finish_split_drag(&mut self, cx: &mut Context<Self>) {
        let Some((_, from, to)) = self.sidebar.update(cx, |s, _| s.places_divider.take()) else {
            return;
        };
        if from == to {
            cx.notify();
            return;
        }
        let drawn = f32::from(self.sidebar.read(cx).places_scroll.bounds().size.height);
        let base = drawn * 100. / theme::scale_pct() as f32;
        SettingsStore::global(cx).update(cx, |s, cx| s.update(|st| st.sidebar_split = base, cx));
        cx.notify();
    }

    /// Double-click on the sidebar edge: back to the default width.
    pub(crate) fn reset_sidebar_width(cx: &mut Context<Self>) {
        theme::set_sidebar_base(0.);
        SettingsStore::global(cx).update(cx, |s, cx| s.update(|st| st.sidebar_width = 0., cx));
        cx.notify();
    }

    /// Drag handle on the full sidebar's right edge (not drawn for the collapsed rail or while it
    /// peeks).
    pub(super) fn render_sidebar_edge(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        if theme::sidebar_collapsed() {
            return None;
        }
        let hit = div()
            .absolute()
            .top_0()
            .bottom_0()
            .map(|d| {
                let inset = theme::sidebar_full_width() - px(4.);
                if theme::is_rtl() {
                    d.right(inset)
                } else {
                    d.left(inset)
                }
            })
            .w(px(8.));
        let line = div().h_full().w(px(2.)).mx_auto();
        Some(
            Splitter::new("sidebar-edge", gpui::CursorStyle::ResizeColumn)
                .dragging(self.dividers.sidebar)
                .on_start(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                    this.dividers.sidebar = true;
                    log::debug!(target: "arkeo::splitter", "sidebar-edge: dragging");
                    cx.notify();
                }))
                .on_double_click(cx.listener(|_, _: &MouseDownEvent, _, cx| {
                    Self::reset_sidebar_width(cx);
                }))
                .on_drag(cx.listener(|_, e: &MouseMoveEvent, window, cx| {
                    let width = if theme::is_rtl() {
                        window.viewport_size().width - e.position.x
                    } else {
                        e.position.x
                    };
                    let base = f32::from(width) * 100. / theme::scale_pct() as f32;
                    if theme::set_sidebar_base(base) {
                        cx.notify();
                    }
                }))
                .on_end(cx.listener(|this, _: &DragEnd, _, cx| this.finish_sidebar_drag(cx)))
                .render(hit, line)
                .into_any_element(),
        )
    }
}

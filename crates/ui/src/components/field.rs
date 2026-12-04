//! The frames text boxes sit in: a form's field and a search box.
//!
//! These return the styled `div`: the caller puts the [`TextInput`] (and a search box's icon and
//! ×, an [`super::IconButton`] of the small size) in it and sets its width.

use gpui::{App, Div, Entity, Focusable as _, Rgba, Window, div, prelude::*};

use crate::text_input::TextInput;
use crate::theme::{self, UiDirection as _};

/// The frame of a text box: pill-shaped (`R_FULL`), `#2C2C2E` surface fill in dark mode with a
/// whisper hairline at rest, and the brand green accent line while it has the focus.
pub fn field_frame(focused: bool) -> Div {
    div()
        .h(theme::h_ctl())
        .px(theme::s_12())
        .ui_row()
        .items_center()
        .rounded(theme::R_FULL)
        .border_1()
        .bg(theme::input_surface())
        .border_color(if focused {
            theme::signal_line()
        } else {
            theme::line()
        })
}

/// `input` in a [`field_frame`].
pub fn field(input: &Entity<TextInput>, window: &Window, cx: &App) -> Div {
    field_frame(input.focus_handle(cx).is_focused(window)).child(input.clone())
}

/// A search box's fill and line (drawn with `border_1`): `#2C2C2E` surface inside the accent's
/// line while focused; at rest a clean borderless `#2C2C2E` pill whose subtle hairline shows only
/// once something is `typed`. The path bar wears the same, so the two read as the same kind of
/// field.
pub fn search_field(focused: bool, typed: bool) -> (Rgba, Rgba) {
    let line = if focused {
        theme::signal_line()
    } else if typed {
        theme::line()
    } else {
        theme::clear()
    };
    (theme::input_surface(), line)
}

/// The frame of a search box (a magnifier, the input, and a small × [`super::IconButton`] once
/// something is typed): a pill-shaped [`field_frame`] colored as [`search_field`].
pub fn search_frame(focused: bool, typed: bool) -> Div {
    let (fill, line) = search_field(focused, typed);
    div()
        .h(theme::h_ctl())
        .map(|d| {
            if theme::is_rtl() {
                d.pr(theme::s_12()).pl(theme::s_4())
            } else {
                d.pl(theme::s_12()).pr(theme::s_4())
            }
        })
        .ui_row()
        .items_center()
        .gap(theme::s_6())
        .rounded(theme::R_FULL)
        .border_1()
        .bg(fill)
        .border_color(line)
}

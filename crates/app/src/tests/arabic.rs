//! Arabic UI regression tests: switching at runtime, geometry and the mirrored resize handle.

use gpui::{Modifiers, MouseButton, point, px};

use super::*;
use crate::settings::{Language, SettingsStore};
use crate::theme;

/// Like the locale, direction is process-wide. Restore it even if an assertion fails.
struct RestoreUi {
    locale: String,
    rtl: bool,
    sidebar: f32,
}

impl RestoreUi {
    fn new() -> Self {
        Self {
            locale: rust_i18n::locale().to_string(),
            rtl: theme::is_rtl(),
            sidebar: theme::sidebar_base(),
        }
    }
}

impl Drop for RestoreUi {
    fn drop(&mut self) {
        rust_i18n::set_locale(&self.locale);
        theme::set_rtl(self.rtl);
        theme::set_sidebar_base(self.sidebar);
        arkeo_core::format::language_changed();
    }
}

fn redraw(cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
    }
}

fn choose_language(language: Language, cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|s| s.language = language, cx);
        });
    });
    redraw(cx);
}

fn arabic_window(cx: &mut TestAppContext) -> (Entity<Workspace>, &mut VisualTestContext) {
    let fs = FakeFs::new();
    fs.insert_dir(
        r"C:\arabic",
        vec![dir("folder"), file("example.txt", 1), file("second.txt", 2)],
    );
    fs.insert_dir(r"C:\arabic\folder", vec![]);
    let (ws, cx) = setup_workspace(cx, fs, r"C:\arabic");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "folder loaded", loaded(r"C:\arabic"));
    cx.simulate_resize(gpui::size(px(1200.), px(800.)));
    cx.update(|_, cx| {
        theme::register_fonts(cx).expect("bundled Arabic fonts load");
        let store = SettingsStore::global(cx);
        crate::follow_settings::follow_language_setting(&store, cx);
    });
    choose_language(Language::Ar, cx);
    (ws, cx)
}

#[gpui::test]
fn switching_to_arabic_and_back_mirrors_the_sidebar_and_settings(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    assert!(theme::is_rtl());
    assert_eq!(&*rust_i18n::locale(), "ar");
    assert_eq!(t!("settings.title").as_ref(), "الإعدادات");
    let sidebar = cx.debug_bounds("sidebar-column").expect("sidebar drawn");
    assert!(
        sidebar.left() > px(600.),
        "sidebar on the right: {sidebar:?}"
    );

    cx.dispatch_action(crate::workspace::OpenSettings);
    redraw(cx);
    let nav = cx
        .debug_bounds("settings-nav")
        .expect("settings navigation drawn");
    assert!(nav.center().x > px(600.), "categories at the reading start");
    screen::connect(cx);
    let shown = screen::Screen::read(cx);
    assert!(shown.find("الإعدادات").is_some(), "Arabic accessible labels");

    choose_language(Language::En, cx);
    assert!(!theme::is_rtl());
    assert_eq!(t!("settings.title").as_ref(), "Settings");
    let sidebar = cx.debug_bounds("sidebar-column").expect("sidebar drawn");
    assert_eq!(sidebar.left(), px(0.));
    let nav = cx
        .debug_bounds("settings-nav")
        .expect("settings navigation drawn");
    assert!(nav.center().x < px(600.), "categories back on the left");
    assert_eq!(settings(cx).language, Language::En);
    assert!(read_settings(&ws, cx, |_, _| ()).is_some());
}

#[gpui::test]
fn arabic_sidebar_resizes_from_the_right_edge(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (_ws, cx) = arabic_window(cx);
    let hit = cx
        .debug_bounds("sidebar-edge")
        .expect("resize handle drawn");
    let width = cx.update(|window, _| window.viewport_size().width);
    let wanted = 320.;
    let scaled = px(wanted * theme::scale_pct() as f32 / 100.);
    let at = point(width - scaled, hit.center().y);
    cx.simulate_mouse_down(hit.center(), MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Left, Modifiers::none());
    redraw(cx);
    assert!((settings(cx).sidebar_width - wanted).abs() < 1.);
    let sidebar = cx.debug_bounds("sidebar-column").expect("sidebar drawn");
    assert!((sidebar.right() - width).abs() < px(1.));
    assert!((sidebar.size.width - scaled).abs() < px(1.));
}

/// The title and close overlay mirror together; split-pane halves retain physical pane order.
#[gpui::test]
fn arabic_horizontal_tab_title_does_not_overlap_close_button(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (_ws, cx) = arabic_window(cx);
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| s.tab_layout = crate::settings::TabLayout::Horizontal,
                cx,
            );
        });
    });
    redraw(cx);
    let title = cx.debug_bounds("tab-title-0").expect("tab title drawn");
    let close = cx.debug_bounds("tab-close-0").expect("close button drawn");
    assert!(
        close.right() <= title.left(),
        "title {title:?}, close {close:?}"
    );
}

#[gpui::test]
fn arabic_submenu_uses_left_to_enter_and_right_to_return(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    right_click(&view, cx, None);
    wait_until(cx, &view, "Windows menu loaded", |v| {
        v.context_menu
            .open
            .as_ref()
            .is_some_and(|m| m.shell_state().0)
    });
    super::popup_menus::highlight_row(cx, &t!("menu.more_options"));
    cx.simulate_keystrokes("left");
    redraw(cx);
    assert_eq!(
        view.update(cx, |v, _| v.context_menu.open.as_ref().unwrap().depth()),
        1
    );
    cx.simulate_keystrokes("right");
    redraw(cx);
    assert_eq!(
        view.update(cx, |v, _| v.context_menu.open.as_ref().unwrap().depth()),
        0
    );
}

#[gpui::test]
fn arabic_caption_buttons_reach_the_outer_left_not_the_sidebar(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (_ws, cx) = arabic_window(cx);
    for language in [Language::Ar, Language::En, Language::Ar] {
        choose_language(language, cx);
        let controls = cx.debug_bounds("window-controls").expect("caption drawn");
        let close = cx.debug_bounds("win-close").expect("close drawn");
        let min = cx.debug_bounds("win-min").expect("minimize drawn");
        if theme::is_rtl() {
            assert!(
                controls.left() < theme::s_16(),
                "caption at outer left: {controls:?}"
            );
            assert!(close.right() <= min.left(), "Close left of Min");
        } else {
            assert!(close.left() >= min.right(), "Close right of Min");
        }
    }
}

#[gpui::test]
fn arabic_horizontal_tabs_start_on_the_right_and_close_the_correct_tab(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.tab_layout = crate::settings::TabLayout::Horizontal;
                    s.new_tab = crate::settings::NewTabAction::CurrentFolder;
                },
                cx,
            );
        });
    });
    let first_view = ws.update(cx, |ws, _| ws.active_view().clone());
    cx.simulate_keystrokes("ctrl-t");
    redraw(cx);
    let first = cx.debug_bounds("tab-title-0").expect("first tab");
    let second = cx.debug_bounds("tab-title-1").expect("second tab");
    assert!(
        first.left() >= second.right(),
        "logical order starts on the right"
    );
    let close = cx.debug_bounds("tab-close-1").expect("active close");
    cx.simulate_click(close.center(), Modifiers::none());
    redraw(cx);
    assert_eq!(ws.update(cx, |ws, _| ws.tab_views().count()), 1);
    assert_eq!(
        ws.update(cx, |ws, _| ws.active_view().entity_id()),
        first_view.entity_id()
    );
}

#[gpui::test]
fn arabic_breadcrumb_buttons_follow_hierarchy_from_the_right(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (_ws, cx) = arabic_window(cx);
    let bar = cx.debug_bounds("path-bar").expect("path bar");
    let drive = cx.debug_bounds("crumb-0").expect("drive crumb");
    let folder = cx.debug_bounds("crumb-1").expect("folder crumb");
    assert!(
        drive.left() >= folder.right(),
        "root precedes folder in RTL reading order"
    );
    assert!(
        drive.right() > bar.center().x,
        "breadcrumb hierarchy starts toward the right"
    );
}

#[gpui::test]
fn arabic_overflow_scrolls_to_logical_first_and_last_tabs(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| s.tab_layout = crate::settings::TabLayout::Horizontal,
                cx,
            );
        });
    });
    for _ in 0..9 {
        ws.update_in(cx, |ws, window, cx| {
            let at = ws.tab_views().count();
            ws.open_tab(PathBuf::from(r"C:\arabic"), at, true, window, cx);
        });
    }
    redraw(cx);
    for (language, first_at_right) in [
        (Language::Ar, true),
        (Language::En, false),
        (Language::Ar, true),
    ] {
        choose_language(language, cx);
        ws.update_in(cx, |ws, window, cx| ws.activate(0, window, cx));
        redraw(cx);
        let max = ws.update(cx, |ws, _| ws.strip_max_offset_for_test());
        let offset = ws.update(cx, |ws, _| ws.strip_offset_for_test());
        assert!(max > px(0.));
        assert!((offset - if first_at_right { -max } else { px(0.) }).abs() < px(1.));
        ws.update_in(cx, |ws, window, cx| ws.activate(9, window, cx));
        redraw(cx);
        let max = ws.update(cx, |ws, _| ws.strip_max_offset_for_test());
        let offset = ws.update(cx, |ws, _| ws.strip_offset_for_test());
        assert!((offset - if first_at_right { px(0.) } else { -max }).abs() < px(1.));
    }
}

#[gpui::test]
fn arabic_split_tab_halves_still_select_the_physical_left_and_right_panes(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| s.tab_layout = crate::settings::TabLayout::Horizontal,
                cx,
            );
        });
    });
    let left = ws.update(cx, |ws, _| ws.active_view().clone());
    left.update(cx, |_, cx| cx.emit(ExplorerEvent::ToggleSplit));
    redraw(cx);
    let right = ws.update(cx, |ws, _| ws.pane_views()[1].clone());
    wait_until(cx, &right, "split folder loaded", loaded(r"C:\arabic"));
    redraw(cx);
    let left_half = cx.debug_bounds("tab-half-0-0").expect("left pane half");
    let right_half = cx.debug_bounds("tab-half-0-1").expect("right pane half");
    let close = cx.debug_bounds("tab-close-0").expect("split tab close");
    assert!(close.right() <= left_half.left());
    assert!(left_half.right() <= right_half.left());
    for (half, view) in [(right_half, right), (left_half, left)] {
        cx.simulate_click(half.center(), Modifiers::none());
        redraw(cx);
        assert_eq!(
            ws.update(cx, |ws, _| ws.active_view().entity_id()),
            view.entity_id()
        );
    }
}

#[gpui::test]
fn arabic_details_names_and_headers_mirror_together(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    for language in [Language::Ar, Language::En, Language::Ar] {
        choose_language(language, cx);
        let name = cx.debug_bounds("name:folder").expect("folder name");
        let header = cx.debug_bounds("details-header-name").expect("Name header");
        let date = cx
            .debug_bounds("details-header-modified")
            .expect("Modified header");
        if theme::is_rtl() {
            assert!(header.left() > date.left(), "Name is the rightmost column");
            assert!(
                name.left() > date.left(),
                "file names follow the mirrored header"
            );
        } else {
            assert!(header.left() < date.left());
        }
        cx.simulate_click(name.center(), Modifiers::none());
        assert_eq!(
            view.update(cx, |v, _| selected_name(v)),
            Some("folder".to_owned())
        );
    }
}

#[gpui::test]
fn arabic_details_resize_handle_grows_column_to_the_left(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    let before = view.update(cx, |v, _| {
        v.header_columns_for_test()
            .into_iter()
            .find(|(c, _, _)| *c == crate::prefs::Col::Name)
            .expect("Name width")
            .2
    });
    let handle = cx.debug_bounds("col-resize-0").expect("Name divider");
    let at = handle.center();
    let end = at - point(theme::s_24(), px(0.));
    cx.simulate_mouse_down(at, MouseButton::Left, Modifiers::none());
    redraw(cx);
    cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
    cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
    redraw(cx);
    let after = view.update(cx, |v, _| {
        v.header_columns_for_test()
            .into_iter()
            .find(|(c, _, _)| *c == crate::prefs::Col::Name)
            .expect("Name width")
            .2
    });
    assert!(
        (after - before - theme::s_24()).abs() < px(1.),
        "{before:?} -> {after:?}"
    );
}

#[gpui::test]
fn arabic_icon_grid_starts_right_and_left_arrow_selects_next(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    cx.dispatch_action(crate::explorer::ViewIcons);
    redraw(cx);
    let first = cx.debug_bounds("tile-visual-0").expect("first tile");
    let second = cx.debug_bounds("tile-visual-1").expect("second tile");
    assert!(first.left() > second.right(), "icons start on the right");
    cx.simulate_click(first.center(), Modifiers::none());
    cx.simulate_keystrokes("left");
    redraw(cx);
    assert_eq!(
        view.update(cx, |v, _| selected_name(v)),
        Some("example.txt".to_owned())
    );
}

#[gpui::test]
fn arabic_details_marquee_selects_drawn_rows_not_the_blank_left_gutter(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    let list = view.update(cx, |v, _| v.list_bounds_for_test());
    let first = cx.debug_bounds("name:folder").expect("first name");
    let final_name = cx.debug_bounds("name:second.txt").expect("last name");
    for (x, expected) in [(first.center().x, 3), (list.left() + px(1.), 0)] {
        let start = point(x, final_name.bottom() + theme::h_row() * 2.);
        let end = point(x + px(1.), first.center().y);
        cx.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
        cx.simulate_mouse_move(end, Some(MouseButton::Left), Modifiers::none());
        cx.simulate_mouse_up(end, MouseButton::Left, Modifiers::none());
        redraw(cx);
        assert_eq!(view.update(cx, |v, _| selected_names(v).len()), expected);
    }
}

#[gpui::test]
fn arabic_narrow_details_keep_name_visible_at_the_reading_start(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    cx.simulate_resize(gpui::size(px(800.), px(700.)));
    redraw(cx);
    let name = cx.debug_bounds("name:folder").expect("folder name");
    let list = view.update(cx, |v, _| v.list_bounds_for_test());
    assert!(
        name.right() <= list.right(),
        "Name remains visible after horizontal overflow"
    );
    assert!(name.left() > list.left());
}

#[gpui::test]
fn arabic_column_parent_and_navigation_follow_reading_direction(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    cx.dispatch_action(crate::explorer::ViewColumns);
    redraw(cx);
    let parent = cx.debug_bounds("parent-column").expect("parent column");
    let folder = cx.debug_bounds("name:folder").expect("current column");
    assert!(
        parent.left() > folder.right(),
        "parent precedes current on the right"
    );
    cx.simulate_click(folder.center(), Modifiers::none());
    cx.simulate_keystrokes("left");
    wait_until(cx, &view, "left enters folder", loaded(r"C:\arabic\folder"));
    cx.simulate_keystrokes("right");
    wait_until(cx, &view, "right returns to parent", loaded(r"C:\arabic"));
}

/// Overflow is a physical scroll offset: headers, cells and language changes must agree on it.
#[gpui::test]
fn arabic_details_overflow_scrolls_headers_and_cells_together(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    cx.simulate_resize(gpui::size(px(800.), px(700.)));
    view.update(cx, |_, cx| {
        crate::prefs::set_width(crate::prefs::Col::Name, Some(px(1000.)), cx);
        cx.notify();
    });
    redraw(cx);
    let max = view.update(cx, |v, _| v.list_scroll_max_for_test().x);
    assert!(max > px(0.), "columns overflow");
    let offset = view.update(cx, |v, _| v.list_scroll_for_test().x);
    assert!((offset + max).abs() < px(1.), "RTL starts at the right end");
    let list = view.update(cx, |v, _| v.list_bounds_for_test());
    cx.simulate_event(gpui::ScrollEvent {
        position: list.center(),
        delta: gpui::ScrollDelta::Pixels(point(px(5000.), px(0.))),
        ..gpui::ScrollEvent::default()
    });
    redraw(cx);
    let offset = view.update(cx, |v, _| v.list_scroll_for_test().x);
    assert!(offset.abs() < px(1.), "last columns reachable on the left");
    assert_eq!(
        view.update(cx, |v, _| v.header_offset_for_test()),
        Some(offset)
    );
    let header = view.update(cx, |v, _| {
        v.header_columns_for_test()
            .into_iter()
            .find(|(col, _, _)| *col == crate::prefs::Col::Type)
            .expect("Type header")
            .1
    });
    let cell = cx.debug_bounds("cell-type").expect("Type cell");
    assert!(
        (cell.left() - header).abs() < px(1.),
        "cell {cell:?}, header {header:?}"
    );
    choose_language(Language::En, cx);
    assert!(view.update(cx, |v, _| v.list_scroll_for_test().x).abs() < px(1.));
    choose_language(Language::Ar, cx);
    let (offset, max) = view.update(cx, |v, _| {
        (v.list_scroll_for_test().x, v.list_scroll_max_for_test().x)
    });
    assert!(
        (offset + max).abs() < px(1.),
        "switching restores the reading start"
    );
    view.update(cx, |_, cx| {
        crate::prefs::set_width(crate::prefs::Col::Name, None, cx);
    });
}

/// These fields used to keep whichever translation was current when Settings first opened.
#[gpui::test]
fn arabic_and_other_languages_update_existing_settings_inputs(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    choose_language(Language::En, cx);
    cx.dispatch_action(crate::workspace::OpenSettings);
    redraw(cx);
    let inputs = read_settings(&ws, cx, |p, _| p.localized_inputs_for_test()).expect("Settings");
    let editing = &inputs[3].1;
    let typed = r"C:\pictures\wallpaper.png";
    editing.update(cx, |input, cx| {
        input.replace_text(typed, cx);
        input.select_range(3..8, cx);
    });
    let undo = editing.read_with(cx, |input, _| input.undo_steps());
    for language in [
        Language::ZhCn,
        Language::Ar,
        Language::De,
        Language::Es,
        Language::PtBr,
        Language::Ja,
        Language::ZhTw,
        Language::En,
    ] {
        choose_language(language, cx);
        for (key, input) in &inputs {
            assert_eq!(
                input.read_with(cx, |input, _| input.placeholder_for_test()),
                t!(*key).as_ref(),
                "{language:?}: {key}"
            );
        }
        assert_eq!(
            editing.read_with(cx, |input, _| input.committed_text()),
            typed
        );
        assert_eq!(editing.read_with(cx, |input, _| input.selection()), 3..8);
        assert_eq!(editing.read_with(cx, |input, _| input.undo_steps()), undo);
        screen::connect(cx);
        let shown = screen::Screen::read(cx);
        assert!(
            shown
                .with_role("TextInput")
                .any(|n| n.label() == t!("settings.find_setting")),
            "the drawn and accessible search hint also changes"
        );
        assert!(
            shown.find(&t!("sidebar.favorites")).is_some(),
            "sidebar heading changes"
        );
    }
}

/// The shell returns places only at startup/refresh. Their translated names must not be snapshots.
#[gpui::test]
fn arabic_and_other_languages_update_favorites_without_replacing_custom_names(
    cx: &mut TestAppContext,
) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "places loaded", |v| !v.places.is_empty());
    let places = view.update(cx, |v, _| Arc::clone(&v.places));
    for language in [
        Language::En,
        Language::De,
        Language::Ar,
        Language::ZhCn,
        Language::En,
    ] {
        choose_language(language, cx);
        let names = crate::place_names::Names::default();
        assert_eq!(
            crate::place_names::place_label(&names, &places[0]),
            t!("place.desktop")
        );
        screen::connect(cx);
        assert!(
            screen::Screen::read(cx)
                .find(&t!("place.desktop"))
                .is_some(),
            "the actual favorite tile changes without reloading a tab"
        );
    }
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.favorite_names
                        .insert(crate::place_names::key(&places[0].path), "My work".into());
                },
                cx,
            );
        });
    });
    choose_language(Language::Ar, cx);
    screen::connect(cx);
    assert!(
        screen::Screen::read(cx).find("My work").is_some(),
        "custom favorite names are data"
    );
}

#[gpui::test]
fn arabic_menu_hides_latin_suffixes_until_keyboard_cues_are_used(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    right_click(&view, cx, None);
    let label = t!("menu.new").into_owned();
    let key = |cx: &mut VisualTestContext| {
        view.update(cx, |v, _| {
            v.context_menu
                .open
                .as_ref()
                .expect("menu open")
                .key_of(&label)
                .expect("New key")
        })
    };
    assert_eq!(key(cx), ('W', label.clone()));
    cx.simulate_keystrokes("z");
    redraw(cx);
    assert_eq!(key(cx), ('W', format!("{label}(W)")));
    cx.simulate_keystrokes("w");
    redraw(cx);
    assert_eq!(
        view.update(cx, |v, _| v
            .context_menu
            .open
            .as_ref()
            .expect("menu")
            .depth()),
        1,
        "hidden mnemonic still operates the submenu"
    );
}

/// Mirror the preview's chrome, not its file data. Exercise runtime switching too: translating
/// the labels alone used to leave the icons on the English side of a wide, right-aligned label.
#[gpui::test]
fn arabic_preview_info_mirrors_icons_labels_values_and_title(cx: &mut TestAppContext) {
    let _restore = RestoreUi::new();
    let (ws, cx) = arabic_window(cx);
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    // Language changes reapply SettingsStore to every Explorer. Configure the pane there,
    // rather than changing transient view fields that the next language update would reset.
    cx.update(|_, cx| {
        SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(
                |s| {
                    s.preview_pane = true;
                    s.preview_width = Some(420);
                },
                cx,
            );
        });
    });
    redraw(cx);
    // The first entry is a folder, which has a different title layout. Select the text file
    // explicitly so this test exercises the file title and its action buttons.
    cx.simulate_keystrokes("home down");
    assert_eq!(
        view.update(cx, |v, _| selected_name(v)).as_deref(),
        Some("example.txt")
    );
    wait_until_app(cx, &view, "preview loaded", |v, cx| {
        v.preview.read(cx).shown().is_some_and(|p| {
            p.entry.name.as_ref() == "example.txt"
                && !matches!(p.body, crate::explorer::PreviewBody::Loading(_))
        })
    });
    for language in [Language::Ar, Language::En, Language::Ar] {
        choose_language(language, cx);
        assert!(
            view.update(cx, |v, _| v.display.preview_pane),
            "preview stays enabled after language changes"
        );
        let label = cx.debug_bounds("pane-info-label-0").expect("type label");
        let key = cx.debug_bounds("pane-info-key-0").expect("type text");
        let icon = cx.debug_bounds("pane-info-icon-0").expect("type icon");
        let value = cx.debug_bounds("pane-info-value-0").expect("type value");
        let kind = cx.debug_bounds("pane-kind").expect("title icon");
        let name = cx.debug_bounds("pane-name").expect("title name");
        let actions = cx.debug_bounds("pane-actions").expect("title actions");
        if theme::is_rtl() {
            assert!(label.left() >= value.right(), "Arabic label right of value");
            assert!(
                icon.left() >= key.right(),
                "Arabic icon right of label text"
            );
            assert!(
                kind.left() >= name.right(),
                "Arabic title icon on the right"
            );
            assert!(actions.right() <= name.left(), "Arabic actions on the left");
        } else {
            assert!(label.right() <= value.left(), "English label left of value");
            assert!(
                icon.right() <= key.left(),
                "English icon left of label text"
            );
            assert!(
                kind.right() <= name.left(),
                "English title icon on the left"
            );
            assert!(
                actions.left() >= name.right(),
                "English actions on the right"
            );
        }
        let rows = view.update(cx, |v, cx| v.preview.read(cx).preview_info_for_test());
        assert!(
            rows.iter()
                .any(|(key, value)| key == t!("col.location").as_ref() && value == r"C:\arabic"),
            "locale switching preserves the literal location"
        );
    }
}

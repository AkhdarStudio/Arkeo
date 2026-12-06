//! GPUI tests: the Recycle Bin page: restoring, purging and emptying.

use super::screen::{self, Node, Screen};
use super::*;

/// Use the same routing layers as app startup, not a direct FakeShell: missing forwarding in
/// RemoteShell must fail the sidebar and bin-page tests, even for purely local folders.
pub(super) fn setup_recycle_workspace<'a>(
    cx: &'a mut TestAppContext,
    fs: Arc<FakeFs>,
    shell: Arc<FakeShell>,
    start: &str,
) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let remotes = crate::remote_shell::test_remotes();
    let services = Services {
        fs: Arc::new(arkeo_remote::RoutingFs::new(fs, Arc::clone(&remotes))),
        shell: Arc::new(crate::remote_shell::RemoteShell::new(
            shell,
            Arc::clone(&remotes),
        )),
        remotes,
    };
    setup_workspace_services(cx, services, PathBuf::from(start))
}

/// Sizes the window to show the page and connects a screen reader to it.
pub(super) fn read_bin(cx: &mut VisualTestContext) {
    cx.simulate_resize(gpui::size(gpui::px(1200.), gpui::px(900.)));
    screen::connect(cx);
}

/// The Recycle Bin page, which a screen reader finds as a list named after it.
fn bin_list(screen: &Screen) -> Node<'_> {
    let title = t!("recycle.title");
    screen
        .with_role("ListBox")
        .find(|l| l.label() == title)
        .expect("the Recycle Bin is shown")
}

/// The item's name a row is read with, before its details.
fn row_name(row: &Node<'_>) -> String {
    row.label()
        .split(", ")
        .next()
        .unwrap_or_default()
        .to_owned()
}

/// The page's nodes with `role`, in order.
fn bin_nodes(cx: &mut VisualTestContext, role: &str) -> Vec<(String, Option<bool>)> {
    let screen = Screen::read(cx);
    bin_list(&screen)
        .descendants()
        .iter()
        .filter(|n| n.role() == role)
        .map(|n| (n.label().to_owned(), n.selected()))
        .collect()
}

/// The names in the rows shown, top to bottom.
pub(super) fn bin_rows(cx: &mut VisualTestContext) -> Vec<String> {
    let screen = Screen::read(cx);
    bin_list(&screen)
        .descendants()
        .iter()
        .filter(|n| n.role() == "ListBoxOption")
        .map(row_name)
        .collect()
}

/// The names of the rows selected, top to bottom.
pub(super) fn bin_selected(cx: &mut VisualTestContext) -> Vec<String> {
    let screen = Screen::read(cx);
    bin_list(&screen)
        .descendants()
        .iter()
        .filter(|n| n.role() == "ListBoxOption" && n.selected() == Some(true))
        .map(row_name)
        .collect()
}

/// How many rows the list has, drawn or not.
pub(super) fn bin_count(cx: &mut VisualTestContext) -> u64 {
    let screen = Screen::read(cx);
    bin_list(&screen).json()["aria"]["size_of_set"]
        .as_u64()
        .unwrap_or_default()
}

/// Whether the list (or a row in it) has the keyboard.
pub(super) fn bin_focused(cx: &mut VisualTestContext) -> bool {
    let screen = Screen::read(cx);
    let list = bin_list(&screen);
    screen
        .focused()
        .is_some_and(|f| f.id() == list.id() || list.descendants().iter().any(|n| n.id() == f.id()))
}

/// The command bar's status line.
pub(super) fn bin_status(cx: &mut VisualTestContext) -> String {
    bin_nodes(cx, "Label")
        .into_iter()
        .next()
        .map_or_default(|(label, _)| label)
}

/// The message shown in place of the rows (loading, empty, unreadable), if any.
fn bin_message(cx: &mut VisualTestContext) -> Option<String> {
    bin_nodes(cx, "Label")
        .into_iter()
        .nth(1)
        .map(|(label, _)| label)
}

/// The page's error toasts.
fn bin_alerts(cx: &mut VisualTestContext) -> Vec<String> {
    bin_nodes(cx, "Alert")
        .into_iter()
        .map(|(label, _)| label)
        .collect()
}

/// Whether a permanent delete runs: the status says so.
fn purging(cx: &mut VisualTestContext) -> bool {
    bin_status(cx) == t!("recycle.purging")
}

/// Presses the page's control labelled `name`, as a screen reader's "click" does.
fn press_in_bin(cx: &mut VisualTestContext, role: &str, name: &str) {
    let id = {
        let screen = Screen::read(cx);
        bin_list(&screen)
            .descendants()
            .into_iter()
            .find(|n| n.role() == role && (n.label() == name || row_name(n) == name))
            .unwrap_or_else(|| panic!("no {role} {name:?} on the page"))
            .id()
    };
    cx.simulate_a11y_action(id, gpui::AccessibleAction::Click);
    cx.run_until_parked();
}

/// Presses the command bar button labelled `name`; whether a confirmation opened.
fn press(cx: &mut VisualTestContext, name: &str) -> bool {
    press_in_bin(cx, "Button", name);
    asking(cx)
}

/// Clicks the row of `name`, which selects it alone.
fn click_row(cx: &mut VisualTestContext, name: &str) {
    press_in_bin(cx, "ListBoxOption", name);
}

/// Whether a confirmation is open.
fn asking(cx: &mut VisualTestContext) -> bool {
    Screen::read(cx).with_role("AlertDialog").next().is_some()
}

/// Answers the open confirmation: its OK button, or Cancel.
fn answer(cx: &mut VisualTestContext, yes: bool) {
    let cancel = t!("confirm.cancel");
    let id = {
        let screen = Screen::read(cx);
        let dialog = screen
            .with_role("AlertDialog")
            .next()
            .expect("a confirmation is open");
        dialog
            .descendants()
            .into_iter()
            .find(|n| n.role() == "Button" && (n.label() == cancel) != yes)
            .expect("the confirmation's buttons")
            .id()
    };
    cx.simulate_a11y_action(id, gpui::AccessibleAction::Click);
    cx.run_until_parked();
}

/// Whether Restore all and Empty are offered: Empty asks (and is cancelled here).
fn offers_whole_bin(cx: &mut VisualTestContext) -> bool {
    let asks = press(cx, &t!("recycle.empty_bin"));
    if asks {
        answer(cx, false);
    }
    asks
}

/// #285: the Recycle Bin the early path opened is where a File Explorer window on it that comes
/// anyway shows, while that page is open; a folder window doesn't go there, and once the page
/// closed nothing is marked.
#[gpui::test]
fn a_late_recycle_bin_window_shows_in_the_page_opened_early(cx: &mut TestAppContext) {
    use arkeo_core::takeover::Target;
    let fs = FakeFs::new();
    fs.insert_many(r"C:\home", 1);
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::default(), r"C:\home");
    let first = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &first, "load", loaded(r"C:\home"));
    let merge = |cx: &mut VisualTestContext, target: &Target| {
        cx.update(|window, cx| {
            ws.update(cx, |ws, cx| ws.merge_early(target, Vec::new(), window, cx))
        })
    };
    assert!(!merge(cx, &Target::RecycleBin), "nothing marked yet");
    cx.update(|window, cx| {
        ws.update(cx, |ws, cx| {
            ws.open_external(Target::RecycleBin, Vec::new(), window, cx);
            ws.mark_early(&Target::RecycleBin, cx);
        });
    });
    cx.run_until_parked();
    let tabs = ws.update(cx, |ws, _| ws.tab_views().count());
    assert_eq!(tabs, 2, "the page has a tab of its own");
    cx.update(|window, cx| ws.update(cx, |ws, cx| ws.activate(0, window, cx)));
    assert!(merge(cx, &Target::RecycleBin));
    ws.update(cx, |ws, _| {
        assert_eq!(ws.tab_views().count(), tabs, "no other tab");
        assert_eq!(ws.active, 1, "the page's tab comes forward");
    });
    assert!(!merge(cx, &Target::RecycleBin), "used once");
    assert!(!merge(cx, &Target::Folder(PathBuf::from(r"C:\home"))));
    // Marked again (another launch), then the page closes: the mark goes with it.
    cx.update(|_, cx| ws.update(cx, |ws, cx| ws.mark_early(&Target::RecycleBin, cx)));
    // The page has a tab of its own and nothing before it: Back closes it.
    click_drawn(cx, "back");
    cx.run_until_parked();
    assert!(
        !merge(cx, &Target::RecycleBin),
        "the mark went with the page"
    );
}

/// #285: two tabs of one window marked for the same folder (two quick launches): a late File
/// Explorer window goes to the newest mark, the next to the other, then none is left.
#[gpui::test]
fn the_newest_early_mark_takes_the_late_window(cx: &mut TestAppContext) {
    use arkeo_core::takeover::Target;
    let fs = FakeFs::new();
    fs.insert_many(r"C:\home", 1);
    fs.insert_many(r"C:\work", 2);
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::default(), r"C:\home");
    let first = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &first, "load", loaded(r"C:\home"));
    let work = Target::Folder(PathBuf::from(r"C:\work"));
    let mut views = Vec::new();
    for at in [1, 2] {
        cx.update(|window, cx| {
            ws.update(cx, |ws, cx| {
                ws.open_tab(PathBuf::from(r"C:\work"), at, true, window, cx);
                ws.mark_early(&work, cx);
            });
        });
        let view = ws.update(cx, |ws, _| ws.active_view().clone());
        wait_until(cx, &view, "work", loaded(r"C:\work"));
        views.push(view);
    }
    cx.update(|window, cx| ws.update(cx, |ws, cx| ws.activate(0, window, cx)));
    let merge = |cx: &mut VisualTestContext| {
        let select = vec![Arc::from("file_000001.txt")];
        cx.update(|window, cx| ws.update(cx, |ws, cx| ws.merge_early(&work, select, window, cx)))
    };
    assert!(merge(cx));
    assert_eq!(ws.update(cx, |ws, _| ws.active), 2, "the newer tab");
    assert_eq!(
        views[1].update(cx, |v, _| selected_names(v)),
        ["file_000001.txt"]
    );
    assert!(views[0].update(cx, |v, _| selected_names(v)).is_empty());
    assert!(merge(cx));
    assert_eq!(ws.update(cx, |ws, _| ws.active), 1, "then the older one");
    assert!(!merge(cx), "both used");
    assert_eq!(ws.update(cx, |ws, _| ws.tab_views().count()), 3);
}

/// Recycle bin page lists items newest first. Restore doesn't ask; permanent delete and empty
/// confirm first and cancel does nothing. The list refreshes afterwards, and neither listing nor
/// operations run on the UI thread.
#[gpui::test]
fn recycle_bin_page_restores_and_purges(cx: &mut TestAppContext) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", vec![file("a.txt", 1)]);
    let shell = Arc::new(FakeShell::default());
    let item = |name: &str, secs: u64, size: u64| crate::shell::RecycledItem {
        now: format!(r"C:\$Recycle.Bin\S-1\$R{name}"),
        name: name.to_owned(),
        from: PathBuf::from(r"C:\o"),
        deleted: Some(std::time::UNIX_EPOCH + Duration::from_secs(secs)),
        size,
        is_dir: false,
    };
    *shell.recycled.lock() = vec![
        item("old.txt", 100, 1),
        item("new.txt", 300, 2),
        item("mid.txt", 200, 3),
    ];
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::clone(&shell), r"C:\o");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", loaded(r"C:\o"));
    read_bin(cx);
    open_recycle(cx);
    assert!(
        ws.update(cx, |ws, _| ws.recycle_for_test()).is_some(),
        "page should be open"
    );
    let wait_for = |cx: &mut VisualTestContext, what: &str, want: &[&str]| {
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            cx.run_until_parked();
            let now = bin_rows(cx);
            if now == want {
                return;
            }
            assert!(Instant::now() < deadline, "{what}: {now:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    };
    wait_for(cx, "items not listed", &["new.txt", "mid.txt", "old.txt"]);
    let (restore, purge) = (t!("recycle.restore"), t!("recycle.purge"));

    // Permanent delete asks first; cancel does nothing.
    click_row(cx, "mid.txt");
    assert!(press(cx, &purge));
    answer(cx, false);
    assert!(shell.purged.lock().is_empty());
    assert_eq!(bin_rows(cx).len(), 3);

    // Confirm: only the selected item is deleted.
    assert!(press(cx, &purge));
    answer(cx, true);
    wait_for(cx, "item not deleted", &["new.txt", "old.txt"]);
    assert_eq!(*shell.purged.lock(), ["mid.txt"]);

    // Restore doesn't ask: back to the original folder.
    click_row(cx, "old.txt");
    assert!(!press(cx, &restore));
    wait_for(cx, "item not restored", &["new.txt"]);
    assert_eq!(
        *shell.undone.lock(),
        [crate::shell::Undo::PutBack(vec![crate::shell::PutBack {
            now: r"C:\$Recycle.Bin\S-1\$Rold.txt".to_owned(),
            parent: PathBuf::from(r"C:\o"),
            name: "old.txt".to_owned(),
        }])]
    );

    // Nothing selected: restore and permanent delete do nothing.
    assert!(bin_selected(cx).is_empty());
    assert!(!press(cx, &purge));
    assert!(!press(cx, &restore));
    cx.run_until_parked();
    assert_eq!(shell.purged.lock().len(), 1);
    assert_eq!(shell.undone.lock().len(), 1);

    // Empty: asks first, then deletes everything.
    assert!(press(cx, &t!("recycle.empty_bin")));
    answer(cx, true);
    wait_for(cx, "bin not emptied", &[]);
    assert_eq!(*shell.purged.lock(), ["mid.txt", "new.txt"]);
}

/// Emptying the bin is Arkeo's own operation: after Arkeo's confirmation it runs in the background
/// with a progress toast and an operation center entry, and Cancel in the toast stops it before
/// the next item. What was already deleted is gone; the rest stays listed.
#[gpui::test]
fn emptying_the_bin_shows_progress_and_can_be_cancelled(cx: &mut TestAppContext) {
    use crate::op_center::JobState;
    let shell = Arc::new(FakeShell::default());
    let (gate_tx, gate) = flume::unbounded();
    *shell.purge_gate.lock() = Some(gate);
    let (_, cx) = open_recycle_page(cx, &shell, &["a.txt", "b.txt", "c.txt"]);

    assert!(press(cx, &t!("recycle.empty_bin")));
    answer(cx, true);
    assert!(purging(cx));
    assert_eq!(
        purge_job(cx).map(|(state, ..)| state),
        Some(JobState::Running)
    );
    // The progress toast waits a couple of seconds; a short delete is only in the operation center.
    assert!(cx.debug_bounds("toast-ops-action-0").is_none(), "not yet");
    cx.executor().advance_clock(crate::op_center::TOAST_DELAY);
    cx.run_until_parked();
    assert!(cx.debug_bounds("toast-ops-action-0").is_some(), "Cancel");

    // One item goes; the bar moves (1 of 3).
    gate_tx.send(()).unwrap();
    let deadline = Instant::now() + Duration::from_secs(20);
    while purge_job(cx).map(|(_, _, done, total)| (done, total)) != Some((1, 3)) {
        assert!(Instant::now() < deadline, "first item: {:?}", purge_job(cx));
        cx.run_until_parked();
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(*shell.purged.lock(), ["a.txt"]);

    // Cancel: stops before the next item.
    click_drawn(cx, "toast-ops-action-0");
    for _ in 0..3 {
        gate_tx.send(()).unwrap();
    }
    wait_screen(cx, "stopped", |cx| {
        !purging(cx) && bin_rows(cx) == ["b.txt", "c.txt"]
    });
    assert_eq!(*shell.purged.lock(), ["a.txt"]);
    assert_eq!(
        purge_job(cx).map(|(state, ..)| state),
        Some(JobState::Cancelled)
    );
    let cancelled = t!("ops.cancelled", op = t!("op.delete_permanently")).into_owned();
    assert_eq!(bin_status(cx), cancelled);
    assert_eq!(bin_alerts(cx), Vec::<String>::new());
    assert!(
        cx.debug_bounds("toast-ops-action-0").is_none(),
        "toast gone"
    );
}

/// Items that can't be deleted (a file in use) don't stop the others. The error toast names them
/// and the program holding them, the operation center records the failure, the failed item stays
/// in the bin, and Close dismisses the toast.
#[gpui::test]
fn deleting_from_the_bin_reports_items_that_failed(cx: &mut TestAppContext) {
    use crate::op_center::JobState;
    let shell = Arc::new(FakeShell::default());
    shell.fail_delete.lock().push((
        PathBuf::from(r"C:\o\held.docx"),
        FailReason::InUse,
        vec![crate::shell::Holder {
            app: "Microsoft Word".into(),
            pid: 4242,
        }],
    ));
    let (_, cx) = open_recycle_page(cx, &shell, &["a.txt", "held.docx", "c.txt"]);

    // All three, by Ctrl+A in the list.
    click_row(cx, "a.txt");
    cx.simulate_keystrokes("ctrl-a");
    assert_eq!(bin_selected(cx), ["a.txt", "held.docx", "c.txt"]);
    assert!(press(cx, &t!("recycle.purge")));
    answer(cx, true);
    wait_screen(cx, "deleted the rest", |cx| {
        !purging(cx) && bin_rows(cx) == ["held.docx"]
    });
    assert_eq!(*shell.purged.lock(), ["a.txt", "c.txt"]);
    let failure = bin_alerts(cx).into_iter().next().expect("an error toast");
    assert!(
        failure.contains("held.docx") && failure.contains("Microsoft Word"),
        "{failure}"
    );
    assert!(
        matches!(purge_job(cx), Some((JobState::Failed(why), ..)) if why.contains("held.docx")),
        "{:?}",
        purge_job(cx)
    );

    click_drawn(cx, "recycle-error-action-0");
    assert_eq!(bin_alerts(cx), Vec::<String>::new());
    assert!(cx.debug_bounds("recycle-error-action-0").is_none());
}

/// Closing and reopening the page while the bin empties doesn't forget that it is emptying: the
/// new page shows it running and can't start emptying the same items again, and it shows what is
/// left once it ends.
#[gpui::test]
fn reopening_the_bin_while_it_empties_keeps_it_busy(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (gate_tx, gate) = flume::unbounded();
    *shell.purge_gate.lock() = Some(gate);
    let (ws, cx) = open_recycle_page(cx, &shell, &["a.txt", "b.txt"]);
    assert!(press(cx, &t!("recycle.empty_bin")));
    answer(cx, true);

    // Back leaves the bin for the folder it was opened over, which closes the page.
    click_drawn(cx, "back");
    cx.run_until_parked();
    open_recycle(cx);
    assert!(
        ws.update(cx, |ws, _| ws.recycle_for_test()).is_some(),
        "page should be open again"
    );
    wait_screen(cx, "listed again", |cx| bin_rows(cx) == ["a.txt", "b.txt"]);
    assert!(purging(cx));
    assert!(!offers_whole_bin(cx), "Empty is not offered while emptying");
    assert_eq!(bin_status(cx), t!("recycle.purging"));
    cx.executor().advance_clock(crate::op_center::TOAST_DELAY);
    cx.run_until_parked();
    assert!(cx.debug_bounds("toast-ops-action-0").is_some(), "Cancel");

    for _ in 0..2 {
        gate_tx.send(()).unwrap();
    }
    wait_screen(cx, "emptied", |cx| !purging(cx) && bin_rows(cx).is_empty());
    assert_eq!(*shell.purged.lock(), ["a.txt", "b.txt"], "each item once");
}

/// A drive pulled out under a tab showing the Recycle Bin: the tab's folder moves off the drive,
/// but the Recycle Bin stays open (it used to close, as if the user had navigated away).
#[gpui::test]
fn the_recycle_bin_stays_open_when_its_tabs_drive_is_removed(cx: &mut TestAppContext) {
    let home = std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("C:\\"), PathBuf::from);
    let fs = FakeFs::new();
    fs.insert_dir(r"E:\photos", vec![file("a.jpg", 1)]);
    fs.insert_dir(home.clone(), vec![file("b.txt", 1)]);
    let (ws, cx) = setup_workspace(cx, fs, r"E:\photos");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", loaded(r"E:\photos"));
    open_recycle(cx);
    cx.run_until_parked();
    let shown = shown_page;
    let bin = shown(cx);
    assert!(bin.is_some(), "the Recycle Bin shows");

    cx.cx
        .update(|cx| crate::workspace::leave_drive_everywhere(Path::new(r"E:\"), cx));
    let home_str = home.to_string_lossy().into_owned();
    wait_until(cx, &view, "moved off the drive", loaded(&home_str));
    assert_eq!(shown(cx), bin, "the Recycle Bin is still open");
}

/// The folder the Recycle Bin returns to after its tab's drive is removed is the user folder
/// with a clean history: nothing of the drive comes along (Back would open a folder that is gone).
#[gpui::test]
fn the_recycle_bin_tab_keeps_nothing_of_a_removed_drive(cx: &mut TestAppContext) {
    let home = std::env::var_os("USERPROFILE").map_or_else(|| PathBuf::from("C:\\"), PathBuf::from);
    let fs = FakeFs::new();
    fs.insert_dir(r"E:\photos", vec![dir("trip")]);
    fs.insert_dir(r"E:\photos\trip", vec![file("a.jpg", 1)]);
    fs.insert_dir(home.clone(), vec![file("b.txt", 1)]);
    let (ws, cx) = setup_workspace(cx, fs, r"E:\photos");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", loaded(r"E:\photos"));
    view.update(cx, |v, cx| {
        v.navigate(PathBuf::from(r"E:\photos\trip"), NavKind::New, cx);
    });
    wait_until(cx, &view, "trip", loaded(r"E:\photos\trip"));
    assert!(
        view.update(cx, |v, _| v.history.can_go_back()),
        "it has a way back"
    );
    open_recycle(cx);
    cx.run_until_parked();

    cx.cx
        .update(|cx| crate::workspace::leave_drive_everywhere(Path::new(r"E:\"), cx));
    let home_str = home.to_string_lossy().into_owned();
    wait_until(cx, &view, "moved off the drive", loaded(&home_str));
    assert!(shown_page(cx).is_some(), "the Recycle Bin is still open");
    view.update(cx, |v, _| {
        assert!(!v.history.can_go_back(), "no way back to the drive");
        assert!(!v.history.can_go_forward());
    });
}

/// Opens the Recycle Bin page over `C:\o` with `shell`'s fake bin, without waiting for a listing.
fn open_bin_page<'a>(
    cx: &'a mut TestAppContext,
    shell: &Arc<FakeShell>,
) -> (
    Entity<crate::recycle_bin::RecycleBin>,
    &'a mut VisualTestContext,
) {
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", vec![file("a.txt", 1)]);
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::clone(shell), r"C:\o");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "load", loaded(r"C:\o"));
    read_bin(cx);
    open_recycle(cx);
    let page = ws
        .update(cx, |ws, _| ws.recycle_for_test())
        .expect("page should be open");
    (page, cx)
}

/// Scrolls the Recycle Bin's list to its end with the wheel.
fn scroll_bin_to_end(cx: &mut VisualTestContext) {
    let list = cx
        .debug_bounds("recycle-list")
        .expect("the list is drawn")
        .center();
    cx.simulate_event(gpui::ScrollEvent {
        position: list,
        delta: gpui::ScrollDelta::Lines(gpui::point(0., -1_000_000.)),
        ..gpui::ScrollEvent::default()
    });
    cx.run_until_parked();
}

/// #660: a bin of 20,000 items, big folders among them, read slowly. The first items show as
/// soon as they are read, without waiting for the rest; Restore all and Empty wait for the whole
/// bin; window activation meanwhile doesn't start the listing over (it used to, so a slow bin
/// never showed); and the listing ends with every item, newest first, and no "Loading" left.
#[gpui::test]
fn a_big_bin_shows_its_first_items_while_the_rest_is_read(cx: &mut TestAppContext) {
    const TOTAL: usize = 20_000;
    const CHUNK: usize = 500;
    const FOLDER: u64 = 5 << 30;
    let shell = Arc::new(FakeShell::default());
    let (gate_tx, gate) = flume::unbounded();
    *shell.recycle_gate.lock() = Some(gate);
    shell.recycle_chunk.store(CHUNK, Ordering::Relaxed);
    *shell.recycled.lock() = (0..TOTAL)
        .map(|ix| {
            let folder = ix % 10 == 0;
            crate::shell::RecycledItem {
                now: format!(r"C:\$Recycle.Bin\S-1\$R{ix:06}"),
                name: if folder {
                    format!("folder {ix}")
                } else {
                    format!("file {ix}.txt")
                },
                from: PathBuf::from(r"C:\o"),
                deleted: Some(std::time::UNIX_EPOCH + Duration::from_secs(ix as u64)),
                size: if folder { FOLDER } else { 1 },
                is_dir: folder,
            }
        })
        .collect();
    let (page, cx) = open_bin_page(cx, &shell);

    // The first batch shows while the rest waits on the slow bin.
    wait_screen(cx, "the first batch", |cx| bin_count(cx) == CHUNK as u64);
    assert_eq!(bin_message(cx), None, "the items show, not Loading");
    assert_eq!(
        bin_status(cx),
        tn!("recycle.listing", CHUNK).into_owned(),
        "the rest is still read"
    );
    assert!(!offers_whole_bin(cx), "Restore all and Empty wait");

    // Window activation goes on with the listing running, rather than starting over.
    for _ in 0..3 {
        page.update(cx, crate::recycle_bin::RecycleBin::refresh);
        cx.run_until_parked();
    }
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), 1);

    for _ in 1..TOTAL / CHUNK {
        gate_tx.send(()).unwrap();
    }
    // The listing ends: the status gives the whole bin's count and size.
    let folders = (TOTAL / 10) as u64;
    let size = folders * FOLDER + (TOTAL as u64 - folders);
    let summary = tn!(
        "recycle.summary",
        TOTAL,
        size = arkeo_core::format::format_size(size)
    )
    .into_owned();
    wait_screen(cx, "the whole bin", |cx| bin_status(cx) == summary);
    assert_eq!(bin_count(cx), TOTAL as u64);
    assert_eq!(
        bin_rows(cx).first().map(String::as_str),
        Some("file 19999.txt"),
        "newest first"
    );
    scroll_bin_to_end(cx);
    assert_eq!(bin_rows(cx).last().map(String::as_str), Some("folder 0"));
    assert_eq!(bin_message(cx), None);
    assert!(offers_whole_bin(cx));
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), 1);
}

/// #660: a bin that can't be listed says why instead of staying on "Loading": with nothing read,
/// the reason shows in place of the list; with a part read, those items show and the reason is in
/// a toast, and Restore all and Empty wait for a whole listing.
#[gpui::test]
fn a_bin_that_cant_be_listed_says_why_instead_of_loading(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    *shell.recycle_error.lock() = Some("The bin can't be read".to_owned());
    let (page, cx) = open_bin_page(cx, &shell);
    // The reason shows in place of the list, not "Loading".
    wait_screen(cx, "the listing ends", |cx| {
        bin_message(cx).as_deref() == Some("The bin can't be read")
    });

    // Part of it read.
    let item = |name: &str, secs: u64| crate::shell::RecycledItem {
        now: format!(r"C:\$Recycle.Bin\S-1\$R{name}"),
        name: name.to_owned(),
        from: PathBuf::from(r"C:\o"),
        deleted: Some(std::time::UNIX_EPOCH + Duration::from_secs(secs)),
        size: 1,
        is_dir: false,
    };
    *shell.recycled.lock() = vec![item("a.txt", 100), item("b.txt", 200)];
    page.update(cx, crate::recycle_bin::RecycleBin::reload);
    // The listing ends with the reason in a toast.
    wait_screen(cx, "partly listed", |cx| {
        bin_alerts(cx) == ["The bin can't be read"]
    });
    assert_eq!(bin_rows(cx), ["b.txt", "a.txt"]);
    assert_eq!(
        bin_message(cx),
        None,
        "the items show, not Loading or the reason"
    );
    assert!(!offers_whole_bin(cx), "only part of the bin is listed");

    // Readable again: the whole bin.
    *shell.recycle_error.lock() = None;
    page.update(cx, crate::recycle_bin::RecycleBin::reload);
    wait_screen(cx, "listed whole", offers_whole_bin);
    assert_eq!(bin_rows(cx), ["b.txt", "a.txt"]);
}

/// Opens the actual sidebar context menu and chooses Empty, without navigating to the page.
fn ask_sidebar_empty(cx: &mut VisualTestContext) {
    side_menus::right_click(cx, "open-recycle");
    assert_eq!(
        side_menus::labels(cx).expect("the bin menu is open"),
        [
            t!("sidebar.open_in_new_tab").into_owned(),
            t!("recycle.empty_bin").into_owned(),
            t!("sidebar.remove_favorite").into_owned(),
        ],
        "Empty stays between Open in new tab and Remove from favorites"
    );
    side_menus::pick(cx, &t!("recycle.empty_bin"));
}

fn bulk_job(cx: &mut VisualTestContext) -> Option<crate::op_center::JobState> {
    cx.update(|_, cx| {
        crate::op_center::OpCenter::jobs(cx)
            .iter()
            .find(|job| job.verb == crate::op_center::EMPTY_RECYCLE_VERB)
            .map(|job| job.state.clone())
    })
}

/// No bin page or contents need to load to ask, cancel or run. Windows' API supplies no counts
/// or cancellation: the operations card must spin, not offer a fake Cancel or claim "0 items".
#[gpui::test]
fn sidebar_empty_confirms_then_runs_without_listing(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (release, gate) = flume::unbounded();
    *shell.empty_gate.lock() = Some(gate);
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", vec![file("a.txt", 1)]);
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::clone(&shell), r"C:\o");
    read_bin(cx);

    ask_sidebar_empty(cx);
    assert!(asking(cx));
    assert!(
        Screen::read(cx)
            .with_role("AlertDialog")
            .next()
            .unwrap()
            .description()
            .contains("cannot be undone")
    );
    answer(cx, false);
    assert!(!asking(cx));
    assert_eq!(shell.empty_calls.load(Ordering::Relaxed), 0);
    assert!(bulk_job(cx).is_none());
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), 0);

    cx.update(|_, cx| crate::workspace::bind_keys(cx));
    ask_sidebar_empty(cx);
    cx.simulate_keystrokes("escape");
    cx.run_until_parked();
    assert!(!asking(cx));
    assert_eq!(shell.empty_calls.load(Ordering::Relaxed), 0);

    ask_sidebar_empty(cx);
    answer(cx, true);
    wait_screen(cx, "bulk worker not started", |_| {
        shell.empty_calls.load(Ordering::Relaxed) == 1
    });
    assert!(ws.update(cx, |ws, _| ws.recycle_for_test()).is_none());
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), 0);
    assert!(matches!(
        bulk_job(cx),
        Some(crate::op_center::JobState::Running)
    ));
    cx.update(|_, cx| {
        let job = crate::op_center::OpCenter::jobs(cx).last().unwrap();
        assert!(!job.cancellable());
        assert!(job.fraction().is_none());
        assert_eq!(job.detail(), t!("recycle.empty_running"));
        assert!(job.undo.is_none());
        assert!(crate::recycle_bin::RecycleBin::is_busy(cx));
        assert!(crate::recycle_bin::RecycleBin::begin_empty(cx).is_none());
    });
    click_drawn(cx, "op-center");
    assert!(cx.debug_bounds("op-center-row-0").is_some());
    assert!(
        cx.debug_bounds("op-center-action-0").is_none(),
        "no fake Cancel"
    );

    release.send(()).unwrap();
    wait_screen(cx, "bulk empty did not finish", |cx| {
        matches!(bulk_job(cx), Some(crate::op_center::JobState::Done { .. }))
    });
    cx.update(|_, cx| {
        let job = crate::op_center::OpCenter::jobs(cx).last().unwrap();
        assert!(job.detail().starts_with("Recycle Bin emptied"));
        assert!(job.undo.is_none());
        assert!(!crate::recycle_bin::RecycleBin::is_busy(cx));
    });
    assert!(
        shell.purged.lock().is_empty(),
        "not the enumerated purge path"
    );
    assert_eq!(shell.empty_calls.load(Ordering::Relaxed), 1);
}

/// Failure stays in operations, releases the shared guard and lets a later confirmation retry.
/// An already empty bin is valid too; it must not require a count/listing first.
#[gpui::test]
fn sidebar_empty_reports_errors_and_can_run_again(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    *shell.empty_error.lock() = Some("access denied".into());
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", Vec::new());
    let (_, cx) = setup_recycle_workspace(cx, fs, Arc::clone(&shell), r"C:\o");
    read_bin(cx);
    ask_sidebar_empty(cx);
    answer(cx, true);
    wait_screen(
        cx,
        "missing failure",
        |cx| matches!(bulk_job(cx), Some(crate::op_center::JobState::Failed(why)) if why.contains("access denied")),
    );
    cx.update(|_, cx| assert!(!crate::recycle_bin::RecycleBin::is_busy(cx)));
    *shell.empty_error.lock() = None;
    ask_sidebar_empty(cx);
    answer(cx, true);
    wait_screen(cx, "second call not finished", |cx| {
        cx.update(|_, cx| {
            let jobs = crate::op_center::OpCenter::jobs(cx);
            jobs.len() == 2 && matches!(jobs[1].state, crate::op_center::JobState::Done { .. })
        })
    });
    assert_eq!(shell.empty_calls.load(Ordering::Relaxed), 2);
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), 0);
}

/// A loaded page shares the slot with the sidebar, disables restore/purge while bulk empty is
/// active, and reloads when it ends rather than keeping the old records on screen.
#[gpui::test]
fn sidebar_empty_refreshes_open_bin_and_blocks_page_operations(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (release, gate) = flume::unbounded();
    *shell.empty_gate.lock() = Some(gate);
    let (_, cx) = open_recycle_page(cx, &shell, &["a.txt", "b.txt"]);
    click_row(cx, "a.txt");
    ask_sidebar_empty(cx);
    answer(cx, true);
    wait_screen(cx, "worker not started", |_| {
        shell.empty_calls.load(Ordering::Relaxed) == 1
    });
    assert!(!offers_whole_bin(cx));
    assert!(!press(cx, &t!("recycle.restore")));
    assert!(!press(cx, &t!("recycle.purge")));
    assert!(shell.undone.lock().is_empty());
    assert!(shell.purged.lock().is_empty());
    release.send(()).unwrap();
    wait_screen(cx, "page did not refresh", |cx| {
        bin_rows(cx).is_empty()
            && matches!(bulk_job(cx), Some(crate::op_center::JobState::Done { .. }))
    });
    assert!(shell.recycle_listings.load(Ordering::Relaxed) >= 2);
}

/// Completion must not depend on a live initiating Workspace or page. A closed window cannot
/// leave every other window permanently stuck behind the global busy guard.
#[gpui::test]
fn sidebar_empty_finishes_after_its_window_closes(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (release, gate) = flume::unbounded();
    *shell.empty_gate.lock() = Some(gate);
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", Vec::new());
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::clone(&shell), r"C:\o");
    read_bin(cx);
    ask_sidebar_empty(cx);
    answer(cx, true);
    wait_screen(cx, "worker not started", |_| {
        shell.empty_calls.load(Ordering::Relaxed) == 1
    });
    cx.update(|window, _| window.remove_window());
    drop(ws);
    release.send(()).unwrap();
    wait_screen(cx, "lost completion after closing window", |cx| {
        cx.cx.update(|cx| {
            matches!(
                crate::op_center::OpCenter::jobs(cx)
                    .last()
                    .map(|job| &job.state),
                Some(crate::op_center::JobState::Done { .. })
            )
        })
    });
    cx.cx
        .update(|cx| assert!(!crate::recycle_bin::RecycleBin::is_busy(cx)));
}

/// Two windows can both ask while idle, but answering the older confirmation while the other
/// window is emptying must not issue a second native call. Page restore and purge share this slot.
#[gpui::test]
fn sidebar_empty_rechecks_the_shared_slot_across_windows(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (release, gate) = flume::unbounded();
    *shell.empty_gate.lock() = Some(gate);
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", Vec::new());
    let mut other_app = cx.clone();
    let (_, first) = setup_recycle_workspace(cx, Arc::clone(&fs), Arc::clone(&shell), r"C:\o");
    let (_, second) = setup_recycle_workspace(&mut other_app, fs, Arc::clone(&shell), r"C:\o");
    read_bin(first);
    read_bin(second);
    ask_sidebar_empty(first);
    ask_sidebar_empty(second);
    assert!(asking(first) && asking(second));
    answer(first, true);
    wait_screen(first, "first worker not started", |_| {
        shell.empty_calls.load(Ordering::Relaxed) == 1
    });
    answer(second, true);
    assert!(!asking(second));
    second.update(|_, cx| assert_eq!(crate::op_center::OpCenter::jobs(cx).len(), 1));
    assert_eq!(shell.empty_calls.load(Ordering::Relaxed), 1);
    release.send(()).unwrap();
    wait_screen(second, "other window lost result", |cx| {
        matches!(bulk_job(cx), Some(crate::op_center::JobState::Done { .. }))
    });
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), 0);
}

/// A page purge already running disables the sidebar entry too. This also protects restores,
/// which use exactly the same global slot rather than a separate sidebar-only busy flag.
#[gpui::test]
fn sidebar_empty_cannot_start_during_a_page_purge(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (release, gate) = flume::unbounded();
    *shell.purge_gate.lock() = Some(gate);
    let (_, cx) = open_recycle_page(cx, &shell, &["a.txt"]);
    assert!(press(cx, &t!("recycle.empty_bin")));
    answer(cx, true);
    side_menus::right_click(cx, "open-recycle");
    side_menus::pick(cx, &t!("recycle.empty_bin"));
    assert!(!asking(cx));
    assert_eq!(shell.empty_calls.load(Ordering::Relaxed), 0);
    assert!(bulk_job(cx).is_none());
    release.send(()).unwrap();
    wait_screen(cx, "page purge did not finish", |cx| {
        !purging(cx) && bin_rows(cx).is_empty()
    });
}

fn wait_bin_rows(cx: &mut VisualTestContext, what: &str, names: &[&str]) {
    wait_screen(cx, what, |cx| bin_rows(cx) == names);
}

fn changed_item(name: &str) -> crate::shell::RecycledItem {
    crate::shell::RecycledItem {
        now: format!(r"C:\$Recycle.Bin\S-1\$R{name}"),
        name: name.into(),
        from: PathBuf::from(r"C:\o"),
        deleted: Some(std::time::UNIX_EPOCH + Duration::from_secs(2000)),
        size: 1,
        is_dir: false,
    }
}

/// The toolbar previously refreshed the folder hidden underneath the bin. All three explicit
/// refresh routes must read the bin again without changing the tab, page or selected item.
#[gpui::test]
fn the_bin_refreshes_from_the_toolbar_f5_and_ctrl_r(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (ws, cx) = open_recycle_page(cx, &shell, &["old.txt"]);
    let page = ws.update(cx, |ws, _| ws.recycle_for_test()).unwrap();
    cx.update(|_, cx| {
        crate::workspace::bind_keys(cx);
        crate::explorer::bind_keys(cx);
    });
    click_row(cx, "old.txt");
    shell.recycled.lock().push(changed_item("toolbar.txt"));
    click_drawn(cx, "refresh");
    wait_bin_rows(
        cx,
        "toolbar refreshed the folder instead of the bin",
        &["toolbar.txt", "old.txt"],
    );
    assert_eq!(bin_selected(cx), ["old.txt"]);

    for (key, name) in [("f5", "f5.txt"), ("ctrl-r", "ctrl-r.txt")] {
        *shell.recycled.lock() = vec![changed_item(name)];
        cx.update(|window, cx| {
            window.focus(&gpui::Focusable::focus_handle(page.read(cx), cx), cx);
        });
        cx.simulate_keystrokes(key);
        wait_bin_rows(cx, key, &[name]);
        assert_eq!(ws.update(cx, |ws, _| ws.recycle_for_test()).unwrap(), page);
    }
}

/// A completed delete in another pane (the same path used by a drop onto the bin) updates an
/// already open page without window activation, closing/reopening, or manual refresh.
#[gpui::test]
fn a_delete_updates_the_open_bin_without_reactivation(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let fs = FakeFs::new();
    fs.insert_dir(r"C:\o", vec![file("deleted.txt", 1)]);
    let worker_fs = Arc::clone(&fs);
    let worker_shell = Arc::downgrade(&shell);
    *shell.on_op.lock() = Some(Box::new(move |op| {
        if let FileOp::Delete {
            paths,
            recycle: true,
        } = op
        {
            for path in paths {
                let name = path.file_name().unwrap().to_str().unwrap();
                worker_fs.remove(Path::new(r"C:\o"), name);
                worker_fs.emit_changed(Path::new(r"C:\o"), &[name]);
                worker_shell
                    .upgrade()
                    .unwrap()
                    .recycled
                    .lock()
                    .push(changed_item(name));
            }
        }
    }));
    let (ws, cx) = setup_recycle_workspace(cx, fs, Arc::clone(&shell), r"C:\o");
    let view = ws.update(cx, |ws, _| ws.active_view().clone());
    wait_until(cx, &view, "source loaded", loaded(r"C:\o"));
    read_bin(cx);
    open_recycle(cx);
    wait_screen(cx, "initial bin", |cx| {
        bin_message(cx) == Some(t!("recycle.empty").into_owned())
    });
    cx.update(|window, cx| {
        crate::settings::SettingsStore::global(cx).update(cx, |store, cx| {
            store.update(|settings| settings.confirm_recycle = false, cx);
        });
        view.update(cx, |view, cx| {
            view.delete_dropped(vec![PathBuf::from(r"C:\o\deleted.txt")], true, window, cx);
        });
    });
    wait_until(cx, &view, "delete finished", |view| {
        view.running.count() == 0 && names(view).is_empty()
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    wait_bin_rows(cx, "bin missed completed delete", &["deleted.txt"]);
}

/// A burst gets one refresh. A change during a slow listing is retained for one trailing
/// refresh, rather than cancelling/restarting it forever or silently losing the change.
#[gpui::test]
fn bin_change_notifications_are_coalesced_without_losing_inflight_changes(cx: &mut TestAppContext) {
    let shell = Arc::new(FakeShell::default());
    let (_, cx) = open_recycle_page(cx, &shell, &["old.txt"]);
    let initial = shell.recycle_listings.load(Ordering::Relaxed);
    *shell.recycled.lock() = vec![changed_item("one.txt"), changed_item("two.txt")];
    shell.recycle_chunk.store(1, Ordering::Relaxed);
    let (release, gate) = flume::unbounded();
    *shell.recycle_gate.lock() = Some(gate);
    cx.update(|_, cx| {
        for _ in 0..1000 {
            crate::recycle_bin::contents_changed(cx);
        }
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(300));
    wait_shell_in(cx, "refresh starts", || {
        shell.recycle_listings.load(Ordering::Relaxed) == initial + 1
    });
    shell.recycled.lock().push(changed_item("three.txt"));
    cx.update(|_, cx| {
        for _ in 0..1000 {
            crate::recycle_bin::contents_changed(cx);
        }
    });
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(300));
    assert_eq!(
        shell.recycle_listings.load(Ordering::Relaxed),
        initial + 1,
        "do not restart the listing"
    );
    *shell.recycle_gate.lock() = None;
    release.send(()).unwrap();
    wait_bin_rows(cx, "original listing finishes", &["one.txt", "two.txt"]);
    cx.executor().advance_clock(Duration::from_millis(300));
    wait_bin_rows(
        cx,
        "trailing refresh lost new item",
        &["one.txt", "three.txt", "two.txt"],
    );
    assert_eq!(shell.recycle_listings.load(Ordering::Relaxed), initial + 2);
}

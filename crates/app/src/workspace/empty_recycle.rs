//! Sidebar bulk Empty Recycle Bin: confirmation without opening/listing the bin, then Windows'
//! background operation tracked in the shared operation center. Permanently deleted: no Undo.

use gpui::{App, ClickEvent, Context, FocusHandle, KeyBinding, Window, actions, prelude::*};
use rust_i18n::t;
use std::sync::Arc;

use super::Workspace;
use crate::components::{Button, Dialog, DialogButtons};
use crate::recycle_bin::RecycleBin;

actions!(workspace, [CancelEmptyRecycle]);
const CONTEXT: &str = "EmptyRecycleDialog";

pub(super) fn bind_keys(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("escape", CancelEmptyRecycle, Some(CONTEXT))]);
}

pub(super) struct EmptyRecycleAsk {
    focus: FocusHandle,
    previous: Option<FocusHandle>,
}

impl Workspace {
    /// Only opens a confirmation. Does not open a tab, enumerate records or touch disk contents.
    pub(super) fn ask_empty_recycle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if RecycleBin::is_busy(cx) || self.empty_recycle.is_some() {
            return;
        }
        let focus = cx.focus_handle();
        let previous = window.focused(cx);
        window.focus(&focus, cx);
        self.empty_recycle = Some(EmptyRecycleAsk { focus, previous });
        cx.notify();
    }

    fn cancel_empty_recycle(
        &mut self,
        _: &CancelEmptyRecycle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(ask) = self.empty_recycle.take() {
            if let Some(previous) = ask.previous {
                window.focus(&previous, cx);
            }
            cx.notify();
        }
    }

    fn confirm_empty_recycle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Revalidate the global slot when answering, not only when opening the confirmation:
        // another window may have started restoring or emptying while this dialog was open.
        if self.empty_recycle.is_none() {
            return;
        }
        self.cancel_empty_recycle(&CancelEmptyRecycle, window, cx);
        let Some(id) = RecycleBin::begin_empty(cx) else {
            return;
        };
        let shell = Arc::clone(&self.services.shell);
        let (tx, rx) = flume::bounded(1);
        crate::platform::spawn_thread("empty-recycle", move || {
            let _ = tx.send(shell.recycle_empty());
        });
        cx.spawn(async move |_, cx| {
            let result = match rx.recv_async().await {
                Ok(result) => result.map_err(|error| error.to_string()),
                Err(_) => Err(t!("ops.crashed").into_owned()),
            };
            // Deliberately not a weak Workspace update: closing the originating window must
            // not strand the shared slot or lose the result. Refresh capacity in other windows
            // too, including when Windows partially deleted items before returning an error.
            cx.update(|cx| {
                RecycleBin::finish_empty(cx, id, &result);
                for handle in cx.windows() {
                    if let Some(handle) = handle.downcast::<Workspace>() {
                        let _ = handle.update(cx, |workspace, _, cx| {
                            workspace.refresh_disk_space(cx);
                        });
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn render_empty_recycle(&self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let ask = self.empty_recycle.as_ref()?;
        Some(
            Dialog::new(
                "empty-recycle-dialog",
                t!("recycle.confirm_empty_title").into_owned(),
            )
            .alert(true)
            .message(t!("recycle.confirm_empty_all").into_owned())
            .key_context(CONTEXT)
            .focus_scope(&ask.focus)
            .on_action(cx.listener(Self::cancel_empty_recycle))
            .on_dismiss(cx.listener(|this, _: &gpui::MouseDownEvent, window, cx| {
                this.cancel_empty_recycle(&CancelEmptyRecycle, window, cx);
            }))
            .buttons(
                DialogButtons::new(
                    Button::new("empty-recycle-cancel", t!("confirm.cancel").into_owned())
                        .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.cancel_empty_recycle(&CancelEmptyRecycle, window, cx);
                        })),
                    Button::new(
                        "empty-recycle-confirm",
                        t!("recycle.empty_bin").into_owned(),
                    )
                    .on_click(cx.listener(
                        |this, _: &ClickEvent, window, cx| {
                            this.confirm_empty_recycle(window, cx);
                        },
                    )),
                )
                .danger(true),
            )
            .into_any_element(),
        )
    }
}

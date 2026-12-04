use super::{
    view::{column, log_panel, muted, row, section},
    *,
};
use gpui_component::{
    Disableable,
    button::{Button, ButtonVariants},
    input::Input,
};

const PRECEDENCE: &str =
    "TLP reads drop-ins before /etc/tlp.conf. Settings in /etc/tlp.conf take precedence.";

pub(super) struct DropIns {
    names: Vec<String>,
    editor: Option<DropInEditor>,
}

struct DropInEditor {
    name: String,
    original: String,
    input: Entity<InputState>,
    preview: Option<Preview>,
}

impl DropInEditor {
    fn dirty(&self, cx: &App) -> bool {
        self.input.read(cx).value().as_ref() != self.original
    }
}

impl TlpUi {
    pub(super) fn show_drop_ins(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_apply() {
            return;
        }
        self.message = None;
        match system::drop_in_names() {
            Ok(names) => {
                self.drop_ins = Some(DropIns {
                    names,
                    editor: None,
                });
                self.focus.focus(window);
            }
            Err(err) => self.message = Some((true, format!("{err:#}"))),
        }
        cx.notify();
    }

    fn open_drop_in(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(browser) = self.drop_ins.as_mut().filter(|b| b.editor.is_none()) else {
            return;
        };
        self.message = None;
        match system::read_drop_in(name) {
            Ok(original) => {
                let input = cx.new(|cx| {
                    InputState::new(window, cx)
                        .multi_line(true)
                        .default_value(original.clone())
                });
                input.update(cx, |input, cx| input.focus(window, cx));
                cx.subscribe(&input, |_, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        cx.notify();
                    }
                })
                .detach();
                browser.editor = Some(DropInEditor {
                    name: name.to_owned(),
                    original,
                    input,
                    preview: None,
                });
            }
            Err(err) => self.message = Some((true, format!("Could not open {name}: {err:#}"))),
        }
        cx.notify();
    }

    pub(super) fn drop_in_dirty(&self, cx: &App) -> bool {
        self.drop_ins
            .as_ref()
            .and_then(|b| b.editor.as_ref())
            .is_some_and(|editor| editor.dirty(cx))
    }

    pub(super) fn close_drop_in_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(browser) = &mut self.drop_ins {
            browser.editor = None;
        }
        self.message = None;
        self.focus.focus(window);
        cx.notify();
    }

    pub(super) fn review_drop_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.confirm.is_some() {
            return;
        }
        let Some(editor) = self.drop_ins.as_mut().and_then(|b| b.editor.as_mut()) else {
            return;
        };
        if editor.preview.is_some() || !editor.dirty(cx) {
            return;
        }
        let updated = editor.input.read(cx).value().to_string();
        let path = format!("{}/{}", system::DROP_IN_DIR, editor.name);
        let diff = similar::TextDiff::from_lines(&editor.original, &updated)
            .unified_diff()
            .header(&path, &path)
            .context_radius(2)
            .to_string();
        editor.preview = Some(Preview { updated, diff });
        self.message = None;
        self.focus.focus(window);
        cx.notify();
    }

    fn save_drop_in(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.model.demo || self.needs_reload || !self.changes.is_empty() {
            return;
        }
        let Some(editor) = self.drop_ins.as_ref().and_then(|b| b.editor.as_ref()) else {
            return;
        };
        let Some(preview) = &editor.preview else {
            return;
        };
        let name = editor.name.clone();
        let request = SaveRequest {
            original: editor.original.clone(),
            updated: preview.updated.clone(),
        };
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async move {
            system::save_drop_in(name, request)?;
            Ok::<_, anyhow::Error>(Model::load(false))
        });
        cx.spawn_in(window, async move |entity, cx| {
            let result = work.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                this.message = Some(match result {
                    Err(err) => (true, format!("Not saved. Your edits are still pending. {err:#}")),
                    Ok(reload) => {
                        this.drop_ins = None;
                        match reload {
                            Ok(model) => {
                                this.replace_model(model);
                                (false, "Drop-in saved, not applied. Use Apply saved settings in the top bar to apply it.".into())
                            }
                            Err(err) => {
                                this.needs_reload = true;
                                (true, format!("Drop-in saved to disk, but could not reload settings: {err:#}"))
                            }
                        }
                    }
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn drop_ins_view(&self, browser: &DropIns, cx: &mut Context<Self>) -> Div {
        let body = column()
            .flex_1()
            .min_h_0()
            .max_w(px(1050.))
            .w_full()
            .mx_auto()
            .p_6()
            .gap_4();
        let Some(editor) = &browser.editor else {
            return body
                .child(section("Drop-in files", PRECEDENCE))
                .child(muted("Open an existing file in /etc/tlp.d. This editor does not create or delete files."))
                .child(if browser.names.is_empty() {
                    muted("No regular .conf files found.").into_any_element()
                } else {
                    column().id("drop-in-list").min_h_0().overflow_y_scroll().gap_2().children(
                        browser.names.iter().enumerate().map(|(index, name)| {
                            let name = name.clone();
                            Button::new(("open-drop-in", index)).outline().label(name.clone())
                                .on_click(cx.listener(move |this, _, window, cx| this.open_drop_in(&name, window, cx)))
                        }),
                    ).into_any_element()
                })
                .child(row().justify_end().child(
                    Button::new("close-drop-ins").outline().label("Back to Diagnostics")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.drop_ins = None;
                            this.message = None;
                            this.focus.focus(window);
                            cx.notify();
                        })),
                ));
        };
        let path = format!("{}/{}", system::DROP_IN_DIR, editor.name);
        if let Some(preview) = &editor.preview {
            body.child(section(format!("Review {path}"), PRECEDENCE))
                .child(log_panel("drop-in-diff", &preview.diff, true))
                .child(
                    row()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("edit-drop-in")
                                .outline()
                                .label("Keep editing")
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if let Some(editor) =
                                        this.drop_ins.as_mut().and_then(|b| b.editor.as_mut())
                                    {
                                        editor.preview = None;
                                        editor
                                            .input
                                            .update(cx, |input, cx| input.focus(window, cx));
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(
                            Button::new("save-drop-in")
                                .primary()
                                .label(if self.busy { "Saving…" } else { "Save only" })
                                .disabled(self.busy)
                                .on_click(
                                    cx.listener(|this, _, window, cx| {
                                        this.save_drop_in(window, cx)
                                    }),
                                ),
                        ),
                )
        } else {
            body.child(section(path, PRECEDENCE))
                .child(
                    div()
                        .flex_1()
                        .min_h_0()
                        .font_family("monospace")
                        .child(Input::new(&editor.input).h_full()),
                )
                .child(
                    row()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("cancel-drop-in")
                                .outline()
                                .label("Back to files")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    if this.drop_in_dirty(cx) {
                                        this.confirm = Some(Confirm::DiscardDropIn);
                                        cx.notify();
                                    } else {
                                        this.close_drop_in_editor(window, cx);
                                    }
                                })),
                        )
                        .child(
                            Button::new("review-drop-in")
                                .primary()
                                .label("Preview changes")
                                .disabled(!editor.dirty(cx))
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.review_drop_in(window, cx)
                                })),
                        ),
                )
        }
    }
}

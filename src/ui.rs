mod battery;
mod dropins;
#[cfg(test)]
mod tests;
mod view;

use crate::{
    config::{self, Changes, Model, Override, status_field},
    hardware::{self, DiskDevice, DiskListFill},
    runtime::{BatteryAction, BatterySupport, LiveProfile},
    system::{self, Device, SaveRequest},
};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;
use std::{cell::OnceCell, collections::HashMap};
pub use view::init_theme;

actions!(tlp_ui, [Find, Review, Close]);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scope {
    Category(usize),
    Diagnostics,
}

#[derive(Clone)]
enum Confirm {
    Close,
    Reload,
    Discard,
    DiscardDropIn,
    Battery(BatteryAction, String),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Inherit,
    Custom,
    Disabled,
}

struct Editor {
    id: String,
    inline: bool,
    mode: Mode,
    initial_mode: Mode,
    input: Entity<InputState>,
    initial_value: SharedString,
    devices: Vec<Device>,
    disk_fields: Vec<(String, String, Entity<InputState>)>,
    error: Option<String>,
}

impl Editor {
    // Opening an inline field can show a fallback or a merged value. Compare
    // against what the user saw on opening, not the stored override.
    fn dirty(&self, cx: &App) -> bool {
        self.mode != self.initial_mode
            || (self.mode == Mode::Custom
                && (self.input.read(cx).value() != self.initial_value
                    || self
                        .disk_fields
                        .iter()
                        .any(|(_, initial, field)| field.read(cx).value().as_ref() != initial)))
    }

    fn state(&self, cx: &App) -> Override {
        match self.mode {
            Mode::Inherit => Override::Inherit,
            Mode::Custom => {
                let raw = self.input.read(cx).value();
                let raw = raw.trim();
                if !self.disk_fields.is_empty() {
                    let values: Vec<_> = self
                        .disk_fields
                        .iter()
                        .map(|(_, _, field)| {
                            let v = field.read(cx).value();
                            let v = v.trim();
                            if v.is_empty() {
                                "keep".to_owned()
                            } else {
                                v.to_owned()
                            }
                        })
                        .collect();
                    if raw.is_empty()
                        || raw.split_whitespace().count() > values.len()
                        || self
                            .disk_fields
                            .iter()
                            .zip(&values)
                            .any(|((_, initial, _), value)| initial != value)
                    {
                        return Override::Custom(values.join(" "));
                    }
                }
                Override::Custom(raw.to_owned())
            }
            Mode::Disabled => Override::Disabled,
        }
    }
}

struct Preview {
    updated: String,
    diff: String,
}

struct Saved {
    reload: anyhow::Result<Model>,
    apply: Option<anyhow::Result<String>>,
}

pub struct TlpUi {
    model: Model,
    demo_requested: bool,
    needs_reload: bool,
    scope: Scope,
    changes: Changes,
    search: Entity<InputState>,
    search_index: OnceCell<HashMap<String, String>>,
    scroll: ScrollHandle,
    general_advanced: bool,
    focus: FocusHandle,
    editor: Option<Editor>,
    preview: Option<Preview>,
    drop_ins: Option<dropins::DropIns>,
    confirm: Option<Confirm>,
    message: Option<(bool, String)>,
    output: String,
    battery: Option<BatterySupport>,
    disks: Option<Vec<DiskDevice>>,
    busy: bool,
}

impl TlpUi {
    pub fn new(demo: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (model, message) = match Model::load(demo) {
            Ok(model) => (model, None),
            Err(err) => (
                Model::load(true).expect("bundled demo is valid"),
                Some((true, format!("{err:#} — showing demo data."))),
            ),
        };
        let search = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Search all settings…")
                .clean_on_escape()
        });
        cx.subscribe(&search, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.reset_scroll();
                cx.notify();
            }
        })
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self {
            output: model.status.clone(),
            model,
            message,
            demo_requested: demo,
            needs_reload: false,
            scope: Scope::Category(0),
            changes: Changes::new(),
            search,
            search_index: OnceCell::new(),
            scroll: ScrollHandle::new(),
            general_advanced: false,
            focus,
            editor: None,
            preview: None,
            drop_ins: None,
            confirm: None,
            battery: None,
            disks: None,
            busy: false,
        }
    }

    fn reset_scroll(&mut self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.focus.focus(window, cx);
    }

    fn navigate(&mut self, scope: Scope, window: &mut Window, cx: &mut Context<Self>) {
        self.scope = scope;
        self.editor = None;
        self.preview = None;
        self.clear_search(window, cx);
        self.reset_scroll();
        cx.notify();
    }

    fn base_page(&self) -> bool {
        self.confirm.is_none()
            && self.preview.is_none()
            && self.editor.is_none()
            && self.drop_ins.is_none()
    }

    fn close_requested(&mut self, _: &Close, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_close(window, cx) {
            window.remove_window();
        }
    }

    pub fn may_close(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.busy {
            return false;
        }
        let unsaved_editor = self.editor.as_ref().is_some_and(|editor| editor.dirty(cx));
        if self.changes.is_empty() && !unsaved_editor && !self.drop_in_dirty(cx) {
            return true;
        }
        self.confirm = Some(Confirm::Close);
        cx.notify();
        false
    }

    fn find(&mut self, _: &Find, window: &mut Window, cx: &mut Context<Self>) {
        if self.base_page() {
            if self.scope == Scope::Diagnostics {
                self.scope = Scope::Category(0);
            }
            self.search.update(cx, |input, cx| {
                input.focus(window, cx);
                input.select_all(window, cx);
            });
            cx.notify();
        }
    }

    fn open_editor(&mut self, id: &str, inline: bool, window: &mut Window, cx: &mut Context<Self>) {
        let setting = self.model.setting(id).expect("listed setting");
        let state = self.changes.get(id).unwrap_or(&setting.saved);
        let fallback = match setting.kind {
            "usblist" | "pcilist" | "disklist" => "",
            _ => setting.default.as_deref().unwrap_or_default(),
        };
        let (mode, value) = match state {
            Override::Inherit => (
                Mode::Inherit,
                setting
                    .effective
                    .as_deref()
                    .filter(|v| !v.is_empty())
                    .unwrap_or(fallback),
            ),
            Override::Custom(value) => (Mode::Custom, value.as_str()),
            Override::Append(value) => {
                (Mode::Custom, setting.effective.as_deref().unwrap_or(value))
            }
            Override::Disabled => (Mode::Disabled, fallback),
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(value.to_owned())
                .placeholder("Enter a TLP value")
                .validate(|value, _| !value.contains(['\r', '\n']))
        });
        let initial_value = input.read(cx).value();
        let mut last = initial_value.clone();
        cx.subscribe_in(&input, window, move |this, input, event, window, cx| {
            if inline && matches!(event, InputEvent::PressEnter { .. }) && this.confirm.is_none() {
                this.stage(window, cx);
            } else if matches!(event, InputEvent::Change) {
                // The input also reports Enter as a change with the same text.
                let value = input.read(cx).value();
                if value == last {
                    return;
                }
                last = value;
                if let Some(editor) = &mut this.editor {
                    editor.error = None;
                }
                cx.notify();
            }
        })
        .detach();
        let preserve_extra = matches!(state, Override::Custom(_) | Override::Append(_));
        let disk_fields = self.disk_fields(id, value, preserve_extra, window, cx);
        let devices = if setting.kind == "disklist" {
            self.disks.as_ref().map_or_else(
                || system::devices("disklist"),
                |disks| {
                    disks
                        .iter()
                        .map(|disk| Device {
                            value: disk.stable_id.clone(),
                            label: disk.name.clone(),
                        })
                        .collect()
                },
            )
        } else {
            system::devices(setting.kind)
        };
        let mode = if inline { Mode::Custom } else { mode };
        self.editor = Some(Editor {
            id: id.to_owned(),
            inline,
            mode,
            initial_mode: mode,
            input: input.clone(),
            initial_value,
            devices,
            disk_fields,
            error: None,
        });
        if inline {
            input.update(cx, |input, cx| input.focus(window, cx));
        } else {
            self.focus.focus(window, cx);
        }
        cx.notify();
    }

    fn set_editor_value(&mut self, value: String, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.as_mut().expect("open editor");
        editor
            .input
            .update(cx, |input, cx| input.set_value(value, window, cx));
        editor.error = None;
        cx.notify();
    }

    fn stage(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let editor = self.editor.as_ref().expect("open editor");
        let (id, state, inline) = (editor.id.clone(), editor.state(cx), editor.inline);
        if let Err(err) = self.stage_override(&id, state, inline) {
            self.editor.as_mut().expect("open editor").error = Some(err.to_string());
            cx.notify();
        } else {
            self.cancel_editor(window, cx);
        }
    }

    fn cancel_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.editor = None;
        self.focus.focus(window, cx);
        cx.notify();
    }

    fn stage_override(&mut self, id: &str, state: Override, inline: bool) -> anyhow::Result<()> {
        let setting = self.model.setting(id).expect("listed setting");
        // Returning an inline control to its inherited value also undoes the pending change.
        // Advanced options can still pin the same value as an explicit override.
        let unchanged = state == setting.saved
            || (inline
                && setting.saved == Override::Inherit
                && matches!(&state, Override::Custom(value) if setting.effective.as_ref() == Some(value)));
        if unchanged {
            self.changes.remove(id);
        } else {
            setting.validate(&state)?;
            self.validate_charge_setting(id, &state)?;
            self.changes.insert(id.to_owned(), state);
        }
        Ok(())
    }

    fn change_inline(&mut self, id: &str, state: Override, cx: &mut Context<Self>) {
        if self.base_page() && !self.busy && !self.needs_reload {
            if let Err(err) = self.stage_override(id, state, true) {
                self.message = Some((true, err.to_string()));
            }
            cx.notify();
        }
    }

    fn review(&mut self, _: &Review, window: &mut Window, cx: &mut Context<Self>) {
        if self.drop_ins.is_some() {
            self.review_drop_in(window, cx);
            return;
        }
        if self.changes.is_empty() || !self.base_page() || self.busy {
            return;
        }
        match self.model.review(&self.changes) {
            Ok(updated) => {
                let diff = similar::TextDiff::from_lines(&self.model.original, &updated)
                    .unified_diff()
                    .header(config::CONFIG_PATH, config::CONFIG_PATH)
                    .context_radius(2)
                    .to_string();
                self.preview = Some(Preview { updated, diff });
                self.focus.focus(window, cx);
            }
            Err(err) => self.message = Some((true, format!("{err:#}"))),
        }
        cx.notify();
    }

    fn reload_requested(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.changes.is_empty() {
            self.reload(window, cx);
        } else {
            self.confirm = Some(Confirm::Reload);
            cx.notify();
        }
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy = true;
        self.message = None;
        let demo = self.demo_requested;
        let load = cx.background_spawn(async move { Model::load(demo) });
        cx.spawn_in(window, async move |entity, cx| {
            let result = load.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(model) => this.replace_model(model),
                    Err(err) => this.message = Some((true, format!("{err:#}"))),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn replace_model(&mut self, model: Model) {
        let name = match self.scope {
            Scope::Category(i) => Some(&self.model.categories[i].name),
            _ => None,
        };
        if let Some(name) = name {
            self.scope = Scope::Category(
                model
                    .categories
                    .iter()
                    .position(|c| &c.name == name)
                    .unwrap_or(0),
            );
        }
        self.output = model.status.clone();
        self.model = model;
        self.search_index.take();
        self.needs_reload = false;
        self.battery = None;
        self.disks = None;
        self.changes.clear();
        self.editor = None;
        self.preview = None;
        self.reset_scroll();
    }

    fn save(&mut self, apply: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.model.demo || self.needs_reload {
            return;
        }
        let request = SaveRequest {
            original: self.model.original.clone(),
            updated: self
                .preview
                .as_ref()
                .expect("review is open")
                .updated
                .clone(),
        };
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async move {
            system::save(request)?;
            let apply = apply.then(system::apply_saved);
            Ok(Saved {
                reload: Model::load(false),
                apply,
            })
        });
        cx.spawn_in(window, async move |entity, cx| {
            let result = work.await;
            _ = entity.update(cx, |this, cx| {
                this.finish_save(result);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn finish_save(&mut self, result: anyhow::Result<Saved>) {
        self.busy = false;
        let Saved { reload, apply } = match result {
            Ok(saved) => saved,
            Err(err) => {
                self.message = Some((
                    true,
                    format!("Not saved. Your edits are still pending. {err:#}"),
                ));
                return;
            }
        };
        self.preview = None;
        self.changes.clear();
        let reload_error = match reload {
            Ok(model) => {
                self.replace_model(model);
                None
            }
            Err(err) => {
                self.needs_reload = true;
                Some(err)
            }
        };
        let (mut error, mut message) = match apply {
            None => (
                false,
                "Saved to disk, not applied. Use Apply saved settings in the top bar to apply now."
                    .to_owned(),
            ),
            Some(Ok(output)) => {
                self.output = output;
                (
                    false,
                    "Saved to disk. TLP start completed. See Diagnostics for command output."
                        .into(),
                )
            }
            Some(Err(err)) => (true, format!("Saved to disk, but applying failed: {err:#}")),
        };
        if let Some(err) = reload_error {
            error = true;
            message.push_str(&format!(" Could not reload settings: {err:#}"));
        }
        self.message = Some((error, message));
    }

    fn can_apply(&self) -> bool {
        self.base_page()
            && !self.busy
            && !self.model.demo
            && !self.needs_reload
            && self.changes.is_empty()
    }

    fn apply_saved(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_apply() {
            return;
        }
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async {
            let output = system::apply_saved()?;
            Ok::<_, anyhow::Error>((output, config::diagnostic_stats(&["-s"], false)))
        });
        cx.spawn_in(window, async move |entity, cx| {
            let result = work.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                this.message = Some(match result {
                    Ok((output, status)) => {
                        this.output = output;
                        match status {
                            Ok(status) => {
                                this.model.status = status;
                                (false, "TLP start completed. See Diagnostics for command output.".into())
                            }
                            Err(err) => (true, format!("TLP start completed, but could not refresh status: {err:#}")),
                        }
                    }
                    Err(err) => (true, format!("Could not apply saved settings. The config file was not changed. {err:#}")),
                });
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn fetch_stats(
        &mut self,
        args: &'static [&'static str],
        elevated: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy || self.model.demo {
            return;
        }
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async move { config::diagnostic_stats(args, elevated) });
        cx.spawn_in(window, async move |entity, cx| {
            let result = work.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(output) => this.output = output,
                    Err(err) => this.message = Some((true, format!("{err:#}"))),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn tlp_minor(&self) -> u32 {
        self.model
            .version
            .split('.')
            .nth(1)
            .and_then(|minor| minor.parse().ok())
            .unwrap_or(0)
    }

    fn disk_fields(
        &self,
        id: &str,
        value: &str,
        preserve_extra: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(String, String, Entity<InputState>)> {
        let fill = if id == "DISK_IOSCHED" {
            DiskListFill::Keep
        } else if id.starts_with("DISK_APM_LEVEL_ON_")
            || id.starts_with("DISK_SPINDOWN_TIMEOUT_ON_")
        {
            DiskListFill::RepeatLast
        } else {
            return Vec::new();
        };
        let Some(devices) = self.model.setting("DISK_DEVICES") else {
            return Vec::new();
        };
        let devices =
            view::setting_value(devices, self.changes.get("DISK_DEVICES")).unwrap_or_default();
        if preserve_extra && value.split_whitespace().count() > devices.split_whitespace().count() {
            // Preserve extra tokens instead of silently normalizing a manually maintained list.
            return Vec::new();
        }
        hardware::pair_disk_values(devices, value, fill)
            .into_iter()
            .map(|(device, token)| {
                let name = self
                    .disks
                    .as_ref()
                    .and_then(|disks| disks.iter().find(|d| d.matches(device)))
                    .map_or_else(
                        || device.to_owned(),
                        |disk| format!("{} · {device}", disk.name),
                    );
                let initial = token.unwrap_or("keep").to_owned();
                let field = cx.new(|cx| {
                    InputState::new(window, cx)
                        .default_value(initial.clone())
                        .placeholder("keep")
                        .validate(|s, _| {
                            s.split_whitespace().count() <= 1 && !s.contains(char::is_whitespace)
                        })
                });
                cx.subscribe(&field, |this, _, event, cx| {
                    if matches!(event, InputEvent::Change) {
                        if let Some(editor) = &mut this.editor {
                            editor.error = None;
                        }
                        cx.notify();
                    }
                })
                .detach();
                (name, initial, field)
            })
            .collect()
    }

    fn detect_disks(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.model.demo || self.busy || !self.base_page() {
            return;
        }
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async { hardware::disk_devices() });
        cx.spawn_in(window, async move |entity, cx| {
            let result = work.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok(disks) => {
                        this.message = Some((false, format!("TLP reported {} disk(s). Select a stable disk ID in the disk devices editor.", disks.len())));
                        this.disks = Some(disks);
                    }
                    Err(err) => this.message = Some((true, format!("{err:#}"))),
                }
                cx.notify();
            });
        }).detach();
        cx.notify();
    }

    fn can_switch_profile(&self) -> bool {
        self.can_apply()
            && self.tlp_minor() >= 9
            && status_field(&self.model.status, "tlp-pd").ends_with(", running")
    }

    fn switch_profile(
        &mut self,
        profile: LiveProfile,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_switch_profile() {
            return;
        }
        self.run_live(
            move || profile.apply(),
            "Switched the current TLP profile. No configuration was written.",
            window,
            cx,
        );
    }

    fn run_live(
        &mut self,
        command: impl FnOnce() -> anyhow::Result<String> + Send + 'static,
        success: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async move {
            let output = command()?;
            Ok::<_, anyhow::Error>((output, config::diagnostic_stats(&["-s"], false)))
        });
        cx.spawn_in(window, async move |entity, cx| {
            let result = work.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                match result {
                    Ok((output, status)) => {
                        this.output = output;
                        this.message = Some(match status {
                            Ok(status) => {
                                this.model.status = status;
                                (false, success.into())
                            }
                            Err(err) => {
                                (true, format!("{success} Could not refresh status: {err:#}"))
                            }
                        });
                    }
                    Err(err) => this.message = Some((true, format!("{err:#}"))),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.confirm.take().expect("confirmation is open") {
            Confirm::Close => window.remove_window(),
            Confirm::Reload => self.reload(window, cx),
            Confirm::Discard => {
                self.changes.clear();
                self.preview = None;
                self.message = None;
                cx.notify();
            }
            Confirm::DiscardDropIn => self.close_drop_in_editor(window, cx),
            Confirm::Battery(action, battery) => {
                self.run_battery_action(action, battery, window, cx)
            }
        }
    }
}

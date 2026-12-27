use super::*;
use crate::{
    config::{Group, Setting, Source, status_field},
    icons::Glyph,
    runtime::{ThresholdSupport, ThresholdValues},
};
use gpui_kit::component::{
    Disableable, Icon, IconName, Sizable, Theme, ThemeMode,
    button::{Button, ButtonVariants},
    input::Input,
    menu::{DropdownMenu, PopupMenuItem},
    radio::Radio,
    scroll::ScrollableElement,
    switch::Switch,
};
use gpui_kit::prelude::FluentBuilder;

const BG: u32 = 0x101517;
const PANEL: u32 = 0x151c1e;
const CARD: u32 = 0x192224;
const RAISED: u32 = 0x202c2e;
const HOVER: u32 = 0x273638;
const LINE: u32 = 0x2b383a;
const TEXT: u32 = 0xeaf2ef;
const MUTED: u32 = 0xa1b1ad;
const ACCENT: u32 = 0x91e6c0;
const ACCENT_BG: u32 = 0x203e34;
const BLUE: u32 = 0xa6cbff;
const BLUE_BG: u32 = 0x22334a;
const AMBER: u32 = 0xf0c47c;
const AMBER_BG: u32 = 0x3a3021;
const RED: u32 = 0xf9aba4;
const VALUE_CONTROL_WIDTH: f32 = 170.;

pub fn init_theme(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    let theme = Theme::global_mut(cx);
    theme.background = rgb(BG).into();
    theme.foreground = rgb(TEXT).into();
    theme.border = rgb(LINE).into();
    theme.input = rgb(LINE).into();
    theme.muted_foreground = rgb(MUTED).into();
    theme.primary = rgb(ACCENT).into();
    theme.primary_hover = rgb(0xb6f3d8).into();
    theme.primary_active = rgb(0x72c8a3).into();
    theme.primary_foreground = rgb(0x12281e).into();
    theme.secondary = rgb(RAISED).into();
    theme.secondary_hover = rgb(HOVER).into();
    theme.secondary_active = rgb(ACCENT_BG).into();
    theme.secondary_foreground = rgb(TEXT).into();
    theme.ring = rgb(ACCENT).into();
    theme.accent = rgb(HOVER).into();
    theme.accent_foreground = rgb(TEXT).into();
    theme.selection = rgb(ACCENT_BG).into();
    // Components read resolved tokens, not the fields above.
    let tokens = theme.semantic_tokens();
    theme.apply_semantic_tokens(&tokens);
    Theme::sync_base(cx);
}

pub(super) fn column() -> Div {
    div().flex().flex_col()
}
pub(super) fn row() -> Div {
    div().flex().items_center()
}
fn icon(name: impl Into<Icon>) -> Icon {
    Icon::new(name).size(px(16.)).flex_shrink_0()
}
fn panel() -> Div {
    column()
        .rounded(px(12.))
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(LINE))
}
fn mono() -> Div {
    div().font_family("monospace").text_size(px(12.))
}
fn eyebrow(label: &'static str) -> Div {
    div()
        .text_size(px(11.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(rgb(MUTED))
        .child(label)
}
fn heading(label: impl Into<SharedString>) -> Div {
    div()
        .text_size(px(29.))
        .line_height(px(36.))
        .font_weight(FontWeight::SEMIBOLD)
        .child(label.into())
}
pub(super) fn muted(label: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .line_height(px(21.))
        .text_color(rgb(MUTED))
        .child(label.into())
}
fn badge(label: impl Into<SharedString>, fg: u32, bg: u32) -> Div {
    div()
        .px_2()
        .py_0p5()
        .flex_shrink_0()
        .rounded_md()
        .bg(rgb(bg))
        .text_color(rgb(fg))
        .text_size(px(11.))
        .font_weight(FontWeight::MEDIUM)
        .child(label.into())
}
pub(super) fn section(title: impl Into<SharedString>, description: &'static str) -> Div {
    column()
        .gap_1()
        .child(eyebrow("POWER MANAGEMENT"))
        .child(heading(title))
        .child(muted(description))
}
fn name(key: &str) -> String {
    let mut text = key.replace('_', " ").to_ascii_lowercase();
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

fn category_meta(category: &str) -> (&str, Icon, &'static str) {
    let (title, glyph, description) = match category {
        "Power & profiles" => (
            "Power & profiles",
            Glyph::Zap,
            "Choose what your laptop does when you plug in or unplug the charger.",
        ),
        "Audio" => (
            "Audio",
            Glyph::Volume,
            "Adjust how idle audio hardware saves power.",
        ),
        "Storage" => (
            "Storage",
            Glyph::Drive,
            "Manage drive idle timeouts, link settings, and I/O scheduling.",
        ),
        "Graphics" => (
            "Graphics",
            Glyph::Gpu,
            "Tune GPU power profiles and clock limits.",
        ),
        "Network" => (
            "Network",
            Glyph::Wifi,
            "Configure Wi-Fi power saving and wake-on-LAN.",
        ),
        "PCIe" => (
            "PCIe",
            Glyph::CircuitBoard,
            "Manage PCI Express link and runtime power settings.",
        ),
        "Processor" => (
            "Processor",
            Glyph::Cpu,
            "Tune CPU frequency, boost, and energy preferences.",
        ),
        "Radio" => (
            "Radio",
            Glyph::Radio,
            "Choose which radios are enabled on startup and shutdown.",
        ),
        "Radio automation" => (
            "Radio automation",
            Glyph::RadioTower,
            "Set radio rules for network and power events.",
        ),
        "USB" => (
            "USB",
            Glyph::Usb,
            "Control USB autosuspend and manage device exceptions.",
        ),
        "Battery" => (
            "Battery",
            Glyph::Battery,
            "Set charge thresholds and battery-care options for supported hardware.",
        ),
        _ => {
            return (
                category,
                IconName::Settings.into(),
                "Manage TLP settings for this category.",
            );
        }
    };
    (title, glyph.into(), description)
}

fn profile_label(key: &str) -> Option<&'static str> {
    match key
        .strip_suffix("_NOT_IN_USE")
        .unwrap_or(key)
        .rsplit_once('_')?
        .1
    {
        "PRF" => Some("Performance"),
        "BAL" => Some("Balanced"),
        "SAV" => Some("Power saver"),
        "AC" => Some("AC power"),
        "BAT" => Some("Battery"),
        _ => None,
    }
}

fn setting_title(setting: &Setting, grouped: bool) -> String {
    let id = setting.id.as_str();
    let title = match id {
        "TLP_ENABLE" => "TLP power management",
        "TLP_AUTO_SWITCH" => "Automatic profile switching",
        "TLP_PROFILE_AC" => "Profile when plugged in",
        "TLP_PROFILE_BAT" => "Profile on battery",
        "TLP_PROFILE_DEFAULT" => "Fallback profile",
        "TLP_DEFAULT_MODE" => "Default power profile",
        "TLP_PERSISTENT_DEFAULT" => "Lock the power profile",
        "TLP_DISABLE_DEFAULTS" => "Ignore most TLP defaults",
        "TLP_WARN_LEVEL" => "Configuration warnings",
        "TLP_MSG_COLORS" => "Terminal message colors",
        "TLP_PS_IGNORE" => "Ignore power sources",
        "USB_AUTOSUSPEND" => "USB autosuspend",
        "USB_DENYLIST" => "USB devices to keep awake",
        "WOL_DISABLE" => "Disable wake-on-LAN",
        id if id.starts_with("START_CHARGE_THRESH_") => "Start charging below",
        id if id.starts_with("STOP_CHARGE_THRESH_") => "Stop charging at",
        _ => {
            if grouped && let Some(title) = profile_label(id) {
                return title.to_owned();
            }
            return name(id);
        }
    };
    title.to_owned()
}

fn group_title(group: &Group) -> String {
    match group.id.as_str() {
        "TLP_PROFILE" => "Power profiles".into(),
        "SOUND_POWER_SAVE" => "Audio idle timeout".into(),
        "CPU_BOOST" => "Allow CPU boost".into(),
        "CPU_SCALING_GOVERNOR" => "CPU frequency governor".into(),
        "CPU_ENERGY_PERF_POLICY" => "CPU energy preference".into(),
        "WIFI_PWR" => "Wi-Fi power saving".into(),
        "CHARGE_THRESH_BAT0" => "Main battery (BAT0)".into(),
        "CHARGE_THRESH_BAT1" => "Battery BAT1".into(),
        "IDLE_RADIOS" => "Disable idle radios".into(),
        _ => name(&group.id),
    }
}

fn setting_summary(setting: &Setting) -> &'static str {
    match setting.id.as_str() {
        "TLP_ENABLE" => "Let TLP manage your laptop’s power settings.",
        "TLP_AUTO_SWITCH" => {
            "Switch profiles with the charger. Smart switching preserves manual profile choices."
        }
        "TLP_PROFILE_AC" => "Use this profile when you connect the charger.",
        "TLP_PROFILE_BAT" => "Use this profile when you disconnect the charger.",
        "TLP_PROFILE_DEFAULT" => "Use when switching is off or no power source is detected.",
        "TLP_DISABLE_DEFAULTS" => {
            "Apply only explicitly configured settings, apart from a few essential defaults."
        }
        "TLP_WARN_LEVEL" => "Choose where TLP reports invalid settings.",
        "TLP_MSG_COLORS" => {
            "Set the ANSI colors for errors, warnings, notices, and success messages."
        }
        "TLP_PS_IGNORE" => {
            "Exclude power sources from profile detection. Useful if your laptop reports them incorrectly."
        }
        _ => setting.doc,
    }
}

// Build only on first search. Labels and help are stable until the model is replaced.
fn search_index(model: &Model) -> HashMap<String, String> {
    let mut index = HashMap::new();
    for category in &model.categories {
        for group in &category.groups {
            let title = group_title(group);
            for setting in &group.settings {
                let mut text = format!(
                    "{} {} {} {title} {} {}",
                    setting.id,
                    setting.doc,
                    setting_title(setting, false),
                    category.name,
                    profile_label(&setting.id).unwrap_or_default(),
                );
                let summary = setting_summary(setting);
                if summary != setting.doc {
                    text.push(' ');
                    text.push_str(summary);
                }
                text.make_ascii_lowercase();
                index.insert(setting.id.clone(), text);
            }
        }
    }
    for (old, current) in model.aliases() {
        if let Some(text) = index.get_mut(current) {
            text.push(' ');
            text.push_str(&old.to_ascii_lowercase());
        }
    }
    index
}

pub(super) fn setting_value<'a>(
    setting: &'a Setting,
    pending: Option<&'a Override>,
) -> Option<&'a str> {
    match pending.unwrap_or(&setting.saved) {
        Override::Disabled => Some(""),
        Override::Custom(value) => Some(value),
        Override::Append(_) => setting.effective.as_deref(),
        Override::Inherit if setting.saved == Override::Inherit => setting.effective.as_deref(),
        Override::Inherit => None, // The lower-priority value isn't known until TLP reloads it.
    }
}

fn toggle_values(setting: &Setting) -> Option<(&'static str, &'static str)> {
    if setting.kind != "bselect" && setting.id != "TLP_PERSISTENT_DEFAULT" {
        return None;
    }
    match setting.values.as_str() {
        "0,1" => Some(("0", "1")),
        "N,Y" => Some(("N", "Y")),
        "off,on" => Some(("off", "on")),
        _ => None,
    }
}

fn option_label<'a>(setting: &Setting, value: &'a str) -> &'a str {
    if let Some((off, on)) = toggle_values(setting) {
        if value == off {
            return "Off";
        }
        if value == on {
            return "On";
        }
    }
    if setting.kind == "bselect" && setting.values == "on,auto" {
        return match value {
            "on" => "Keep devices awake",
            "auto" => "Allow autosuspend",
            _ => value,
        };
    }
    match (setting.id.as_str(), value) {
        ("TLP_AUTO_SWITCH", "0") => "Don't switch",
        ("TLP_AUTO_SWITCH", "1") => "Always switch",
        ("TLP_AUTO_SWITCH", "2") => "Smart switching",
        ("TLP_WARN_LEVEL", "0") => "No warnings",
        ("TLP_WARN_LEVEL", "1") => "System log",
        ("TLP_WARN_LEVEL", "2") => "Terminal",
        ("TLP_WARN_LEVEL", "3") => "System log and terminal",
        ("TLP_PS_IGNORE", "AC") => "AC adapter",
        ("TLP_PS_IGNORE", "USB") => "USB power",
        ("TLP_PS_IGNORE", "BAT") => "Battery",
        (id, value) if id.starts_with("TLP_PROFILE_") || id == "TLP_DEFAULT_MODE" => match value {
            "PRF" => "Performance",
            "BAL" => "Balanced",
            "SAV" => "Power saver",
            "AC" if setting.options().any(|option| option == "PRF") => "Performance (legacy AC)",
            "BAT" if setting.options().any(|option| option == "BAL") => "Balanced (legacy BAT)",
            "AC" => "AC power",
            "BAT" => "Battery power",
            _ => value,
        },
        _ => value,
    }
}

impl Render for TlpUi {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let body = if let Some(confirm) = self.confirm.as_ref() {
            self.confirm_view(confirm, cx).into_any_element()
        } else if let Some(preview) = &self.preview {
            self.preview_view(preview, cx).into_any_element()
        } else if let Some(drop_ins) = &self.drop_ins {
            self.drop_ins_view(drop_ins, cx).into_any_element()
        } else if self.scope == Scope::Diagnostics {
            self.diagnostics(cx).into_any_element()
        } else {
            self.settings(cx).into_any_element()
        };
        column()
            .size_full()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(TEXT))
            .text_sm()
            .key_context("TlpUi")
            .track_focus(&self.focus)
            .on_action(cx.listener(Self::find))
            .on_action(cx.listener(Self::review))
            .on_action(cx.listener(Self::close_requested))
            .child(self.toolbar(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .when_some(self.message.as_ref(), |this, (error, message)| {
                                this.child(
                                    row()
                                        .mx_6()
                                        .mt_4()
                                        .px_3()
                                        .py_2()
                                        .gap_2()
                                        .rounded_md()
                                        .bg(rgb(CARD))
                                        .text_color(rgb(if *error { RED } else { ACCENT }))
                                        .child(icon(if *error {
                                            IconName::TriangleAlert
                                        } else {
                                            IconName::CircleCheck
                                        }))
                                        .child(div().flex_1().child(message.clone()))
                                        .child(
                                            Button::new("dismiss-message")
                                                .icon(IconName::Close)
                                                .ghost()
                                                .small()
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.message = None;
                                                    cx.notify();
                                                })),
                                        ),
                                )
                            })
                            .child(body),
                    ),
            )
            .child(self.footer(cx))
    }
}

impl TlpUi {
    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let show_actions = self.base_page() || (self.editor.is_some() && self.confirm.is_none());
        row()
            .h(px(66.))
            .flex_shrink_0()
            .px_5()
            .gap_3()
            .border_b_1()
            .border_color(rgb(LINE))
            .bg(rgb(PANEL))
            .child(
                row()
                    .gap_3()
                    .w(px(184.))
                    .flex_shrink_0()
                    .child(
                        row()
                            .justify_center()
                            .size(px(34.))
                            .rounded(px(10.))
                            .bg(rgb(ACCENT))
                            .text_color(rgb(0x12281e))
                            .child(icon(Glyph::Zap).size(px(19.))),
                    )
                    .child(
                        column()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::BOLD)
                                    .child("TLP UI"),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(rgb(MUTED))
                                    .child("Laptop power settings"),
                            ),
                    ),
            )
            .child(div().w_full().min_w_0().max_w(px(405.)).when(
                self.scope != Scope::Diagnostics && show_actions,
                |this| {
                    this.child(
                        Input::new(&self.search)
                            .prefix(icon(IconName::Search))
                            .cleanable(self.base_page())
                            .disabled(!self.base_page())
                            .w_full(),
                    )
                },
            ))
            .child(div().flex_1().min_w_0())
            .when(show_actions, |this| {
                this.child(
                    Button::new("reload")
                        .label(if self.busy { "Working…" } else { "Reload" })
                        .icon(Glyph::Reload)
                        .flex_shrink_0()
                        .disabled(self.busy || !self.base_page())
                        .on_click(
                            cx.listener(|this, _, window, cx| {
                                this.reload_requested(window, cx)
                            }),
                        ),
                )
                .when(!self.model.demo, |this| {
                    this.child(div().flex_shrink_0().debug_selector(|| "toolbar-apply".into()).child(
                        Button::new("apply-saved")
                            .outline()
                            .label("Apply saved settings")
                            .icon(Glyph::Apply)
                            .tooltip("Apply the configuration on disk and leave manual profile mode. Save or discard unsaved edits first.")
                            .disabled(!self.can_apply())
                            .on_click(cx.listener(|this, _, window, cx| this.apply_saved(window, cx))),
                    ))
                })
                .child(
                    Button::new("review")
                        .primary()
                        .label(if self.model.demo {
                            "Review changes"
                        } else {
                            "Review & save"
                        })
                        .icon(Glyph::Review)
                        .flex_shrink_0()
                        .tooltip("Preview the configuration diff (Ctrl+S)")
                        .disabled(self.changes.is_empty() || self.busy || !self.base_page())
                        .on_click(
                            cx.listener(|this, _, window, cx| this.review(&Review, window, cx)),
                        ),
                )
            })
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let enabled = self.base_page() && !self.busy;
        column()
            .w(px(210.))
            .flex_shrink_0()
            .bg(rgb(PANEL))
            .border_r_1()
            .border_color(rgb(LINE))
            .child(
                column()
                    .id("sidebar")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .p_3()
                    .gap(px(3.))
                    .child(div().px_3().pt_2().pb_2().child(eyebrow("CONFIGURATION")))
                    .children(
                        self.model
                            .categories
                            .iter()
                            .enumerate()
                            .map(|(i, category)| {
                                let (title, glyph, _) = category_meta(&category.name);
                                let selected = self.scope == Scope::Category(i);
                                nav(("category", i), title, glyph, selected)
                                    .disabled(!enabled)
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.navigate(Scope::Category(i), window, cx)
                                    }))
                            }),
                    )
                    .child(div().mx_2().my_2().border_t_1().border_color(rgb(LINE)))
                    .child(div().px_3().pt_1().pb_2().child(eyebrow("SYSTEM")))
                    .child(
                        nav(
                            "diagnostics",
                            "Diagnostics",
                            IconName::SquareTerminal,
                            self.scope == Scope::Diagnostics,
                        )
                        .disabled(!enabled)
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.navigate(Scope::Diagnostics, window, cx)
                        })),
                    ),
            )
            .child(
                div().p_3().child(
                    panel()
                        .gap_1()
                        .p_3()
                        .child(
                            row()
                                .gap_2()
                                .child(
                                    div()
                                        .size(px(7.))
                                        .rounded_full()
                                        .bg(rgb(if self.model.demo { AMBER } else { ACCENT })),
                                )
                                .child(div().font_weight(FontWeight::SEMIBOLD).child(
                                    if self.model.demo {
                                        "Demo mode"
                                    } else {
                                        "Connected to TLP"
                                    },
                                )),
                        )
                        .child(muted(format!("TLP {}", self.model.version))),
                ),
            )
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        row()
            .h(px(39.))
            .flex_shrink_0()
            .px_5()
            .gap_3()
            .border_t_1()
            .border_color(rgb(LINE))
            .bg(rgb(PANEL))
            .child(icon(IconName::File).text_color(rgb(MUTED)))
            .child(mono().text_color(rgb(MUTED)).child(if self.model.demo {
                "Demo configuration"
            } else {
                config::CONFIG_PATH
            }))
            .child(div().flex_1())
            .child(if self.changes.is_empty() {
                badge("No pending changes", MUTED, RAISED)
            } else {
                badge(format!("{} pending", self.changes.len()), AMBER, RAISED)
            })
            .when(
                !self.changes.is_empty() && self.base_page() && !self.busy,
                |this| {
                    this.child(
                        Button::new("discard")
                            .small()
                            .ghost()
                            .label("Discard all")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.confirm = Some(Confirm::Discard);
                                cx.notify();
                            })),
                    )
                },
            )
    }

    fn settings(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let query = self.search.read(cx).value().trim().to_ascii_lowercase();
        let terms: Vec<_> = query.split_whitespace().collect();
        let index = (!query.is_empty())
            .then(|| self.search_index.get_or_init(|| search_index(&self.model)));
        let Scope::Category(selected) = self.scope else {
            unreachable!()
        };
        let cat = &self.model.categories[selected];
        let (title, _, description) = category_meta(&cat.name);
        let general = query.is_empty() && cat.name == "Power & profiles";
        let mut matches = 0;
        let groups = if general {
            vec![self.general_settings(cat, cx)]
        } else {
            self.model
                .categories
                .iter()
                .enumerate()
                .filter(|(i, _)| !query.is_empty() || *i == selected)
                .flat_map(|(_, cat)| &cat.groups)
                .filter_map(|group| {
                    let settings: Vec<_> = group
                        .settings
                        .iter()
                        .filter(|s| {
                            index.is_none_or(|index| {
                                let text = &index[&s.id];
                                terms.iter().all(|term| text.contains(term))
                            })
                        })
                        .collect();
                    matches += settings.len();
                    (!settings.is_empty()).then(|| self.group(group, settings, cx))
                })
                .collect()
        };
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("settings-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .child(
                        column()
                            .w_full()
                            .max_w(px(1050.))
                            .mx_auto()
                            .gap_4()
                            .p_6()
                            .child(
                                column()
                                    .gap_1()
                                    .child(heading(if query.is_empty() {
                                        title.to_owned()
                                    } else {
                                        format!("Search results ({matches})")
                                    }))
                                    .child(muted(if query.is_empty() {
                                        description
                                    } else {
                                        "Across all categories. Press Esc in the search box to clear."
                                    })),
                            )
                            .when(query.is_empty() && title == "Battery", |this| {
                                this.child(self.battery_panel(cx))
                            })
                            .when(query.is_empty() && title == "Storage", |this| {
                                this.child(row().flex_wrap().gap_3()
                                    .child(Button::new("detect-disks").outline()
                                        .label("Find stable disk IDs")
                                        .disabled(self.busy || self.model.demo || !self.base_page())
                                        .on_click(cx.listener(|this, _, window, cx| this.detect_disks(window, cx))))
                                    .child(muted("Stable IDs identify the same drives even if Linux renames them.")))
                            })
                            .when(query.is_empty() && title == "Radio automation" && !self.model.demo
                                && status_field(&self.model.status, "tlp-rdw") == "not installed", |this| {
                                this.child(muted("Network- and dock-triggered radio rules require the optional tlp-rdw package."))
                            })
                            .when(groups.is_empty(), |this| {
                                this.child(panel().p_5().child(muted(
                                    "No settings match. Try a different name or keyword.",
                                )))
                            })
                            .children(groups),
                    ),
            )
            .vertical_scrollbar(&self.scroll)
    }

    fn general_settings(&self, category: &config::Category, cx: &mut Context<Self>) -> Div {
        let (primary, advanced): (Vec<_>, Vec<_>) = category
            .groups
            .iter()
            .flat_map(|group| &group.settings)
            .partition(|s| {
                !matches!(
                    s.id.as_str(),
                    "TLP_DISABLE_DEFAULTS" | "TLP_WARN_LEVEL" | "TLP_MSG_COLORS" | "TLP_PS_IGNORE"
                )
            });
        column()
            .gap_4()
            .child(self.overview())
            .when(self.tlp_minor() >= 9 && !self.model.demo, |this| {
                this.child(self.live_profiles(cx))
            })
            .child(self.settings_list(primary, cx))
            .child(
                row()
                    .justify_between()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("advanced-settings")
                            .outline()
                            .label(if self.general_advanced {
                                "Hide advanced settings"
                            } else {
                                "Show advanced settings"
                            })
                            .icon(if self.general_advanced {
                                IconName::ChevronUp
                            } else {
                                IconName::ChevronDown
                            })
                            .disabled(!self.base_page())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.general_advanced = !this.general_advanced;
                                cx.notify();
                            })),
                    )
                    .child(muted(if self.model.demo {
                        "Demo mode never writes to disk."
                    } else {
                        "Nothing is written until you save."
                    })),
            )
            .when(self.general_advanced, |this| {
                this.child(self.settings_list(advanced, cx))
            })
    }

    fn overview(&self) -> Div {
        let status = status_field(&self.model.status, "tlp");
        let state = status.split(',').next().unwrap_or(status);
        let raw_profile = profile_status(&self.model.status);
        let (name, rest) = raw_profile.split_once('/').unwrap_or((raw_profile, ""));
        let code = rest.split_whitespace().next().unwrap_or("");
        let label = match (name, code) {
            ("Unknown", _) => match status_field(&self.model.status, "Mode") {
                "AC" => "Plugged in",
                "BAT" => "On battery",
                mode => mode,
            },
            (_, "PRF") => "Performance",
            (_, "BAL") => "Balanced",
            (_, "SAV") => "Power saver",
            _ => name,
        };
        let profile = if rest.contains("(manual)") {
            format!("{label} (manual)")
        } else {
            label.to_owned()
        };
        let source = match status_field(&self.model.status, "Power source") {
            "AC" => "Plugged in",
            "BAT" | "battery" => "On battery",
            source => source,
        };
        row()
            .flex_wrap()
            .gap_x_4()
            .gap_y_1()
            .px_3()
            .py_2()
            .rounded_md()
            .bg(rgb(PANEL))
            .child(eyebrow("RUNNING NOW"))
            .child(
                row()
                    .gap_2()
                    .child(
                        div()
                            .size(px(6.))
                            .rounded_full()
                            .bg(rgb(if state == "enabled" { ACCENT } else { MUTED })),
                    )
                    .child(match state {
                        "enabled" => "TLP enabled".to_owned(),
                        "disabled" => "TLP disabled".to_owned(),
                        _ => format!("TLP: {state}"),
                    }),
            )
            .child(muted(format!("Profile: {profile}")))
            .child(muted(format!("Power: {source}")))
    }

    fn live_profiles(&self, cx: &mut Context<Self>) -> Div {
        let state = status_field(&self.model.status, "tlp-pd");
        let running = state.ends_with(", running");
        let current = profile_status(&self.model.status).split('/').next();
        panel().p_4().gap_2()
            .child(eyebrow("SWITCH CURRENT PROFILE"))
            .child(muted(match state {
                "not installed" | "Unknown" => "Install the optional tlp-pd package to switch profiles without administrator approval.",
                _ if !running => "Start tlp-pd and reload to enable live profile switching.",
                _ => "Switch now without editing your charger or battery defaults.",
            }))
            .when(running, |this| this.child(row().flex_wrap().gap_2().children(LiveProfile::ALL.into_iter().enumerate().map(|(i, profile)| {
                let active = current == Some(["performance", "balanced", "power-saver"][i]);
                let button = Button::new(("live-profile", i)).small().label(profile.label())
                    .disabled(active || !self.can_switch_profile())
                    .on_click(cx.listener(move |this, _, window, cx| this.switch_profile(profile, window, cx)));
                if active { button.primary() } else { button.outline() }
            }))))
    }

    fn battery_panel(&self, cx: &mut Context<Self>) -> Div {
        panel().p_4().gap_3()
            .child(eyebrow("BATTERY CARE ON THIS LAPTOP"))
            .child(row().flex_wrap().gap_2()
                .child(Button::new("battery-support").outline()
                    .label(if self.battery.is_some() { "Recheck support (admin)" } else { "Check battery support (admin)" })
                    .disabled(self.busy || self.model.demo || !self.base_page())
                    .on_click(cx.listener(|this, _, window, cx| this.probe_battery(window, cx))))
                .when(self.battery.as_ref().is_some_and(|b| !b.raw_output.is_empty()), |this| this.child(
                    Button::new("battery-raw-report").ghost().label("View TLP report")
                        .on_click(cx.listener(|this, _, window, cx| {
                            if let Some(report) = &this.battery {
                                this.output = report.raw_output.clone();
                                this.navigate(Scope::Diagnostics, window, cx);
                            }
                        })),
                )))
            .when(self.battery.is_none(), |this| this.child(muted("Support hasn’t been checked. TLP can report which charge limits and one-time actions this hardware supports.")))
            .when_some(self.battery.as_ref(), |this, report| {
                this.when_some(report.status.reason(), |this, reason| this.child(muted(reason.to_owned())))
                    .when_some(report.plugin.as_ref(), |this, plugin| this.child(muted(format!("TLP battery driver: {plugin}"))))
                    .children(report.batteries.iter().enumerate().map(|(i, battery)| {
                        let buttons: Vec<_> = BatteryAction::ALL.into_iter().enumerate().filter_map(|(j, action)| {
                            if !battery.action_support(action).is_supported() { return None; }
                            let name = battery.name.clone();
                            Some(Button::new(SharedString::from(format!("battery-{i}-action-{j}")))
                                .small().outline().label(action.label()).tooltip(action.description())
                                .disabled(!self.can_run_battery_action(action, &name))
                                .on_click(cx.listener(move |this, _, _, cx| this.request_battery_action(action, name.clone(), cx))))
                        }).collect();
                        let title = battery.config_slot.as_ref().filter(|slot| *slot != &battery.name)
                            .map_or_else(|| battery.name.clone(), |slot| format!("{} · config slot {slot}", battery.name));
                        column().border_t_1().border_color(rgb(LINE)).pt_2().gap_2()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                            .when(report.status.is_supported(), |this| this
                                .child(muted(threshold_summary("Start", &battery.start)))
                                .child(muted(threshold_summary("Stop", &battery.stop))))
                            .when(battery.shared_limits, |this| this.child(muted("TLP reports these limits are shared by the laptop’s batteries.")))
                            .when(buttons.is_empty() && report.status.is_supported(), |this| {
                                this.child(muted("TLP didn’t confirm any one-time actions for this battery."))
                            })
                            .when(!buttons.is_empty(), |this| this.child(row().flex_wrap().gap_2().children(buttons)))
                    }))
            })
    }

    fn group(&self, group: &Group, settings: Vec<&Setting>, cx: &mut Context<Self>) -> Div {
        if group.settings.len() == 1 {
            return self.settings_list(settings, cx);
        }
        let summary = if group.id == "TLP_PROFILE" {
            "Choose profiles for different power sources.".to_owned()
        } else if group.id == "PLATFORM_PROFILE" && !self.model.demo {
            if self.model.platform_profiles.is_empty() {
                "No platform profiles detected through Linux. These settings may not apply to this laptop.".into()
            } else {
                format!(
                    "Available on this laptop: {}.",
                    self.model.platform_profiles.join(", ")
                )
            }
        } else if group
            .settings
            .iter()
            .all(|s| profile_label(&s.id).is_some())
        {
            setting_summary(&group.settings[0]).to_owned()
        } else {
            String::new()
        };
        panel()
            .child(
                column()
                    .px_4()
                    .py_3()
                    .gap_1()
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(group_title(group)),
                    )
                    .when(!summary.is_empty(), |this| this.child(muted(summary))),
            )
            .children(
                settings
                    .into_iter()
                    .map(|s| self.setting_row(s, true, true, cx)),
            )
    }

    fn settings_list(&self, settings: Vec<&Setting>, cx: &mut Context<Self>) -> Div {
        panel().children(
            settings
                .into_iter()
                .enumerate()
                .map(|(i, s)| self.setting_row(s, false, i > 0, cx)),
        )
    }

    fn setting_row(
        &self,
        s: &Setting,
        grouped: bool,
        separator: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let pending = self.changes.get(&s.id);
        let undo = pending.is_some();
        let (status, fg, bg) = match (pending, &s.saved, &s.source) {
            (Some(Override::Inherit), _, _) => ("Reset on save", AMBER, AMBER_BG),
            (Some(_), _, _) => ("Unsaved edit", AMBER, AMBER_BG),
            (None, Override::Append(_), _) => ("Saved append", BLUE, BLUE_BG),
            (None, Override::Custom(_) | Override::Disabled, _) | (None, _, Source::User) => {
                ("Saved override", BLUE, BLUE_BG)
            }
            (None, _, Source::Default) => ("TLP default", MUTED, RAISED),
            (None, _, Source::DropIn(_)) => ("Drop-in", BLUE, BLUE_BG),
            (None, _, Source::Merged(_)) => ("Appended values", BLUE, BLUE_BG),
            (None, _, Source::Unset) => ("Not set", MUTED, RAISED),
        };
        let value = setting_value(s, pending);
        let editor = self.editor.as_ref().filter(|e| e.id == s.id);
        let advanced = editor.filter(|e| !e.inline);
        let disabled = !self.base_page() || self.busy || self.needs_reload;
        let summary =
            if grouped && !s.id.starts_with("TLP_PROFILE_") && profile_label(&s.id).is_some() {
                ""
            } else {
                setting_summary(s)
            };
        column()
            .px_4()
            .py_2()
            .gap_3()
            .when(separator, |this| this.border_t_1().border_color(rgb(LINE)))
            .child(
                row()
                    .gap_4()
                    .child(
                        column()
                            .flex_1()
                            .min_w_0()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(setting_title(s, grouped)),
                            )
                            .when(!summary.is_empty(), |this| this.child(muted(summary)))
                            .child(mono().text_color(rgb(MUTED)).child(s.id.clone())),
                    )
                    .child(
                        column()
                            .w(px(VALUE_CONTROL_WIDTH))
                            .flex_shrink_0()
                            .items_end()
                            .gap_1()
                            .child(
                                div()
                                    .w_full()
                                    .debug_selector(|| format!("value-{}", s.id))
                                    .child(self.setting_control(s, value, disabled, cx)),
                            )
                            .child(badge(status, fg, bg).debug_selector(|| format!("status-{}:{status}", s.id)))
                            .child(
                                row()
                                    .gap_1()
                                    .when(undo || s.saved != Override::Inherit, |this| {
                                        let id = s.id.clone();
                                        let (action, label, tooltip, state) = if undo {
                                            ("undo", "Undo", "Discard just this pending change", s.saved.clone())
                                        } else {
                                            ("reset", "Reset", "Remove your entry and use a drop-in value or the TLP default", Override::Inherit)
                                        };
                                        let button_id = format!("{action}-{id}");
                                        this.child(
                                            Button::new(SharedString::from(button_id.clone()))
                                                .debug_selector(|| button_id)
                                                .xsmall()
                                                .ghost()
                                                .label(label)
                                                .tooltip(tooltip)
                                                .disabled(disabled)
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.change_inline(&id, state.clone(), cx)
                                                })),
                                        )
                                    })
                                    .child(Self::advanced_toggle(&s.id, advanced.is_some(), disabled, cx)),
                            ),
                    ),
            )
            .when_some(advanced, |this, editor| this.child(self.advanced_options(s, editor, cx)))
            .when_some(editor.filter(|e| e.inline), |this, editor| {
                this.child(
                    row()
                        .gap_2()
                        .child(div().flex_1().min_w_0().child(Input::new(&editor.input).w_full()))
                        .child(
                            Button::new("cancel-inline")
                                .ghost()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.cancel_editor(window, cx)
                                })),
                        )
                        .child(
                            Button::new("stage-inline")
                                .primary()
                                .label("Set value")
                                .on_click(cx.listener(|this, _, window, cx| this.stage(window, cx))),
                        ),
                )
                .when_some(editor.error.clone(), |this, error| {
                    this.child(div().text_color(rgb(RED)).child(error))
                })
                .when_some(self.range_hint(s), |this, hint| this.child(muted(hint)))
            })
    }

    fn advanced_toggle(id: &str, expanded: bool, disabled: bool, cx: &mut Context<Self>) -> Button {
        let button_id = format!("advanced-{id}");
        let id = id.to_owned();
        let disabled = disabled && !expanded;
        let toggle =
            move |this: &mut Self, keyboard: bool, window: &mut Window, cx: &mut Context<Self>| {
                let focused = if keyboard { window.focused(cx) } else { None };
                if expanded {
                    this.cancel_editor(window, cx);
                } else {
                    this.open_editor(&id, false, window, cx);
                }
                if let Some(focus) = focused {
                    focus.focus(window, cx);
                }
            };
        let key_toggle = toggle.clone();
        Button::new(SharedString::from(button_id.clone()))
            .debug_selector(|| button_id)
            .xsmall()
            .ghost()
            .label("Advanced")
            .child(
                icon(if expanded {
                    IconName::ChevronDown
                } else {
                    IconName::ChevronRight
                })
                .size(px(12.)),
            )
            .tooltip(if expanded {
                "Collapse advanced options"
            } else {
                "Expand advanced options"
            })
            .disabled(disabled)
            .on_click(cx.listener(move |this, event, window, cx| {
                toggle(this, matches!(event, ClickEvent::Keyboard(_)), window, cx);
            }))
            .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
                if !disabled && event.keystroke.key == if expanded { "left" } else { "right" } {
                    key_toggle(this, true, window, cx);
                    cx.stop_propagation();
                }
            }))
    }

    fn setting_control(
        &self,
        s: &Setting,
        value: Option<&str>,
        disabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let id = s.id.clone();
        let label = match value {
            Some("") => "Blank",
            Some(value) => option_label(s, value),
            None => "Set value…",
        };
        let conservation = matches!(
            self.charge_support(&id),
            Some(ThresholdSupport::ConservationSwitch { .. })
        );
        let charge_options = self.charge_options(&id);
        let label = if conservation {
            match value {
                Some("0") => "Conservation off",
                Some("1") => "Conservation on",
                _ => label,
            }
        } else {
            label
        };
        let button = Button::new(SharedString::from(format!("value-{id}")))
            .outline()
            .compact()
            .w(px(VALUE_CONTROL_WIDTH))
            .disabled(disabled);
        // Reserve the compact button's padding and border, plus space for the caret.
        let value_text = |text: String, reserved: f32| {
            div()
                .max_w(px(VALUE_CONTROL_WIDTH - 18. - reserved))
                .line_clamp(1)
                .text_ellipsis()
                .overflow_hidden()
                .child(text)
        };

        if let Some((off, on)) = if conservation {
            Some(("0", "1"))
        } else {
            toggle_values(s)
        } && let Some(value) = value.filter(|v| *v == off || *v == on)
        {
            let enabled = value == on;
            return button
                .label(label.to_owned())
                .child(Switch::new("switch").small().checked(enabled))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let new_value = if enabled { off } else { on };
                    this.change_inline(&id, Override::Custom(new_value.into()), cx);
                }))
                .into_any_element();
        }

        if charge_options.is_some()
            || (matches!(s.kind, "select" | "bselect") && s.options().next().is_some())
        {
            let selected_label = match (s.id.as_str(), value) {
                ("TLP_WARN_LEVEL", Some("3")) => "Log & terminal",
                _ => label,
            };
            let button = button
                .child(value_text(selected_label.to_owned(), 24.))
                .tooltip(label.to_owned())
                .dropdown_caret(true);
            if disabled {
                return button.into_any_element();
            }
            let options =
                charge_options.unwrap_or_else(|| s.options().map(str::to_owned).collect());
            let options: Vec<_> = options
                .into_iter()
                .map(|option| {
                    let checked = value == Some(option.as_str());
                    let label = if conservation {
                        if option == "1" {
                            "Conservation on"
                        } else {
                            "Conservation off"
                        }
                    } else {
                        option_label(s, &option)
                    };
                    let label = label.to_owned();
                    (option, label, checked)
                })
                .collect();
            let ui = cx.weak_entity();
            let focus = self.focus.clone();
            let raw_epp = s.raw_epp;
            return button
                .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                    let menu = options.iter().fold(
                        menu.action_context(focus.clone()),
                        |menu, (next, label, checked)| {
                            let (ui, id, next) = (ui.clone(), id.clone(), next.clone());
                            menu.item(
                                PopupMenuItem::new(label.clone())
                                    .checked(*checked)
                                    .on_click(move |_, _, cx| {
                                        let _ = ui.update(cx, |this, cx| {
                                            this.change_inline(
                                                &id,
                                                Override::Custom(next.clone()),
                                                cx,
                                            )
                                        });
                                    }),
                            )
                        },
                    );
                    if raw_epp {
                        let (ui, id) = (ui.clone(), id.clone());
                        menu.item(PopupMenuItem::new("Custom EPP…").on_click(
                            move |_, window, cx| {
                                let (ui, id) = (ui.clone(), id.clone());
                                // The menu restores focus when it closes.
                                window.defer(cx, move |window, cx| {
                                    let _ = ui.update(cx, |this, cx| {
                                        this.open_editor(&id, false, window, cx);
                                        let editor = this.editor.as_mut().expect("open editor");
                                        editor.mode = Mode::Custom;
                                        editor
                                            .input
                                            .update(cx, |input, cx| input.focus(window, cx));
                                    });
                                });
                            },
                        ))
                    } else {
                        menu
                    }
                })
                .into_any_element();
        }

        let inline = matches!(s.kind, "entry" | "numeric")
            && !(id.starts_with("PLATFORM_PROFILE_ON_")
                && !self.model.platform_profiles.is_empty());
        let text = if value.is_some() {
            format!("Edit: {label}")
        } else {
            label.to_owned()
        };
        button
            .child(value_text(text.clone(), 0.))
            .tooltip(text)
            .on_click(cx.listener(move |this, _, window, cx| {
                this.open_editor(&id, inline, window, cx);
                if !inline {
                    this.editor.as_mut().expect("open editor").mode = Mode::Custom;
                }
            }))
            .into_any_element()
    }

    fn advanced_options(&self, setting: &Setting, editor: &Editor, cx: &mut Context<Self>) -> Div {
        let current_source = match &setting.source {
            Source::Default => "TLP intrinsic default",
            Source::DropIn(path) => path,
            Source::User => config::CONFIG_PATH,
            Source::Merged(_) => "Multiple contributions",
            Source::Unset => "Not configured",
        };
        let current = setting
            .effective
            .as_deref()
            .map(|v| {
                if v.is_empty() {
                    "Blank"
                } else {
                    option_label(setting, v)
                }
            })
            .unwrap_or("Not set");
        let choices = [
            (
                "inherit",
                "Use default or drop-in",
                Mode::Inherit,
                "Remove your entry from the main config. TLP uses a drop-in value or its built-in default, if available.".into(),
            ),
            (
                "custom",
                "Set a custom value",
                Mode::Custom,
                "Use a value you choose instead of a default or drop-in value.".into(),
            ),
            (
                "blank",
                "Set a blank value",
                Mode::Disabled,
                format!("Write {}=\"\" instead of falling back to a default or drop-in. A blank value doesn’t necessarily turn the feature off.", setting.id),
            ),
        ];
        column()
            .gap_3()
            .debug_selector(|| format!("advanced-options-{}", setting.id))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(metric("EFFECTIVE VALUE", current, IconName::Check))
                    .child(metric("SOURCE", current_source, IconName::File))
                    .child(metric(
                        "TLP DEFAULT",
                        setting.default.as_deref().unwrap_or("Not set"),
                        IconName::Settings,
                    )),
            )
            .when_some(match &setting.source {
                Source::Merged(sources) => Some(sources),
                _ => None,
            }, |this, sources| {
                this.child(panel().p_4().gap_2()
                    .child(eyebrow("VALUE CONTRIBUTIONS"))
                    .children(sources.iter().map(|source| muted(source.clone())))
                    .child(muted("TLP combines these values in order. Setting a custom value replaces the combined list; Reset removes only your entries.")))
            })
            .child(
                panel()
                    .p_4()
                    .gap_3()
                    .child(eyebrow("HOW SHOULD THIS VALUE BE SET?"))
                    .children(choices.into_iter().map(|(id, label, mode, description)| {
                        Radio::new(id)
                            .w_full()
                            .label(label)
                            .checked(editor.mode == mode)
                            .child(muted(description))
                            .debug_selector(|| format!("setting-mode-{id}"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let editor = this.editor.as_mut().expect("open editor");
                                editor.mode = mode;
                                editor.error = None;
                                cx.notify();
                            }))
                    }))
                    .when(editor.mode == Mode::Custom, |this| {
                        this.child(self.editor_controls(setting, editor, cx))
                    })
                    .when_some(editor.error.clone(), |this, error| {
                        this.child(div().text_color(rgb(RED)).child(error))
                    })
                    .child(
                        row()
                            .justify_end()
                            .gap_2()
                            .pt_2()
                            .child(
                                Button::new("cancel-edit")
                                    .ghost()
                                    .label("Cancel")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.cancel_editor(window, cx);
                                    })),
                            )
                            .child(
                                Button::new("stage")
                                    .primary()
                                    .label("Add to changes")
                                    .icon(IconName::Check)
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.stage(window, cx)
                                    })),
                            ),
                    ),
            )
            .when(!setting.doc.is_empty(), |this| {
                this.child(
                    panel()
                        .p_4()
                        .gap_2()
                        .child(eyebrow("ABOUT THIS PARAMETER"))
                        .children(setting.doc.lines().map(|line| muted(line.to_owned()))),
                )
            })
    }

    fn editor_controls(&self, setting: &Setting, editor: &Editor, cx: &mut Context<Self>) -> Div {
        let value = editor.input.read(cx).value();
        let multiple = matches!(setting.kind, "check" | "multiselect");
        let charge_options = self.charge_options(&setting.id);
        let conservation = matches!(
            self.charge_support(&setting.id),
            Some(ThresholdSupport::ConservationSwitch { .. })
        );
        let select = charge_options.is_some() || matches!(setting.kind, "bselect" | "select");
        let platform_list = setting.kind == "entry"
            && setting.id.starts_with("PLATFORM_PROFILE_ON_")
            && !self.model.platform_profiles.is_empty();
        let choices: Vec<_> = if platform_list {
            self.model.platform_profiles.clone()
        } else {
            charge_options.unwrap_or_else(|| setting.options().map(str::to_owned).collect())
        };
        column()
            .gap_3()
            .when((!select || setting.raw_epp) && editor.disk_fields.is_empty(), |this| {
                this.child(Input::new(&editor.input).w_full())
            })
            .when(setting.raw_epp, |this| {
                this.child(muted("Choose a preset or enter 0 (performance) to 255 (power saving). The performance governor or dynamic EPP can restrict numeric values."))
            })
            .when(!editor.disk_fields.is_empty(), |this| {
                this.child(muted("One value per configured drive, in order. Use keep to leave a drive unchanged."))
                    .children(editor.disk_fields.iter().map(|(name, _, input)| {
                        row().gap_3()
                            .child(div().flex_1().min_w_0().child(muted(name.clone())))
                            .child(div().w(px(148.)).child(Input::new(input)))
                    }))
            })
            .when(platform_list, |this| this.child(muted("Profiles available on this laptop. Click to add or remove a profile from the list.")))
            .when(select || multiple || platform_list, |this| {
                this.child(
                    row()
                        .flex_wrap()
                        .gap_2()
                        .children(choices.into_iter().enumerate().map(|(i, option)| {
                            let chosen = value.split_whitespace().any(|v| v == option);
                            choice(
                                ("option", i),
                                if conservation { if option == "1" { "Conservation on" } else { "Conservation off" } } else { option_label(setting, &option) }.to_owned(),
                                chosen,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if multiple || platform_list {
                                        this.toggle_token(&option, window, cx);
                                    } else {
                                        this.set_editor_value(option.clone(), window, cx);
                                    }
                                },
                            ))
                        })),
                )
            })
            .when(!select, |this| this.when_some(self.range_hint(setting), |this, hint| this.child(muted(hint))))
            .when(!editor.devices.is_empty(), |this| {
                this.child(eyebrow("DETECTED DEVICES"))
                    .child(row().flex_wrap().gap_2().children(
                        editor.devices.iter().enumerate().map(|(i, device)| {
                            let token = device.value.clone();
                            let chosen = value.split_whitespace().any(|v| self.same_device(setting, &token, v));
                            choice(
                                ("device", i),
                                short(&format!("{} · {}", device.value, device.label), 55),
                                chosen,
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| this.toggle_token(&token, window, cx),
                            ))
                        }),
                    ))
            })
    }

    fn range_hint(&self, setting: &Setting) -> Option<String> {
        if let Some((min, max)) = self.charge_range(&setting.id) {
            return Some(format!("Hardware range: {min}–{max}%"));
        }
        if let Some(ThresholdSupport::Unsupported(reason)) = self.charge_support(&setting.id) {
            return Some(reason.clone());
        }
        let (min, max) = setting.range()?;
        let suffix = if setting.kind == "disklistview" {
            " per drive (or keep)"
        } else if setting.id.contains("_CHARGE_THRESH_") {
            " in config; hardware limits may differ"
        } else {
            ""
        };
        Some(format!("Allowed range: {min}–{max}{suffix}"))
    }

    fn toggle_token(&mut self, token: &str, window: &mut Window, cx: &mut Context<Self>) {
        let value = self
            .editor
            .as_ref()
            .expect("open editor")
            .input
            .read(cx)
            .value();
        let mut parts: Vec<_> = value.split_whitespace().collect();
        let editor = self.editor.as_ref().expect("open editor");
        let setting = self.model.setting(&editor.id).expect("valid editor");
        if parts.iter().any(|v| self.same_device(setting, token, v)) {
            parts.retain(|v| !self.same_device(setting, token, v));
        } else {
            parts.push(token);
        }
        self.set_editor_value(parts.join(" "), window, cx);
    }

    fn same_device(&self, setting: &Setting, token: &str, value: &str) -> bool {
        token == value
            || (setting.kind == "disklist"
                && self.disks.as_ref().is_some_and(|disks| {
                    disks
                        .iter()
                        .any(|disk| disk.matches(token) && disk.matches(value))
                }))
    }

    fn preview_view(&self, preview: &Preview, cx: &mut Context<Self>) -> impl IntoElement {
        let disabled = self.busy || self.model.demo || self.needs_reload;
        column().flex_1().min_h_0().w_full().max_w(px(1050.)).mx_auto().p_6().gap_4()
            .child(section("Review changes", if self.model.demo { "Preview only. Demo mode cannot save or apply settings." }
                else { "Save only writes to disk without applying. Save & apply also runs TLP and may ask for administrator approval twice." }))
            .child(row().justify_between().child(badge(format!("{} pending settings", self.changes.len()), AMBER, RAISED))
                .child(mono().text_color(rgb(MUTED)).child(config::CONFIG_PATH)))
            .child(row().justify_end().flex_wrap().gap_2().debug_selector(|| "review-actions".into())
                .child(Button::new("cancel-review").outline().label("Back to settings").icon(IconName::ArrowLeft).disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| { this.preview = None; this.focus.focus(window, cx); cx.notify(); })))
                .child(Button::new("save").primary().label("Save only").icon(Glyph::Save)
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, window, cx| this.save(false, window, cx))))
                .child(Button::new("save-apply").outline().label("Save & apply").icon(Glyph::Apply)
                    .disabled(disabled)
                    .on_click(cx.listener(|this, _, window, cx| this.save(true, window, cx)))))
            .child(log_panel("diff-scroll", &preview.diff, true))
    }

    fn diagnostics(&self, cx: &mut Context<Self>) -> impl IntoElement {
        column()
            .flex_1()
            .min_h_0()
            .w_full()
            .max_w(px(1050.))
            .mx_auto()
            .p_6()
            .gap_4()
            .child(section(
                "Diagnostics",
                "Inspect TLP’s status, effective settings, and recognized devices.",
            ))
            .child(
                row()
                    .flex_wrap()
                    .gap_2()
                    .child(
                        Button::new("simple-stats")
                            .label("Simple report")
                            .icon(IconName::File)
                            .disabled(self.busy || self.model.demo)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.fetch_stats(&["-r", "-t", "-c", "-s", "-u"], false, window, cx)
                            })),
                    )
                    .child(
                        Button::new("full-stats")
                            .outline()
                            .label("Full report (admin)")
                            .icon(IconName::SquareTerminal)
                            .disabled(self.busy || self.model.demo)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.fetch_stats(&[], true, window, cx)
                            })),
                    )
                    .child(self.report_menu(cx))
                    .child(
                        Button::new("drop-in-files")
                            .outline()
                            .label("Drop-in files")
                            .tooltip("Edit an existing TLP drop-in. Save or discard pending settings first.")
                            .disabled(!self.can_apply())
                            .on_click(cx.listener(|this, _, window, cx| this.show_drop_ins(window, cx))),
                    )
                    .when(!self.model.config_warnings.is_empty(), |this| {
                        this.child(
                            Button::new("config-notices")
                                .outline()
                                .label(format!(
                                    "Config notices ({})",
                                    self.model.config_warnings.len()
                                ))
                                .disabled(self.busy)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.output = this.model.config_warnings.join("\n");
                                    cx.notify();
                                })),
                        )
                    })
                    .child(div().flex_1())
                    .child(
                        Button::new("copy-stats")
                            .ghost()
                            .label("Copy output")
                            .icon(IconName::Copy)
                            .on_click(cx.listener(|this, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(
                                    this.output.clone(),
                                ));
                                this.message =
                                    Some((false, "Report copied to the clipboard.".into()));
                                cx.notify();
                            })),
                    ),
            )
            .child(log_panel("stats-scroll", &self.output, false))
    }

    fn report_menu(&self, cx: &mut Context<Self>) -> AnyElement {
        let button = Button::new("more-reports")
            .outline()
            .label("More reports")
            .dropdown_caret(true)
            .disabled(self.busy || self.model.demo);
        if self.busy || self.model.demo {
            return button.into_any_element();
        }
        // Flags introduced after 1.3 are gated against the installed version.
        let reports: &[(&str, &[&str], bool, u32)] = &[
            ("Configuration differences", &["--cdiff"], false, 4),
            ("Processor", &["-p"], false, 3),
            ("PCIe devices", &["-e"], false, 3),
            ("Disks (admin)", &["-d"], true, 3),
            ("Graphics (admin)", &["-g"], true, 3),
            ("Battery (admin)", &["-b"], true, 3),
            ("Power supply", &["--psup"], false, 3),
            ("udev rules", &["--udev"], false, 4),
            ("Profiles daemon", &["--pd-diag"], false, 9),
            ("SATA warnings (admin)", &["-w"], true, 3),
            ("TLP trace (admin)", &["-T"], true, 3),
            (
                "TLP & NetworkManager trace (admin)",
                &["--trace-nm"],
                true,
                9,
            ),
        ];
        let minor = self.tlp_minor();
        let focus = self.focus.clone();
        let ui = cx.weak_entity();
        button
            .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
                reports.iter().filter(|r| minor >= r.3).fold(
                    menu.action_context(focus.clone()),
                    |menu, &(label, args, admin, _)| {
                        let ui = ui.clone();
                        menu.item(PopupMenuItem::new(label).on_click(move |_, window, cx| {
                            let _ =
                                ui.update(cx, |this, cx| this.fetch_stats(args, admin, window, cx));
                        }))
                    },
                )
            })
            .into_any_element()
    }

    fn confirm_view(&self, confirm: &Confirm, cx: &mut Context<Self>) -> impl IntoElement {
        let (title, message, button) = match confirm {
            Confirm::Close => (
                "Unsaved changes",
                "Close TLP UI without saving your edits?",
                "Discard and quit",
            ),
            Confirm::Reload => (
                "Reload configuration?",
                "Reloading will replace your pending edits with the settings on disk.",
                "Discard and reload",
            ),
            Confirm::Discard => (
                "Discard all changes?",
                "This clears the pending settings without changing any files.",
                "Discard changes",
            ),
            Confirm::DiscardDropIn => (
                "Discard drop-in edits?",
                "This clears your edits without changing the file on disk.",
                "Discard edits",
            ),
            Confirm::Battery(action, _) => (
                action.label(),
                action.description(),
                if matches!(
                    action,
                    BatteryAction::Discharge | BatteryAction::Recalibrate
                ) {
                    "Copy terminal command"
                } else {
                    "Continue (admin)"
                },
            ),
        };
        let runtime = matches!(confirm, Confirm::Battery(..));
        column()
            .flex_1()
            .justify_center()
            .items_center()
            .p_6()
            .child(
                panel()
                    .w_full()
                    .max_w(px(490.))
                    .p_5()
                    .gap_4()
                    .child(eyebrow(if runtime {
                        "BATTERY ACTION"
                    } else {
                        "UNSAVED EDITS"
                    }))
                    .child(heading(title))
                    .child(muted(message))
                    .when_some(
                        match confirm {
                            Confirm::Battery(_, name) => Some(name),
                            _ => None,
                        },
                        |this, name| {
                            this.child(muted(format!(
                                "Battery: {name}. The configuration on disk will not change."
                            )))
                        },
                    )
                    .child(
                        row()
                            .justify_end()
                            .gap_2()
                            .child(
                                Button::new("cancel-confirm")
                                    .outline()
                                    .label(if runtime { "Cancel" } else { "Keep editing" })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.confirm = None;
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("accept-confirm")
                                    .primary()
                                    .label(button)
                                    .on_click(
                                        cx.listener(|this, _, window, cx| this.confirm(window, cx)),
                                    ),
                            ),
                    ),
            )
    }
}

fn profile_status(status: &str) -> &str {
    let value = status_field(status, "TLP profile");
    if value != "Unknown" {
        value
    } else {
        status_field(status, "Power profile")
    }
}

fn threshold_summary(label: &str, support: &ThresholdSupport) -> String {
    match support {
        ThresholdSupport::Numeric {
            values, current, ..
        } => {
            let values = match values {
                ThresholdValues::Range { min, max } => format!("{min}–{max}%"),
                ThresholdValues::Discrete(values) => values
                    .iter()
                    .map(|n| format!("{n}%"))
                    .collect::<Vec<_>>()
                    .join(", "),
            };
            let current = current.map_or_else(|| "not reported".to_owned(), |n| format!("{n}%"));
            format!("{label} charging: {current} now; allowed: {values}")
        }
        ThresholdSupport::ConservationSwitch { enabled, .. } => {
            format!(
                "Conservation mode: {}",
                match enabled {
                    Some(true) => "on",
                    Some(false) => "off",
                    None => "state not reported",
                }
            )
        }
        ThresholdSupport::Unsupported(reason) | ThresholdSupport::Unknown(reason) => {
            format!("{label} charging: {reason}")
        }
    }
}

fn nav(id: impl Into<ElementId>, title: &str, glyph: impl Into<Icon>, active: bool) -> Button {
    // Buttons center their label, so lay the icon and title out as a row.
    let button = Button::new(id).w_full().child(
        row()
            .w_full()
            .gap_2()
            .child(icon(glyph))
            .child(title.to_owned()),
    );
    if active {
        button.text_color(rgb(ACCENT)).bg(rgb(ACCENT_BG))
    } else {
        button.ghost().text_color(rgb(MUTED))
    }
}

fn choice(id: impl Into<ElementId>, label: String, selected: bool) -> Button {
    let button = Button::new(id).small().label(label);
    if selected {
        button.primary().icon(IconName::Check)
    } else {
        button.outline()
    }
}

fn metric(label: &'static str, value: &str, glyph: IconName) -> Div {
    panel()
        .flex_1()
        .min_w_0()
        .px_4()
        .py_3()
        .gap_2()
        .child(
            row()
                .gap_2()
                .child(icon(glyph).text_color(rgb(ACCENT)))
                .child(eyebrow(label)),
        )
        .child(
            div()
                .text_base()
                .text_ellipsis()
                .font_weight(FontWeight::SEMIBOLD)
                .child(value.to_owned()),
        )
}

pub(super) fn log_panel(id: &'static str, text: &str, diff: bool) -> impl IntoElement {
    panel().flex_1().min_h_0().overflow_hidden().child(
        column()
            .id(id)
            .debug_selector(|| id.into())
            .flex_1()
            .min_h_0()
            .overflow_scroll()
            .px_4()
            .py_3()
            .children(text.lines().map(|line| {
                let color = if (diff && (line.starts_with("@@") || line.starts_with('+')))
                    || (!diff && line.starts_with("+++"))
                {
                    ACCENT
                } else if diff && line.starts_with('-') {
                    RED
                } else {
                    MUTED
                };
                mono()
                    .line_height(px(20.))
                    .text_color(rgb(color))
                    .whitespace_nowrap()
                    .child(line.to_owned())
            })),
    )
}

fn short(text: &str, max: usize) -> String {
    let mut chars = text.chars();
    let short: String = chars.by_ref().take(max).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

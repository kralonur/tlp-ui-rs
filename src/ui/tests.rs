use super::{Find, Mode, Model, Override, Review, Saved, TlpUi, init_theme};
use gpui_kit::component::Root;
use gpui_kit::{
    AppContext, Empty, Entity, KeyBinding, Modifiers, TestAppContext, VisualTestContext, px, size,
};

fn demo_window(cx: &mut TestAppContext) -> (Entity<TlpUi>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::component::init(cx);
        init_theme(cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-f", Find, Some("TlpUi")),
            KeyBinding::new("ctrl-s", Review, Some("TlpUi")),
        ]);
    });
    let (_, cx) = cx.add_window_view(|_, _| Empty);
    let app = cx.update(|window, cx| {
        let app = cx.new(|cx| TlpUi::new(true, window, cx));
        window.replace_root(cx, |window, cx| Root::new(app.clone(), window, cx));
        app
    });
    cx.simulate_resize(size(px(1100.), px(790.)));
    cx.run_until_parked();
    (app, cx)
}

#[gpui_kit::test]
fn demo_search_edit_and_review(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("tlp_enable");
    cx.read(|cx| assert_eq!(app.read(cx).search.read(cx).value().as_ref(), "tlp_enable"));

    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            ui.open_editor("TLP_ENABLE", false, window, cx);
            ui.editor.as_mut().unwrap().mode = Mode::Custom;
            ui.set_editor_value("0".into(), window, cx);
            ui.stage(window, cx);
            assert_eq!(ui.changes["TLP_ENABLE"], Override::Custom("0".into()));
        })
    });
    cx.simulate_keystrokes("ctrl-s");
    let actions = cx.debug_bounds("review-actions").expect("review buttons");
    let diff = cx.debug_bounds("diff-scroll").expect("review diff");
    assert!(
        actions.bottom() <= diff.top(),
        "save actions belong above the diff"
    );
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            let review = ui.preview.as_ref().expect("Ctrl+S opens review");
            assert!(review.diff.contains("+TLP_ENABLE=\"0\""));
            assert!(ui.model.demo);
            let original = ui.model.original.clone();
            ui.save(false, window, cx);
            assert!(!ui.busy, "demo mode must never start a save");
            ui.save(true, window, cx);
            assert!(
                !ui.busy,
                "demo mode must never start a combined save and apply"
            );
            ui.apply_saved(window, cx);
            assert!(!ui.busy, "demo mode must never start TLP");
            assert_eq!(ui.model.original, original);
            assert!(!ui.may_close(window, cx), "pending edits need confirmation");
        })
    });
}

#[gpui_kit::test]
fn search_matches_visible_labels_and_old_keys_and_can_be_cleared(cx: &mut TestAppContext) {
    let (_, cx) = demo_window(cx);
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("Processor Boost Balanced");
    assert!(cx.debug_bounds("value-CPU_BOOST_ON_BAL").is_some());
    assert!(cx.debug_bounds("value-CPU_BOOST_ON_PRF").is_none());

    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("cpu_boost_on_bat");
    assert!(cx.debug_bounds("value-CPU_BOOST_ON_BAL").is_some());
    assert!(cx.debug_bounds("value-CPU_HWP_DYN_BOOST_ON_BAL").is_none());

    cx.simulate_keystrokes("escape");
    assert!(cx.debug_bounds("value-TLP_ENABLE").is_some());
    assert!(cx.debug_bounds("value-CPU_BOOST_ON_BAL").is_none());
}

#[gpui_kit::test]
fn undo_restores_one_saved_setting_without_discarding_other_edits(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.simulate_resize(size(px(820.), px(540.)));
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.replace_model(
                Model::from_data(
                    "TLP_ENABLE=1\n".into(),
                    "--- TLP 1.11.0 ---\n/etc/tlp.conf L0001: TLP_ENABLE=\"1\"\n",
                    "",
                    "",
                    String::new(),
                    true,
                )
                .unwrap(),
            );
            ui.change_inline("TLP_AUTO_SWITCH", Override::Custom("1".into()), cx);
        })
    });
    let click = |cx: &mut VisualTestContext, id| {
        let bounds = cx.debug_bounds(id).expect("visible control");
        cx.simulate_click(bounds.center(), Modifiers::none());
    };
    click(cx, "reset-TLP_ENABLE");
    assert!(cx.debug_bounds("status-TLP_ENABLE:Reset on save").is_some());
    click(cx, "undo-TLP_ENABLE");
    assert!(
        cx.debug_bounds("status-TLP_ENABLE:Saved override")
            .is_some()
    );
    click(cx, "value-TLP_ENABLE");
    assert!(cx.debug_bounds("status-TLP_ENABLE:Unsaved edit").is_some());
    click(cx, "undo-TLP_ENABLE");
    cx.simulate_keystrokes("ctrl-s");
    cx.read(|cx| {
        let preview = app.read(cx).preview.as_ref().unwrap();
        assert_eq!(preview.updated, "TLP_ENABLE=1\nTLP_AUTO_SWITCH=\"1\"\n");
    });
}

#[gpui_kit::test]
fn search_index_follows_reloaded_catalog(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.read(|cx| assert!(app.read(cx).search_index.get().is_none()));
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("USB_DENYLIST");
    assert!(cx.debug_bounds("value-USB_DENYLIST").is_some());
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.replace_model(
                Model::from_data(
                    String::new(),
                    "--- TLP 1.3.1 ---",
                    "",
                    "",
                    String::new(),
                    true,
                )
                .unwrap(),
            );
            cx.notify();
        })
    });
    assert!(cx.debug_bounds("value-USB_DENYLIST").is_none());
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("usb_blacklist");
    assert!(cx.debug_bounds("value-USB_BLACKLIST").is_some());
}

#[gpui_kit::test]
fn setting_badges_distinguish_defaults_unset_saved_and_pending(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.simulate_resize(size(px(820.), px(540.)));
    let value = cx.debug_bounds("value-TLP_ENABLE").unwrap();
    let default = cx.debug_bounds("status-TLP_ENABLE:TLP default").unwrap();
    assert!(default.top() >= value.bottom() && default.right() == value.right());
    assert!(
        cx.debug_bounds("status-TLP_PROFILE_DEFAULT:Not set")
            .is_some()
    );

    cx.simulate_click(value.center(), Modifiers::none());
    assert!(cx.debug_bounds("status-TLP_ENABLE:Unsaved edit").is_some());

    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.changes.clear();
            let setting = ui
                .model
                .categories
                .iter_mut()
                .flat_map(|category| &mut category.groups)
                .flat_map(|group| &mut group.settings)
                .find(|setting| setting.id == "TLP_ENABLE")
                .unwrap();
            setting.saved = Override::Custom(setting.default.clone().unwrap());
            setting.source = crate::config::Source::User;
            cx.notify();
        });
    });
    assert!(
        cx.debug_bounds("status-TLP_ENABLE:Saved override")
            .is_some()
    );

    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.change_inline("TLP_ENABLE", Override::Inherit, cx)
        });
    });
    assert!(cx.debug_bounds("status-TLP_ENABLE:Reset on save").is_some());
}

#[gpui_kit::test]
fn advanced_chevron_expands_and_collapses_in_the_settings_list(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.simulate_resize(size(px(1100.), px(600.)));
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.scroll.set_offset(gpui_kit::point(px(0.), px(-32.)));
            cx.notify();
        });
    });
    let toggle = "advanced-TLP_ENABLE";
    let options = "advanced-options-TLP_ENABLE";
    let value = "value-TLP_ENABLE";
    let before = cx.debug_bounds(value).expect("setting is visible");
    let next_before = cx.debug_bounds("value-TLP_AUTO_SWITCH").unwrap();
    let scroll_before = cx.read(|cx| app.read(cx).scroll.offset());
    assert!(scroll_before.y < px(0.));
    let toggle_position = cx.debug_bounds(toggle).unwrap().center();

    assert!(cx.debug_bounds(options).is_none());
    cx.simulate_click(toggle_position, Modifiers::none());
    let expanded = cx.debug_bounds(options).expect("expanded options");
    assert!(expanded.top() >= before.bottom());
    assert_eq!(cx.debug_bounds(value), Some(before));
    assert!(cx.debug_bounds("value-TLP_AUTO_SWITCH").unwrap().top() >= expanded.bottom());
    assert_eq!(cx.read(|cx| app.read(cx).scroll.offset()), scroll_before);

    let collapse_position = cx.debug_bounds(toggle).unwrap().center();
    cx.simulate_click(collapse_position, Modifiers::none());
    cx.read(|cx| assert!(app.read(cx).editor.is_none(), "chevron should collapse"));
    assert_eq!(cx.debug_bounds("value-TLP_AUTO_SWITCH"), Some(next_before));
    assert_eq!(cx.debug_bounds(value), Some(before));
    cx.read(|cx| assert!(app.read(cx).changes.is_empty()));

    // Reach the first setting's chevron by tabbing, then use the arrow keys.
    for _ in 0..24 {
        cx.simulate_keystrokes("tab right");
        if cx.read(|cx| app.read(cx).editor.is_some()) {
            break;
        }
    }
    cx.read(|cx| assert_eq!(app.read(cx).editor.as_ref().unwrap().id, "TLP_ENABLE"));
    cx.simulate_keystrokes("left");
    cx.read(|cx| assert!(app.read(cx).editor.is_none()));
}

#[gpui_kit::test]
fn advanced_blank_is_explicit_and_default_removes_the_change(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| ui.open_editor("TLP_ENABLE", false, window, cx));
    });
    let choose_and_stage = |cx: &mut VisualTestContext, selector| {
        let bounds = cx.debug_bounds(selector).expect("advanced value choice");
        cx.simulate_click(bounds.center(), Modifiers::none());
        cx.update(|window, cx| {
            app.update(cx, |ui, cx| ui.stage(window, cx));
        });
    };

    choose_and_stage(cx, "setting-mode-blank");
    assert!(cx.debug_bounds("status-TLP_ENABLE:Unsaved edit").is_some());
    cx.simulate_keystrokes("ctrl-s");
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            assert_eq!(ui.changes["TLP_ENABLE"], Override::Disabled);
            assert!(
                ui.preview
                    .as_ref()
                    .unwrap()
                    .diff
                    .contains("+TLP_ENABLE=\"\"")
            );
            ui.preview = None;
            ui.open_editor("TLP_ENABLE", false, window, cx);
        });
    });

    choose_and_stage(cx, "setting-mode-inherit");
    cx.read(|cx| assert!(app.read(cx).changes.is_empty()));
}

#[gpui_kit::test]
fn opening_an_unset_value_is_not_an_unsaved_edit(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("START_CHARGE_THRESH_BAT0");
    let field = cx.debug_bounds("value-START_CHARGE_THRESH_BAT0").unwrap();
    cx.simulate_click(field.center(), Modifiers::none());
    let can_close = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| app.update(cx, |ui, cx| ui.may_close(window, cx)))
    };
    assert!(can_close(cx));
    cx.simulate_input("75");
    assert!(!can_close(cx), "unstaged input still needs confirmation");
}

#[gpui_kit::test]
fn failed_save_keeps_review_and_unsaved_changes(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.change_inline("TLP_ENABLE", Override::Custom("0".into()), cx);
        });
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            ui.busy = true;
            ui.finish_save(Err(anyhow::anyhow!(
                "No PolicyKit authentication agent is running."
            )));
            assert!(!ui.busy);
            let (error, message) = ui.message.as_ref().unwrap();
            assert!(*error && message.contains("edits are still pending"));
            assert_eq!(ui.changes["TLP_ENABLE"], Override::Custom("0".into()));
            assert!(
                ui.preview
                    .as_ref()
                    .unwrap()
                    .diff
                    .contains("+TLP_ENABLE=\"0\"")
            );
            assert!(
                !ui.may_close(window, cx),
                "still prompt before discarding edits"
            );
        });
    });
}

#[gpui_kit::test]
fn failed_apply_after_save_does_not_keep_edits_pending(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            ui.change_inline("TLP_ENABLE", Override::Custom("0".into()), cx);
        });
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            let mut model = Model::load(true).unwrap();
            model.original = ui.preview.as_ref().unwrap().updated.clone();
            ui.busy = true;
            ui.finish_save(Ok(Saved {
                reload: Ok(model),
                apply: Some(Err(anyhow::anyhow!("Authorization cancelled."))),
            }));
            let (error, message) = ui.message.as_ref().unwrap();
            assert!(*error && message.contains("Saved to disk, but applying failed"));
            assert!(ui.model.original.contains("TLP_ENABLE=\"0\""));
            assert!(ui.preview.is_none() && ui.changes.is_empty());
            assert!(ui.may_close(window, cx));
        });
    });
}

#[gpui_kit::test]
fn apply_is_in_the_toolbar_even_with_no_unsaved_edits(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    assert!(cx.debug_bounds("toolbar-apply").is_none());
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            assert!(!ui.can_apply());
            // Verify the live layout and guards without running an authorized command.
            ui.model.demo = false;
            ui.navigate(super::Scope::Category(1), window, cx);
            assert!(ui.changes.is_empty() && ui.can_apply());
        });
    });
    cx.simulate_resize(size(px(820.), px(540.)));
    let apply = cx
        .debug_bounds("toolbar-apply")
        .expect("apply button on any category");
    assert!(apply.bottom() <= px(66.) && apply.right() < px(820.));
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            ui.change_inline("TLP_ENABLE", Override::Custom("0".into()), cx);
            assert!(!ui.can_apply());
            ui.apply_saved(window, cx);
            assert!(!ui.busy);
        });
    });
}

#[gpui_kit::test]
fn inline_controls_stage_validate_and_undo(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    let click = |cx: &mut VisualTestContext, id| {
        let bounds = cx
            .debug_bounds(id)
            .unwrap_or_else(|| panic!("Missing control: {id}"));
        cx.simulate_click(bounds.center(), Modifiers::none());
    };
    click(cx, "value-TLP_ENABLE");
    cx.read(|cx| {
        assert_eq!(
            app.read(cx).changes["TLP_ENABLE"],
            Override::Custom("0".into())
        )
    });
    click(cx, "value-TLP_ENABLE");
    cx.read(|cx| assert!(app.read(cx).changes.is_empty()));

    click(cx, "value-TLP_AUTO_SWITCH");
    cx.simulate_keystrokes("down down enter");
    cx.read(|cx| {
        assert_eq!(
            app.read(cx).changes["TLP_AUTO_SWITCH"],
            Override::Custom("1".into())
        )
    });

    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input("start charging");
    cx.read(|cx| {
        assert_eq!(
            app.read(cx).search.read(cx).value().as_ref(),
            "start charging"
        )
    });
    click(cx, "value-START_CHARGE_THRESH_BAT0");
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("100");
    cx.simulate_keystrokes("enter");
    cx.read(|cx| assert!(app.read(cx).editor.as_ref().unwrap().error.is_some()));
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("75");
    cx.simulate_keystrokes("enter ctrl-s");
    cx.read(|cx| {
        let diff = &app.read(cx).preview.as_ref().expect("pending changes").diff;
        assert!(diff.contains("+START_CHARGE_THRESH_BAT0=\"75\""));
        assert!(diff.contains("+TLP_AUTO_SWITCH=\"1\""));
        assert!(!diff.contains("+TLP_ENABLE="));
    });
}

#[gpui_kit::test]
fn raw_epp_editor_keeps_presets_and_reviews_only_valid_values(cx: &mut TestAppContext) {
    use crate::hardware::CpuOptions;

    let (app, cx) = demo_window(cx);
    let id = "CPU_ENERGY_PERF_POLICY_ON_BAL";
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            assert!(
                ui.model
                    .setting(id)
                    .unwrap()
                    .validate(&Override::Custom("127".into()))
                    .is_err()
            );
            ui.model.set_cpu_options(CpuOptions {
                epp: ["power", "dynamic", "balance_power", "custom"]
                    .map(str::to_owned)
                    .to_vec(),
                raw_epp: true,
                ..CpuOptions::default()
            });
            let setting = ui.model.setting(id).unwrap();
            assert_eq!(
                setting.options().collect::<Vec<_>>(),
                ["power", "balance_power"]
            );
            for value in ["0", "127", "255", "power"] {
                assert!(
                    setting.validate(&Override::Custom(value.into())).is_ok(),
                    "{value}"
                );
            }
            for value in ["256", "-1", "08", "0x80", "12 34", "dynamic"] {
                assert!(
                    setting.validate(&Override::Custom(value.into())).is_err(),
                    "{value}"
                );
            }
            cx.notify();
        });
    });
    cx.simulate_keystrokes("ctrl-f");
    cx.simulate_input(id);
    let bounds = cx
        .debug_bounds("value-CPU_ENERGY_PERF_POLICY_ON_BAL")
        .unwrap();
    cx.simulate_click(bounds.center(), Modifiers::none());
    cx.simulate_keystrokes("down down down enter");
    cx.read(|cx| {
        let editor = app
            .read(cx)
            .editor
            .as_ref()
            .expect("Custom EPP opens the editor");
        assert_eq!(editor.id, id);
        assert!(editor.mode == Mode::Custom);
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("256");
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            ui.stage(window, cx);
            assert!(ui.editor.as_ref().unwrap().error.is_some());
            assert!(ui.changes.is_empty());
        });
    });
    cx.simulate_keystrokes("ctrl-a");
    cx.simulate_input("127");
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            ui.stage(window, cx);
            assert_eq!(ui.changes[id], Override::Custom("127".into()));
        });
    });
    cx.simulate_keystrokes("ctrl-s");
    cx.read(|cx| {
        let review = app.read(cx).preview.as_ref().expect("staged numeric EPP");
        assert!(
            review
                .diff
                .contains("+CPU_ENERGY_PERF_POLICY_ON_BAL=\"127\"")
        );
    });
}

#[gpui_kit::test]
fn per_drive_edit_keeps_positions_and_expands_tlp_fallback(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.update(|window, cx| {
        app.update(cx, |ui, cx| {
            ui.change_inline("DISK_DEVICES", Override::Custom("sdb sda".into()), cx);
            ui.change_inline("DISK_APM_LEVEL_ON_PRF", Override::Custom("128".into()), cx);
            ui.open_editor("DISK_APM_LEVEL_ON_PRF", false, window, cx);
            let editor = ui.editor.as_ref().unwrap();
            assert_eq!(editor.disk_fields[0].0, "sdb");
            assert_eq!(editor.disk_fields[1].1, "128");
            assert_eq!(editor.state(cx), Override::Custom("128".into()));
            editor.disk_fields[0]
                .2
                .update(cx, |field, cx| field.set_value("", window, cx));
            ui.stage(window, cx);
            assert_eq!(
                ui.changes["DISK_APM_LEVEL_ON_PRF"],
                Override::Custom("keep 128".into())
            );
            // A single-drive setup still gets per-drive fields for an inherited 2-drive value,
            // while a manually saved extra-token list stays on the raw input.
            ui.change_inline("DISK_DEVICES", Override::Custom("nvme0n1".into()), cx);
            ui.open_editor("DISK_APM_LEVEL_ON_BAL", false, window, cx);
            ui.editor.as_mut().unwrap().mode = Mode::Custom;
            let editor = ui.editor.as_ref().unwrap();
            assert_eq!(editor.disk_fields.len(), 1);
            assert_eq!(editor.disk_fields[0].0, "nvme0n1");
            assert_eq!(editor.state(cx), Override::Custom("128".into()));
            ui.cancel_editor(window, cx);
            ui.open_editor("DISK_APM_LEVEL_ON_PRF", false, window, cx);
            assert!(ui.editor.as_ref().unwrap().disk_fields.is_empty());
        });
    });
}

#[gpui_kit::test]
fn missing_daemon_or_pending_edits_prevent_profile_switch(cx: &mut TestAppContext) {
    let (app, cx) = demo_window(cx);
    cx.update(|_, cx| {
        app.update(cx, |ui, cx| {
            assert!(!ui.can_switch_profile());
            ui.model.demo = false;
            ui.model.status.push_str("tlp-pd = enabled, not running\n");
            assert!(!ui.can_switch_profile());
            ui.model.status = ui.model.status.replace("not running", "running");
            assert!(ui.can_switch_profile());
            ui.change_inline("TLP_ENABLE", Override::Custom("0".into()), cx);
            assert!(!ui.can_switch_profile());
        });
    });
}

#[gpui_kit::test]
fn confirmed_conservation_slot_uses_binary_values_and_guards_actions(cx: &mut TestAppContext) {
    use crate::runtime::{BatteryAction, parse_battery_report};
    let (app, cx) = demo_window(cx);
    cx.update(|_, cx| {
        app.update(cx, |ui, _cx| {
            ui.battery = Some(parse_battery_report(
                "\
--- TLP 1.11.0 ---
+++ Battery Care
Plugin: samsung
Supported features: charge threshold
Parameter value range:
* STOP_CHARGE_THRESH_BAT0: 0(off), 1(on) -- battery life extender
/sys/devices/platform/samsung/battery_life_extender = 1 (80%)
+++ Battery Status: BAT1
/sys/class/power_supply/BAT1/status = Not charging
",
            ));
            assert_eq!(
                ui.charge_options("STOP_CHARGE_THRESH_BAT0").unwrap(),
                ["0", "1"]
            );
            assert!(ui.charge_options("STOP_CHARGE_THRESH_BAT1").is_none());
            assert!(
                ui.stage_override(
                    "STOP_CHARGE_THRESH_BAT0",
                    Override::Custom("80".into()),
                    true
                )
                .is_err()
            );
            assert!(!ui.can_run_battery_action(BatteryAction::FullCharge, "BAT1"));
            ui.model.demo = false;
            assert!(ui.can_run_battery_action(BatteryAction::FullCharge, "BAT1"));
            assert!(!ui.can_run_battery_action(BatteryAction::FullCharge, "BAT0"));
            assert!(!ui.can_run_battery_action(BatteryAction::Recalibrate, "BAT1"));
            ui.stage_override(
                "STOP_CHARGE_THRESH_BAT0",
                Override::Custom("1".into()),
                true,
            )
            .unwrap();
            assert!(!ui.can_run_battery_action(BatteryAction::FullCharge, "BAT1"));
        });
    });
}

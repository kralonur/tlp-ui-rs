use super::*;
use crate::runtime::{ThresholdSupport, ThresholdValues};

impl TlpUi {
    pub(super) fn probe_battery(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy || self.model.demo || !self.base_page() {
            return;
        }
        self.busy = true;
        self.message = None;
        let work = cx.background_spawn(async {
            let report = BatterySupport::probe();
            (report, config::diagnostic_stats(&["-s"], false))
        });
        cx.spawn_in(window, async move |entity, cx| {
            let (report, status) = work.await;
            _ = entity.update(cx, |this, cx| {
                this.busy = false;
                this.battery = Some(report);
                if let Ok(status) = status {
                    this.model.status = status;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn charge_support(&self, id: &str) -> Option<&ThresholdSupport> {
        let (is_start, slot) = if let Some(slot) = id.strip_prefix("START_CHARGE_THRESH_") {
            (true, slot)
        } else {
            (false, id.strip_prefix("STOP_CHARGE_THRESH_")?)
        };
        self.battery.as_ref()?.batteries.iter().find_map(|battery| {
            (battery.config_slot.as_deref() == Some(slot)).then_some(if is_start {
                &battery.start
            } else {
                &battery.stop
            })
        })
    }

    pub(super) fn charge_options(&self, id: &str) -> Option<Vec<String>> {
        match self.charge_support(id)? {
            ThresholdSupport::ConservationSwitch { .. } => Some(vec!["0".into(), "1".into()]),
            ThresholdSupport::Numeric {
                values: ThresholdValues::Discrete(values),
                ..
            } => Some(values.iter().map(u8::to_string).collect()),
            _ => None,
        }
    }

    pub(super) fn charge_range(&self, id: &str) -> Option<(u8, u8)> {
        match self.charge_support(id)? {
            ThresholdSupport::Numeric {
                values: ThresholdValues::Range { min, max },
                ..
            } => Some((*min, *max)),
            _ => None,
        }
    }

    pub(super) fn validate_charge_setting(&self, id: &str, state: &Override) -> anyhow::Result<()> {
        let (Some(support), Override::Custom(value)) = (self.charge_support(id), state) else {
            return Ok(());
        };
        let valid = match support {
            ThresholdSupport::Numeric { .. } | ThresholdSupport::ConservationSwitch { .. } => {
                if let Some((min, max)) = self.charge_range(id) {
                    value.parse::<u8>().is_ok_and(|n| (min..=max).contains(&n))
                } else {
                    self.charge_options(id)
                        .is_some_and(|values| values.contains(value))
                }
            }
            // A stop-only driver can require a paired start value of zero.
            ThresholdSupport::Unsupported(reason) if reason.starts_with("don't care") => {
                value == "0"
            }
            // An inconclusive report must not replace the static config editor's validation.
            _ => true,
        };
        anyhow::ensure!(
            valid,
            "TLP does not report this value as supported for this battery."
        );
        Ok(())
    }

    pub(super) fn request_battery_action(
        &mut self,
        action: BatteryAction,
        battery: String,
        cx: &mut Context<Self>,
    ) {
        if self.can_run_battery_action(action, &battery) {
            self.confirm = Some(Confirm::Battery(action, battery));
            cx.notify();
        }
    }

    pub(super) fn can_run_battery_action(&self, action: BatteryAction, battery: &str) -> bool {
        self.can_apply()
            && (action == BatteryAction::RestoreLimits
                || status_field(&self.model.status, "Power source") == "AC")
            && self.battery.as_ref().is_some_and(|report| {
                report.batteries.iter().any(|entry| {
                    entry.name == battery && entry.action_support(action).is_supported()
                })
            })
    }

    pub(super) fn run_battery_action(
        &mut self,
        action: BatteryAction,
        battery: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.can_run_battery_action(action, &battery) {
            self.message = Some((true, "The battery action is no longer available. Check AC power and reload the battery report.".into()));
            cx.notify();
            return;
        }
        if matches!(
            action,
            BatteryAction::Discharge | BatteryAction::Recalibrate
        ) {
            self.message = Some(match action.terminal_command(&battery) {
                Ok(command) => {
                    cx.write_to_clipboard(ClipboardItem::new_string(command));
                    (false, "Command copied. Paste it into a terminal to see progress and use Ctrl+C to cancel.".into())
                }
                Err(err) => (true, format!("{err:#}")),
            });
            cx.notify();
            return;
        }
        // The probe's reported current thresholds can change after running an action.
        // Invalidate the report without opening a second authentication prompt.
        self.battery = None;
        self.run_live(
            move || action.run(&battery),
            "Battery command completed. No configuration was written; see Diagnostics for output.",
            window,
            cx,
        );
    }
}

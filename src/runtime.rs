//! Native TLP operations. Probes are separate from configuration saving/applying.
use crate::system::{check_command, pkexec};
use anyhow::{Context, Result, ensure};
use std::{
    fs,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    process::{Command, Output},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Support {
    Supported,
    Unsupported(String),
    Unknown(String),
}

impl Support {
    pub fn is_supported(&self) -> bool {
        matches!(self, Self::Supported)
    }

    pub fn reason(&self) -> Option<&str> {
        match self {
            Self::Supported => None,
            Self::Unsupported(reason) | Self::Unknown(reason) => Some(reason),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThresholdValues {
    Range { min: u8, max: u8 },
    Discrete(Vec<u8>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThresholdSupport {
    Numeric {
        values: ThresholdValues,
        current: Option<u8>,
        description: String,
    },
    ConservationSwitch {
        enabled: Option<bool>,
        description: String,
    },
    Unsupported(String),
    Unknown(String),
}

#[derive(Clone, Debug)]
pub struct BatteryCapability {
    /// The exact TLP battery selector reported in the battery status heading.
    pub name: String,
    /// A reported TLP configuration slot, independent of the sysfs name.
    pub config_slot: Option<String>,
    pub start: ThresholdSupport,
    pub stop: ThresholdSupport,
    /// Full charge and restoring limits affect all batteries for this plugin.
    pub shared_limits: bool,
    actions: [Support; 5],
}

impl BatteryCapability {
    pub fn action_support(&self, action: BatteryAction) -> &Support {
        &self.actions[action as usize]
    }
}

#[derive(Clone, Debug)]
pub struct BatterySupport {
    pub status: Support,
    pub version: Option<String>,
    pub plugin: Option<String>,
    pub batteries: Vec<BatteryCapability>,
    pub raw_output: String,
}

impl BatterySupport {
    /// Only call in response to an explicit user request. TLP may require
    /// administrator authorization even for this read-only battery report.
    pub fn probe() -> Self {
        let mut raw_output = String::new();
        let mut version = None;
        let result = (|| -> Result<Self> {
            let stat = executable("tlp-stat")?;
            // Older TLP versions do not implement --version. Still retrieve
            // the read-only diagnostics, but don't enable an unverified action.
            version = tlp_version(&stat).ok();
            let output = c_command(&stat).arg("-b").output()?;
            raw_output = diagnostic(&output);
            let output = if !output.status.success()
                && raw_output.trim() == "Error: missing root privilege."
            {
                let output = pkexec()
                    .arg(&stat)
                    .arg("-b")
                    .output()
                    .context("Could not start pkexec for the battery report")?;
                raw_output = diagnostic(&output);
                check_command(&output, "tlp-stat -b", true)?;
                output
            } else {
                check_command(&output, "tlp-stat -b", false)?;
                output
            };
            let mut report = parse_battery_report(&String::from_utf8_lossy(&output.stdout));
            let verified = (|| -> Result<PathBuf> {
                let stat_version = version
                    .as_deref()
                    .context("Installed tlp-stat does not report a verifiable command version.")?;
                ensure!(
                    report.version.as_deref() == Some(stat_version),
                    "TLP version in the battery report could not be verified."
                );
                matching_tlp(stat_version)
            })();
            if let Err(error) = verified {
                for battery in &mut report.batteries {
                    for status in &mut battery.actions {
                        if status.is_supported() {
                            *status = Support::Unknown(error.to_string());
                        }
                    }
                }
            }
            report.raw_output = std::mem::take(&mut raw_output);
            Ok(report)
        })();
        result.unwrap_or_else(|error| Self {
            status: Support::Unknown(format!("{error:#}")),
            version,
            plugin: None,
            batteries: Vec::new(),
            raw_output,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BatteryAction {
    FullCharge,
    ChargeOnce,
    RestoreLimits,
    Discharge,
    Recalibrate,
}

impl BatteryAction {
    pub const ALL: [Self; 5] = [
        Self::FullCharge,
        Self::ChargeOnce,
        Self::RestoreLimits,
        Self::Discharge,
        Self::Recalibrate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FullCharge => "Full charge",
            Self::ChargeOnce => "Charge once to limit",
            Self::RestoreLimits => "Restore configured limits",
            Self::Discharge => "Discharge battery",
            Self::Recalibrate => "Recalibrate battery",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            Self::FullCharge => {
                "Temporarily lift the battery's charge limits to charge fully. Connect AC power. Configured limits can be restored after charging."
            }
            Self::ChargeOnce => {
                "Temporarily lift the start threshold to charge to the current stop threshold. Keep AC power connected."
            }
            Self::RestoreLimits => {
                "Reapply the charge limits from TLP's saved configuration. This does not save any edits in the app."
            }
            Self::Discharge => {
                "Force a complete discharge while connected to AC power. Keep the charger connected. This can take a long time."
            }
            Self::Recalibrate => {
                "Fully discharge the battery and then charge to 100%. Keep AC power connected; this can take hours and temporarily changes the charge limits."
            }
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Self::FullCharge => "fullcharge",
            Self::ChargeOnce => "chargeonce",
            Self::RestoreLimits => "setcharge",
            Self::Discharge => "discharge",
            Self::Recalibrate => "recalibrate",
        }
    }

    /// Run only after checking the battery's capability in the last probe and
    /// asking the user to confirm. Does not perform a second privileged probe.
    pub fn run(self, battery: &str) -> Result<String> {
        ensure!(
            !self.requires_terminal(),
            "Run this long operation in a terminal so Ctrl+C can safely interrupt it."
        );
        let args = self.args(battery)?;
        let tlp = matching_tlp(&tlp_version(&executable("tlp-stat")?)?)?;
        let output = pkexec()
            .arg(tlp)
            .args(args)
            .output()
            .context("Could not start pkexec for the battery action")?;
        check_command(&output, self.label(), true)?;
        Ok(diagnostic(&output).trim().to_owned())
    }

    fn requires_terminal(self) -> bool {
        matches!(self, Self::Discharge | Self::Recalibrate)
    }

    /// Format, but do not execute, a validated command for a confirmed long
    /// operation. A terminal lets the user see progress and cleanly cancel.
    pub fn terminal_command(self, battery: &str) -> Result<String> {
        ensure!(
            self.requires_terminal(),
            "This action does not require a terminal."
        );
        let [verb, selector] = self.args(battery)?;
        Ok(format!("sudo tlp {verb} {selector}"))
    }

    fn args(self, battery: &str) -> Result<[&str; 2]> {
        ensure!(valid_battery(battery), "Invalid TLP battery selector.");
        Ok([self.verb(), battery])
    }
}

// A numeric discharge argument is a target for the default battery and DEF
// selects it implicitly. Pass only explicit, shell-word-safe selectors.
fn valid_battery(name: &str) -> bool {
    name != "DEF"
        && name.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn executable(name: &str) -> Result<PathBuf> {
    ["/usr/bin", "/usr/sbin"]
        .into_iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|path| {
            fs::metadata(path).is_ok_and(|m| {
                m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o111 != 0
            })
        })
        .with_context(|| format!("Cannot find a trusted {name} in /usr/bin or /usr/sbin."))
}

fn c_command(path: &Path) -> Command {
    let mut command = Command::new(path);
    command
        .env("LC_ALL", "C")
        .env_remove("DBUS_SYSTEM_BUS_ADDRESS");
    command
}

fn diagnostic(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if stdout.is_empty() || stdout.ends_with('\n') || stderr.is_empty() {
        format!("{stdout}{stderr}")
    } else {
        format!("{stdout}\n{stderr}")
    }
}

fn compatible_version(version: &str) -> bool {
    version_minor(version).is_some()
}

fn version_minor(version: &str) -> Option<u8> {
    if version == "1.12.0-alpha.0" {
        return Some(12);
    }
    let (minor, patch) = version.strip_prefix("1.")?.split_once('.')?;
    let minor = (minor.bytes().all(|b| b.is_ascii_digit()))
        .then(|| minor.parse::<u8>().ok())
        .flatten()
        .filter(|n| (3..=11).contains(n))?;
    (!patch.is_empty() && patch.bytes().all(|b| b.is_ascii_digit())).then_some(minor)
}

fn tlp_version(binary: &Path) -> Result<String> {
    let output = c_command(binary).arg("--version").output()?;
    check_command(&output, "TLP version check", false)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let version = stdout.trim().strip_prefix("TLP version ").unwrap_or("");
    ensure!(
        compatible_version(version),
        "Unrecognized or incompatible TLP version: {}",
        stdout.trim()
    );
    Ok(version.to_owned())
}

fn matching_tlp(stat_version: &str) -> Result<PathBuf> {
    let tlp = executable("tlp")?;
    let version = tlp_version(&tlp)?;
    ensure!(
        version == stat_version,
        "Installed tlp ({version}) and tlp-stat ({stat_version}) versions do not match."
    );
    Ok(tlp)
}

#[derive(Default)]
struct BatteryReading<'a> {
    name: &'a str,
    start: Option<&'a str>,
    stop: Option<&'a str>,
    discharge: Option<&'a str>,
}

fn record_reading<'a>(line: &'a str, reading: &mut BatteryReading<'a>) {
    let Some((path, value)) = line.split_once('=') else {
        return;
    };
    let path = path.trim();
    if !path.starts_with("/sys/") {
        return;
    }
    let Some((_, field)) = path.rsplit_once('/') else {
        return;
    };
    let value = Some(value.trim());
    match field {
        "charge_control_start_threshold" | "charge_start_threshold" | "start_charge_thresh" => {
            reading.start = value;
        }
        "charge_control_end_threshold"
        | "charge_stop_threshold"
        | "stop_charge_thresh"
        | "charge_types"
        | "conservation_mode"
        | "battery_life_extender"
        | "battery_care_limiter" => {
            reading.stop = value;
        }
        "charge_control_thresholds" => {
            if let Some((start, stop)) = value.and_then(|v| v.split_once(' ')) {
                reading.start = Some(start);
                reading.stop = stop.split_whitespace().next();
            }
        }
        "charge_behaviour" | "force_discharge" => reading.discharge = value,
        _ => {}
    }
}

fn feature_reason(features: Option<&str>, inactive: &[&str]) -> Option<Support> {
    let Some(features) = features else {
        return Some(Support::Unknown(
            "TLP did not report battery-care features.".into(),
        ));
    };
    if features.starts_with("none available") {
        let reason = if !inactive.is_empty() {
            inactive.join("; ")
        } else {
            features.to_owned()
        };
        return Some(Support::Unsupported(format!(
            "TLP reports no battery care: {reason}"
        )));
    }
    if !features.split(',').any(|f| {
        matches!(
            f.trim(),
            "charge threshold" | "charge thresholds" | "chargeonce" | "discharge" | "recalibrate"
        )
    }) {
        return Some(Support::Unknown(format!(
            "Unrecognized TLP battery-care features: {features}"
        )));
    }
    None
}

pub(crate) fn parse_battery_report(raw: &str) -> BatterySupport {
    let mut version = None;
    let mut plugin = None;
    let mut features = None;
    let mut inactive = Vec::new();
    let mut ranges = Vec::new();
    let mut readings: Vec<BatteryReading<'_>> = Vec::new();
    let mut shared = BatteryReading::default();
    let mut no_batteries = false;
    let mut care = false;
    let mut battery_section = false;
    for line in raw.lines().map(str::trim) {
        if let Some(header) = line.strip_prefix("--- TLP ") {
            version = header
                .split_whitespace()
                .next()
                .filter(|v| compatible_version(v));
        } else if let Some(section) = line.strip_prefix("+++ ") {
            care = section == "Battery Care";
            battery_section = false;
            if let Some(id) = section
                .strip_prefix("Battery Status: ")
                .or_else(|| section.strip_prefix("ThinkPad Battery Status: "))
                .and_then(|id| id.split_whitespace().next())
                .filter(|id| valid_battery(id))
            {
                readings.push(BatteryReading {
                    name: id,
                    ..BatteryReading::default()
                });
                battery_section = true;
            }
        } else if line == "No batteries detected." {
            no_batteries = true;
        } else if care {
            if let Some(value) = line.strip_prefix("Plugin: ") {
                plugin = Some(value);
            } else if let Some(value) = line.strip_prefix("Supported features: ") {
                features = Some(value);
            } else if let Some((key, value)) =
                line.strip_prefix("* ").and_then(|v| v.split_once(':'))
            {
                if key.starts_with("START_CHARGE_THRESH_") || key.starts_with("STOP_CHARGE_THRESH_")
                {
                    ranges.push((key, value.trim()));
                }
            } else if line.starts_with("* ") && line.contains("= inactive (") {
                inactive.push(line.trim_start_matches("* "));
            } else {
                record_reading(line, &mut shared);
            }
        } else if battery_section && let Some(reading) = readings.last_mut() {
            record_reading(line, reading);
        }
    }

    let blocked = if version.is_none() {
        Some(Support::Unknown(
            "Could not identify a compatible TLP battery report.".into(),
        ))
    } else {
        feature_reason(features, &inactive)
    };
    let status = if no_batteries && readings.is_empty() {
        Support::Unsupported("TLP did not detect any batteries.".into())
    } else if let Some(blocked) = &blocked {
        blocked.clone()
    } else if readings.is_empty() {
        Support::Unknown("TLP did not report a usable battery selector.".into())
    } else {
        Support::Supported
    };
    let has =
        |target: &str| features.is_some_and(|list| list.split(',').any(|f| f.trim() == target));
    let batteries = readings
        .into_iter()
        .map(|reading| battery_capability(reading, plugin, &shared, &ranges, blocked.as_ref(), has))
        .collect();
    BatterySupport {
        status,
        version: version.map(str::to_owned),
        plugin: plugin.map(str::to_owned),
        batteries,
        raw_output: raw.to_owned(),
    }
}

fn battery_capability(
    reading: BatteryReading<'_>,
    plugin: Option<&str>,
    shared: &BatteryReading<'_>,
    ranges: &[(&str, &str)],
    blocked: Option<&Support>,
    has: impl Fn(&str) -> bool,
) -> BatteryCapability {
    // Only map aliases and shared configuration where defined by the upstream
    // plugin. In particular, a shared switch affects all attached batteries.
    let config = match (plugin, reading.name) {
        (Some("asus"), id) if id != "BAT1" => "BAT0",
        (
            Some(
                "system76" | "macbook" | "huawei" | "wilco-ec" | "lenovo-legacy" | "sony"
                | "samsung" | "lg",
            ),
            _,
        ) => "BAT0",
        _ => reading.name,
    };
    let shared_limits = matches!(
        plugin,
        Some("lenovo-legacy" | "sony" | "samsung" | "huawei" | "wilco-ec")
    );
    let (start_reading, stop_reading) = if shared_limits {
        (shared.start, shared.stop)
    } else {
        (reading.start, reading.stop)
    };
    let range = |prefix| {
        ranges.iter().find_map(|(key, value)| {
            let selectors = key.strip_prefix(prefix)?;
            (selectors == config || selectors == "BAT0/1" && matches!(config, "BAT0" | "BAT1"))
                .then_some(*value)
        })
    };
    let threshold = |reported, desc, current| match blocked {
        Some(Support::Unsupported(reason)) => ThresholdSupport::Unsupported(reason.clone()),
        Some(Support::Unknown(reason)) => ThresholdSupport::Unknown(reason.clone()),
        _ => threshold_support(reported, desc, current),
    };
    let start_range = range("START_CHARGE_THRESH_");
    let stop_range = range("STOP_CHARGE_THRESH_");
    let config_slot = (blocked.is_none()
        && matches!(config, "BAT0" | "BAT1")
        && (start_range.is_some() || stop_range.is_some()))
    .then(|| config.to_owned());
    let start = threshold(has("charge thresholds"), start_range, start_reading);
    let stop = threshold(
        has("charge threshold") || has("charge thresholds"),
        stop_range,
        stop_reading,
    );
    let thresholds = match &stop {
        ThresholdSupport::Numeric {
            current: Some(_), ..
        }
        | ThresholdSupport::ConservationSwitch {
            enabled: Some(_), ..
        } => Support::Supported,
        ThresholdSupport::Unsupported(reason) => Support::Unsupported(reason.clone()),
        ThresholdSupport::Unknown(reason) => Support::Unknown(reason.clone()),
        _ => Support::Unknown("TLP did not report a readable stop limit for this battery.".into()),
    };
    let discharge_confirmed = reading.discharge.is_some_and(|state| {
        matches!(state, "0" | "1")
            || state
                .split_whitespace()
                .any(|s| matches!(s, "force-discharge" | "[force-discharge]"))
    });
    let actions = BatteryAction::ALL.map(|action| {
        if let Some(blocked) = blocked {
            return blocked.clone();
        }
        let (feature, per_battery) = match action {
            BatteryAction::FullCharge | BatteryAction::RestoreLimits => return thresholds.clone(),
            BatteryAction::ChargeOnce => (
                "chargeonce",
                thresholds.is_supported() && reading.start.and_then(percent).is_some(),
            ),
            BatteryAction::Discharge => ("discharge", discharge_confirmed),
            BatteryAction::Recalibrate => (
                "recalibrate",
                discharge_confirmed && thresholds.is_supported(),
            ),
        };
        if !has(feature) {
            Support::Unsupported(format!("TLP does not advertise {feature} for this driver."))
        } else if !per_battery {
            Support::Unknown(format!(
                "TLP did not confirm {feature} controls for {}.",
                reading.name
            ))
        } else {
            Support::Supported
        }
    });
    BatteryCapability {
        name: reading.name.to_owned(),
        config_slot,
        start,
        stop,
        shared_limits,
        actions,
    }
}

fn percent(value: &str) -> Option<u8> {
    value
        .trim_end_matches("[%]")
        .trim()
        .parse()
        .ok()
        .filter(|n| *n <= 100)
}

fn threshold_support(
    reported: bool,
    description: Option<&str>,
    current: Option<&str>,
) -> ThresholdSupport {
    let Some(description) = description else {
        return if reported {
            ThresholdSupport::Unknown("TLP did not report the value range for this battery.".into())
        } else {
            ThresholdSupport::Unsupported("TLP does not advertise this threshold.".into())
        };
    };
    if !reported {
        return ThresholdSupport::Unknown(
            "TLP did not confirm that this threshold can be set.".into(),
        );
    }
    if description.starts_with("don't care") {
        return ThresholdSupport::Unsupported(description.to_owned());
    }
    let Some(current) = current else {
        return ThresholdSupport::Unknown("TLP did not show a control for this battery.".into());
    };
    let format = description.split(" -- ").next().unwrap_or(description);
    let number = |part: &str| percent(part.split('(').next().unwrap_or(part));
    let values = if format.contains("..") {
        let numbers: Option<Vec<_>> = format.split("..").map(number).collect();
        numbers
            .filter(|n| n.windows(2).all(|w| w[0] < w[1]))
            .map(|n| ThresholdValues::Range {
                min: n[0],
                max: n[n.len() - 1],
            })
    } else {
        format
            .split([',', '/'])
            .map(number)
            .collect::<Option<Vec<_>>>()
            .map(ThresholdValues::Discrete)
    };
    if matches!(
        &values,
        Some(ThresholdValues::Range { min: 0, max: 1 }) | Some(ThresholdValues::Discrete(_))
    ) && format.contains("0(off")
        && format.contains("1(on")
    {
        let enabled = if current
            .split_whitespace()
            .any(|s| matches!(s, "[Long_Life]" | "(on)"))
        {
            Some(true)
        } else if current
            .split_whitespace()
            .any(|s| matches!(s, "[Standard]" | "(off)"))
        {
            Some(false)
        } else {
            match current {
                "0" | "0 (100%)" => Some(false),
                "1" | "1 (80%)" => Some(true),
                _ => None,
            }
        };
        return ThresholdSupport::ConservationSwitch {
            enabled,
            description: description.to_owned(),
        };
    }
    match values {
        Some(values) => ThresholdSupport::Numeric {
            values,
            current: if current == "0 (100) [%]" {
                Some(100)
            } else {
                percent(current)
            },
            description: description.to_owned(),
        },
        None => {
            ThresholdSupport::Unknown(format!("Unrecognized TLP threshold values: {description}"))
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveProfile {
    Performance,
    Balanced,
    PowerSaver,
}

impl LiveProfile {
    pub const ALL: [Self; 3] = [Self::Performance, Self::Balanced, Self::PowerSaver];

    pub fn label(self) -> &'static str {
        match self {
            Self::Performance => "Performance",
            Self::Balanced => "Balanced",
            Self::PowerSaver => "Power Saver",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Performance => "performance",
            Self::Balanced => "balanced",
            Self::PowerSaver => "power-saver",
        }
    }

    pub fn apply(self) -> Result<String> {
        let ctl = executable("tlpctl")
            .context("Install the TLP Profiles Daemon and tlpctl to switch live profiles.")?;
        let (owner, _) = profile_backend(&ctl)?;
        ensure!(
            owner == profile_owner()?,
            "The power profiles service changed during verification. Try again."
        );
        // `tlpctl set` prints nothing on success. Never fall back to pkexec or
        // another provider; tlp-pd decides whether the caller can switch.
        let output = c_command(&ctl).args(["set", self.name()]).output()?;
        check_command(&output, "tlpctl set", false)?;
        Ok(diagnostic(&output).trim().to_owned())
    }
}

fn profile_owner() -> Result<String> {
    // Query the bus itself so probing does not start an inactive provider.
    let bus = executable("gdbus").context("Cannot verify an existing tlp-pd without gdbus.")?;
    let output = c_command(&bus)
        .args([
            "call",
            "--system",
            "--dest",
            "org.freedesktop.DBus",
            "--object-path",
            "/org/freedesktop/DBus",
            "--method",
            "org.freedesktop.DBus.GetNameOwner",
            "org.freedesktop.UPower.PowerProfiles",
        ])
        .output()?;
    check_command(&output, "Power profiles service check", false)
        .context("No running power profiles provider could be verified. Start tlp-pd first.")?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let owner = stdout
        .trim()
        .strip_prefix("(':")
        .and_then(|v| v.strip_suffix("',)"));
    match owner {
        Some(owner)
            if !owner.is_empty() && owner.bytes().all(|b| b.is_ascii_digit() || b == b'.') =>
        {
            Ok(owner.to_owned())
        }
        _ => anyhow::bail!("Could not identify the running power profiles provider."),
    }
}

fn profile_backend(ctl: &Path) -> Result<(String, LiveProfile)> {
    let owner = profile_owner()?;
    let versions = c_command(ctl).arg("version").output()?;
    check_command(&versions, "tlpctl version", false)
        .context("The running power profiles provider could not be verified as tlp-pd.")?;
    ensure!(
        valid_profile_backend(&String::from_utf8_lossy(&versions.stdout)),
        "Live profiles require compatible upstream tlpctl and a running tlp-pd, not another power profiles provider."
    );
    let current = c_command(ctl).arg("get").output()?;
    check_command(&current, "tlpctl get", false)?;
    let name = String::from_utf8_lossy(&current.stdout);
    let current = LiveProfile::ALL
        .into_iter()
        .find(|p| p.name() == name.trim())
        .context("TLP returned an unrecognized active power profile.")?;
    ensure!(
        owner == profile_owner()?,
        "The power profiles service changed during verification. Try again."
    );
    Ok((owner, current))
}

fn valid_profile_backend(output: &str) -> bool {
    let mut lines = output.trim().lines();
    let client = lines.next().and_then(|l| l.strip_prefix("Client: "));
    let daemon = lines.next().and_then(|l| l.strip_prefix("Daemon: tlp-pd "));
    let supports_daemon = |version| version_minor(version).is_some_and(|minor| minor >= 9);
    client.is_some_and(supports_daemon)
        && daemon.is_some_and(supports_daemon)
        && lines.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    const THINKPAD: &str = "\
--- TLP 1.11.0 --------------------------------------------

+++ Battery Care
Plugin: thinkpad
Supported features: charge thresholds, chargeonce, discharge, recalibrate
Driver usage:
* natacpi (thinkpad_acpi) = active (charge thresholds, force-discharge)
Parameter value ranges:
* START_CHARGE_THRESH_BAT0/1:  0(off)..96(default)..99
* STOP_CHARGE_THRESH_BAT0/1:   1..100(default)

+++ ThinkPad Battery Status: BAT0 (Main / Internal)
/sys/class/power_supply/BAT0/charge_control_start_threshold =  75 [%]
/sys/class/power_supply/BAT0/charge_control_end_threshold   =  80 [%]
/sys/class/power_supply/BAT0/charge_behaviour                = [auto] inhibit-charge force-discharge

+++ ThinkPad Battery Status: BAT1 (Removable)
/sys/class/power_supply/BAT1/charge_control_start_threshold = (not available) [%]
/sys/class/power_supply/BAT1/charge_control_end_threshold   = (not available) [%]
/sys/class/power_supply/BAT1/charge_behaviour                = (not available)
";

    #[test]
    fn parses_ranges_and_requires_per_battery_evidence_for_actions() {
        let report = parse_battery_report(THINKPAD);
        assert_eq!(report.version.as_deref(), Some("1.11.0"));
        assert_eq!(report.plugin.as_deref(), Some("thinkpad"));
        assert_eq!(report.raw_output, THINKPAD);
        assert!(report.status.is_supported());
        let [first, second] = report.batteries.as_slice() else {
            panic!("expected two batteries")
        };
        assert_eq!(first.name, "BAT0");
        assert_eq!(first.config_slot.as_deref(), Some("BAT0"));
        assert_eq!(second.config_slot.as_deref(), Some("BAT1"));
        assert!(matches!(
            first.start,
            ThresholdSupport::Numeric {
                values: ThresholdValues::Range { min: 0, max: 99 },
                current: Some(75),
                ..
            }
        ));
        for action in BatteryAction::ALL {
            assert!(first.action_support(action).is_supported());
            assert!(matches!(second.action_support(action), Support::Unknown(_)));
        }
    }

    #[test]
    fn parses_switches_and_shared_config_without_guessing_actions() {
        let report = parse_battery_report(
            "\
--- TLP 1.12.0-alpha.0 --------------------------------------------
+++ Battery Care
Plugin: samsung
Supported features: charge threshold
Parameter value range:
* STOP_CHARGE_THRESH_BAT0: 0(off), 1(on) -- battery life extender
/sys/devices/platform/samsung/battery_life_extender = 1 (80%)
+++ Battery Status: BAT1
/sys/class/power_supply/BAT1/status = Not charging
",
        );
        let battery = &report.batteries[0];
        assert_eq!(battery.name, "BAT1");
        assert_eq!(battery.config_slot.as_deref(), Some("BAT0"));
        assert!(battery.shared_limits);
        assert!(matches!(
            battery.stop,
            ThresholdSupport::ConservationSwitch {
                enabled: Some(true),
                ..
            }
        ));
        assert!(matches!(battery.start, ThresholdSupport::Unsupported(_)));
        assert!(
            battery
                .action_support(BatteryAction::RestoreLimits)
                .is_supported()
        );
        assert!(matches!(
            battery.action_support(BatteryAction::ChargeOnce),
            Support::Unsupported(_)
        ));
    }

    #[test]
    fn preserves_explicit_unsupported_and_unknown_reasons() {
        let generic = parse_battery_report(
            "\
--- TLP 1.11.0 --------------------------------------------
+++ Battery Care
Plugin: generic
Supported features: none available (there is no compatible kernel driver for this system)
+++ Battery Status: BAT0
",
        );
        assert!(generic.status.reason().unwrap().contains("kernel driver"));
        assert!(matches!(
            generic.batteries[0].stop,
            ThresholdSupport::Unsupported(_)
        ));
        assert_eq!(generic.batteries[0].config_slot, None);

        let empty = parse_battery_report(
            "--- TLP 1.11.0 ---\n+++ Battery Status\nNo batteries detected.\n",
        );
        assert!(matches!(empty.status, Support::Unsupported(_)));
        assert!(empty.batteries.is_empty());

        let older = parse_battery_report(
            &THINKPAD
                .replace("1.11.0", "1.8.0")
                .replace(", chargeonce, discharge, recalibrate", ""),
        );
        let battery = &older.batteries[0];
        assert!(
            battery
                .action_support(BatteryAction::FullCharge)
                .is_supported()
        );
        assert!(
            !battery
                .action_support(BatteryAction::Recalibrate)
                .is_supported()
        );

        let unexpected = parse_battery_report(&THINKPAD.replace("1.11.0", "1.12.0-beta.1"));
        assert!(matches!(unexpected.status, Support::Unknown(_)));
        assert_eq!(unexpected.batteries[0].config_slot, None);
        assert!(unexpected.batteries.iter().all(|b| {
            BatteryAction::ALL
                .iter()
                .all(|a| !b.action_support(*a).is_supported())
        }));
    }

    #[test]
    fn parses_discrete_values_and_nondefault_asus_slot() {
        let report = parse_battery_report(
            "\
--- TLP 1.11.0 ---
+++ Battery Care
Plugin: asus
Supported features: charge threshold
Parameter value range:
* STOP_CHARGE_THRESH_BAT0/1: 1..100(default)
+++ Battery Status: BATC
/sys/class/power_supply/BATC/charge_control_end_threshold = 80 [%]
",
        );
        assert_eq!(report.batteries[0].config_slot.as_deref(), Some("BAT0"));
        let macbook = parse_battery_report(
            "\
--- TLP 1.11.0 ---
+++ Battery Care
Plugin: macbook
Supported features: charge thresholds
Parameter value ranges:
* START_CHARGE_THRESH_BAT0:  don't care (firmware enforces 75, 100)
* STOP_CHARGE_THRESH_BAT0:   80, 100(default)
+++ Battery Status: macsmc-battery
/sys/class/power_supply/macsmc-battery/charge_control_start_threshold = 75 [%]
/sys/class/power_supply/macsmc-battery/charge_control_end_threshold   = 80 [%]
",
        );
        assert!(macbook.status.is_supported());
        let bat = &macbook.batteries[0];
        assert_eq!(bat.name, "macsmc-battery");
        assert_eq!(bat.config_slot.as_deref(), Some("BAT0"));
        assert!(matches!(bat.start, ThresholdSupport::Unsupported(_)));
        assert!(matches!(
            &bat.stop,
            ThresholdSupport::Numeric {
                values: ThresholdValues::Discrete(values),
                current: Some(80),
                ..
            } if values == &[80, 100]
        ));
        assert!(bat.action_support(BatteryAction::FullCharge).is_supported());
        let result = threshold_support(true, Some("60/80/100(default)"), Some("80 [%]"));
        assert!(matches!(result, ThresholdSupport::Numeric {
            values: ThresholdValues::Discrete(values), current: Some(80), ..
        } if values == [60, 80, 100]));
    }

    #[test]
    fn commands_use_fixed_verbs_and_explicit_selectors() {
        let verbs = BatteryAction::ALL.map(|a| a.args("BAT1").unwrap()[0]);
        assert_eq!(
            verbs,
            [
                "fullcharge",
                "chargeonce",
                "setcharge",
                "discharge",
                "recalibrate"
            ]
        );
        assert_eq!(
            BatteryAction::FullCharge.args("macsmc-battery").unwrap(),
            ["fullcharge", "macsmc-battery"]
        );
        for invalid in [
            "",
            "DEF",
            "0",
            "-bat",
            "--version",
            "BAT1;id",
            "BAT1 BAT0",
            "BAT/1",
        ] {
            assert!(BatteryAction::FullCharge.args(invalid).is_err());
            assert!(BatteryAction::Discharge.terminal_command(invalid).is_err());
        }
        assert!(BatteryAction::Recalibrate.run("BAT0").is_err()); // must not spawn pkexec
        assert_eq!(
            BatteryAction::Discharge.terminal_command("BAT0").unwrap(),
            "sudo tlp discharge BAT0"
        );
        assert_eq!(
            BatteryAction::Recalibrate.terminal_command("BAT1").unwrap(),
            "sudo tlp recalibrate BAT1"
        );
        assert!(BatteryAction::ChargeOnce.terminal_command("BAT0").is_err());
    }

    #[test]
    fn profiles_only_accept_a_verified_tlp_daemon_version() {
        assert!(valid_profile_backend(
            "Client: 1.11.0\nDaemon: tlp-pd 1.11.0\n"
        ));
        assert!(valid_profile_backend(
            "Client: 1.12.0-alpha.0\nDaemon: tlp-pd 1.12.0-alpha.0\n"
        ));
        assert!(!valid_profile_backend("Client: 1.11.0\nDaemon: 0.30\n"));
        assert!(!valid_profile_backend(
            "Client: 1.11.0\nDaemon: tlp-pd 1.8.0\n"
        ));
        assert!(!valid_profile_backend(
            "Client: 1.11.0\nDaemon: other tlp-pd 1.11.0\n"
        ));
        assert_eq!(
            LiveProfile::ALL.map(LiveProfile::name),
            ["performance", "balanced", "power-saver"]
        );
    }
}

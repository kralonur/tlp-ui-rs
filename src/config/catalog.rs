//! Editor metadata for TLP's public configuration interface. Values actually in
//! effect (including defaults and drop-ins) come from the local TLP installation.

use super::{Category, Group, Override, Setting, Source};

type Editor = (&'static str, &'static str);
const SWITCH: Editor = ("bselect", "0,1");
const ON_OFF: Editor = ("bselect", "off,on");
const YES_NO: Editor = ("bselect", "N,Y");
const AUTOSUSPEND: Editor = ("bselect", "on,auto");
const TEXT: Editor = ("entry", "");
const USB_IDS: Editor = ("usblist", "");
const PCI_IDS: Editor = ("pcilist", "");
const RADIOS: Editor = ("check", "bluetooth,wifi,wwan,nfc");
const RDW_RADIOS: Editor = ("check", "bluetooth,wifi,wwan");
const WHOLE: Editor = ("numeric", "");
const PROFILES: Editor = choice("PRF,BAL,SAV,AC,BAT");
const NO_SAVER: u32 = u32::MAX;

const fn choice(values: &'static str) -> Editor {
    ("select", values)
}

const fn number(range: &'static str) -> Editor {
    ("numeric", range)
}

struct Rule {
    key: &'static str,
    editor: Editor,
    help: &'static str,
    first: u32,
    last: u32,
    group: &'static str,
    saver_since: Option<u32>,
    tail: &'static str,
}

impl Rule {
    const fn during(mut self, first: u32, last: u32) -> Self {
        self.first = first;
        self.last = last;
        self
    }

    const fn in_group(mut self, group: &'static str) -> Self {
        self.group = group;
        self
    }

    const fn with_tail(mut self, tail: &'static str) -> Self {
        self.tail = tail;
        self
    }
}

const fn field(key: &'static str, editor: Editor, help: &'static str) -> Rule {
    Rule {
        key,
        editor,
        help,
        first: 3,
        last: 12,
        group: key,
        saver_since: None,
        tail: "",
    }
}

const fn profiles(key: &'static str, saver_since: u32, editor: Editor, help: &'static str) -> Rule {
    Rule {
        saver_since: Some(saver_since),
        ..field(key, editor, help)
    }
}

// Ranges name TLP minor releases. Profile-qualified keys use AC/BAT through
// 1.10 and PRF/BAL from 1.11, with SAV added at the release specified per rule.
#[rustfmt::skip]
const SECTIONS: &[(&str, &[Rule])] = &[
    ("Power & profiles", &[
        field("TLP_ENABLE", SWITCH, "Turn TLP's management on or off without removing your settings."),
        field("TLP_AUTO_SWITCH", choice("0,1,2"), "Use 0 to keep a fixed profile, 1 to switch on a power-source change, or 2 to preserve manual profile selections when appropriate.").during(9, 12),
        field("TLP_PROFILE_AC", PROFILES, "Choose which profile normally takes over on external power.").during(10, 12).in_group("TLP_PROFILE"),
        field("TLP_PROFILE_BAT", PROFILES, "Choose which profile normally takes over when running on the battery.").during(10, 12).in_group("TLP_PROFILE"),
        field("TLP_PROFILE_DEFAULT", PROFILES, "Choose a profile for manual switching mode or when the power source cannot be identified.").during(10, 12).in_group("TLP_PROFILE"),
        field("TLP_DEFAULT_MODE", choice("AC,BAT"), "Choose how to run when the machine has no detectable power source.").during(3, 8),
        field("TLP_DEFAULT_MODE", PROFILES, "Choose the fallback profile. This is also the profile used when you lock TLP to one mode.").during(9, 9),
        field("TLP_PERSISTENT_DEFAULT", SWITCH, "Always use the chosen default mode instead of reacting to the charger.").during(3, 9),
        field("TLP_PERSISTENT_DEFAULT", SWITCH, "Legacy profile lock. For new setups, turn off automatic switching and select a fallback profile instead.").during(10, 12),
        field("TLP_PS_IGNORE", choice("AC,BAT"), "Ignore one power-supply class when deciding whether the laptop is on battery power.").during(3, 3),
        field("TLP_PS_IGNORE", ("check", "AC,BAT,USB"), "Ignore specific power supplies when deciding which profile to use.").during(4, 12),
        profiles("PLATFORM_PROFILE", 9, choice("performance,balanced,low-power,quiet,cool,balanced-performance"), "Ask the firmware for a performance, cooling, or energy-saving preset. Available presets depend on your laptop.").during(4, 10),
        profiles("PLATFORM_PROFILE", 11, TEXT, "Enter firmware presets in priority order, separated by spaces. TLP uses the first one your laptop supports.").during(11, 12),
        profiles("MEM_SLEEP", 11, choice("s2idle,deep"), "Choose the kernel's suspend variant. Check which variants your machine supports before changing this.").during(6, 12),
        field("TLP_DISABLE_DEFAULTS", SWITCH, "Keep only essential TLP defaults and the parameters you explicitly configure.").during(9, 12),
        field("TLP_WARN_LEVEL", choice("0,1,2,3"), "Choose where configuration warnings go: nowhere (0), system log (1), terminal (2), or both (3).").during(4, 12),
        field("TLP_MSG_COLORS", TEXT, "Set four space-separated ANSI color codes, in the order error, warning, notice, success.").during(7, 12),
    ]),
    ("Audio", &[
        profiles("SOUND_POWER_SAVE", 11, WHOLE, "Suspend an idle sound codec after this many seconds. Zero leaves codec power saving off."),
        field("SOUND_POWER_SAVE_CONTROLLER", YES_NO, "Allow the HDA controller to power down as well when codec power saving is active."),
    ]),
    ("Storage", &[
        field("DISK_DEVICES", ("disklist", ""), "List drives in the order used by the per-drive controls below. Run tlp diskid to find stable names."),
        profiles("DISK_APM_LEVEL", 11, ("disklistview", "1-255"), "Set ATA power management for each drive. Smaller values favor saving power; 255 asks the drive to disable APM."),
        field("DISK_APM_CLASS_DENYLIST", ("check", "ata,sata,ieee1394,usb"), "Skip these drive classes when setting APM. Forcing APM on external USB or FireWire disks may cause errors or data loss.").during(4, 12),
        profiles("DISK_SPINDOWN_TIMEOUT", 11, ("disklistview", "0-251"), "Set each drive's ATA standby timer. Zero disables it; 1–240 count five-second steps; 241–251 count 30-minute steps."),
        field("DISK_IOSCHED", ("disklistview", "none,mq-deadline,kyber,bfq,deadline,cfq,noop"), "Choose an I/O scheduler per drive. Use keep to leave the kernel's selection unchanged."),
        profiles("DISK_IDLE_SECS", NO_SAVER, WHOLE, "Set the laptop-mode writeback delay in seconds; zero turns it off. This setting has no effect on Linux 7.0 and later."),
        profiles("MAX_LOST_WORK_SECS", 11, WHOLE, "Set the kernel's dirty-page writeback interval in seconds. Longer delays can leave more unwritten data after a power loss."),
        profiles("SATA_LINKPWR", 11, ("multiselect", "max_performance,medium_power,med_power_with_dipm,min_power"), "Enter SATA link policies in preference order. TLP tries each until the driver accepts one."),
        field("SATA_LINKPWR_BLACKLIST", TEXT, "List SATA host names such as host0 that should keep their existing link policy.").during(3, 3),
        field("SATA_LINKPWR_DENYLIST", TEXT, "List SATA host names such as host0 that should keep their existing link policy.").during(4, 12),
        profiles("AHCI_RUNTIME_PM", 11, AUTOSUSPEND, "Choose auto to let unused AHCI disks suspend, or on to keep them awake."),
        field("AHCI_RUNTIME_PM_TIMEOUT", number("0-2147483"), "Set the idle timeout before AHCI disk runtime suspend, in seconds."),
        profiles("BAY_POWEROFF", NO_SAVER, SWITCH, "Cut power to a removable optical-drive bay on laptops that support it."),
        field("BAY_DEVICE", TEXT, "Name the optical drive to power off, such as sr0."),
    ]),
    ("Graphics", &[
        // 1.10 lists these in defaults.conf and the changelog, not in tlp.conf.
        profiles("INTEL_GPU_POWER_PROFILE", 10, choice("base,power_saving"), "Choose an Intel GPU preset. Requires the xe driver.").during(10, 11),
        profiles("INTEL_GPU_POWER_PROFILE", 11, choice("base,power_saving"), "Choose an Intel GPU preset. The audited preview supports both i915 and xe when the driver exposes this control.").during(12, 12),
        profiles("INTEL_GPU_MIN_FREQ", 10, WHOLE, "Set the Intel graphics frequency floor in MHz. Use tlp-stat -g to check hardware limits."),
        profiles("INTEL_GPU_MAX_FREQ", 10, WHOLE, "Set the Intel graphics frequency ceiling in MHz. Use tlp-stat -g to check hardware limits."),
        profiles("INTEL_GPU_BOOST_FREQ", 10, WHOLE, "Set the Intel graphics boost target in MHz on drivers that expose a boost control."),
        profiles("AMDGPU_ABM_LEVEL", 9, number("0-4"), "Choose how much AMD's adaptive backlight may dim the display. Zero disables dimming; higher levels trade image fidelity for power savings.").during(7, 12),
        profiles("RADEON_DPM_PERF_LEVEL", 10, choice("auto,high,low"), "Let the AMD driver select a graphics performance level, or force it high or low."),
        profiles("RADEON_DPM_STATE", 10, choice("battery,performance"), "Choose between battery and performance states on older Radeon drivers. Deprecated in TLP 1.10.").during(3, 10),
        profiles("RADEON_POWER_PROFILE", NO_SAVER, choice("default,auto,low,mid,high"), "Choose the clock policy for cards using the older Radeon profile interface. Deprecated in TLP 1.8.").during(3, 8),
    ]),
    ("Network", &[
        profiles("WIFI_PWR", 11, ON_OFF, "Allow the wireless driver to save power while connected. Turn it off if it makes your connection unreliable."),
        field("WOL_DISABLE", YES_NO, "Block network adapters from waking the computer via Wake-on-LAN."),
    ]),
    ("PCIe", &[
        profiles("PCIE_ASPM", 10, choice("default,performance,powersave,powersupersave"), "Choose how aggressively idle PCIe links save power. Default leaves the platform policy in charge."),
        profiles("RUNTIME_PM", 11, AUTOSUSPEND, "Choose auto to let idle PCI devices sleep, or on to keep them awake."),
        field("RUNTIME_PM_BLACKLIST", PCI_IDS, "Keep runtime power management unchanged for these PCI addresses.").during(3, 3),
        field("RUNTIME_PM_DENYLIST", PCI_IDS, "Keep runtime power management unchanged for these PCI addresses.").during(4, 12),
        field("RUNTIME_PM_DRIVER_BLACKLIST", TEXT, "Leave PCI devices using these space-separated driver names alone.").during(3, 3),
        field("RUNTIME_PM_DRIVER_DENYLIST", TEXT, "Leave PCI devices using these space-separated driver names alone.").during(4, 12),
        field("RUNTIME_PM_ENABLE", PCI_IDS, "Allow runtime suspend for these PCI devices regardless of the profile setting.").during(4, 12),
        field("RUNTIME_PM_DISABLE", PCI_IDS, "Keep these PCI devices awake regardless of the profile setting.").during(4, 12),
    ]),
    ("Processor", &[
        profiles("CPU_DRIVER_OPMODE", 9, choice("active,passive,guided"), "Select the CPU frequency driver's operating mode. Guided mode requires a compatible AMD driver.").during(6, 12),
        profiles("CPU_SCALING_GOVERNOR", 9, choice("performance,powersave,schedutil,ondemand,conservative,userspace"), "Choose the algorithm that controls CPU frequency. The available algorithms depend on the active driver."),
        profiles("CPU_SCALING_MIN_FREQ", 9, WHOLE, "Set the CPU governor's lower frequency limit in kHz. Check available limits with tlp-stat -p."),
        profiles("CPU_SCALING_MAX_FREQ", 9, WHOLE, "Set the CPU governor's upper frequency limit in kHz. Check available limits with tlp-stat -p."),
        profiles("CPU_ENERGY_PERF_POLICY", 9, choice("performance,balance_performance,default,balance_power,power"), "Tell a supported CPU how to weigh responsiveness against battery life. On supported drivers you can also set a raw EPP value."),
        profiles("CPU_MIN_PERF", 9, number("0-100"), "Set the lower performance limit as a percentage for supported P-state drivers."),
        profiles("CPU_MAX_PERF", 9, number("0-100"), "Set the upper performance limit as a percentage for supported P-state drivers."),
        profiles("CPU_BOOST", 9, SWITCH, "Permit frequencies above the CPU's normal range when thermal and power limits allow."),
        profiles("CPU_HWP_DYN_BOOST", 9, SWITCH, "Let Intel HWP temporarily raise the frequency floor to improve response to I/O activity.").during(4, 12),
        profiles("SCHED_POWERSAVE", NO_SAVER, SWITCH, "Try to keep light workloads on fewer logical CPUs on kernels with the legacy scheduler control.").during(3, 5),
        field("NMI_WATCHDOG", SWITCH, "Enable kernel lockup monitoring. Disabling it can reduce wakeups but also removes a diagnostic signal."),
        field("PHC_CONTROLS", TEXT, "Set frequency/voltage pairs only on a PHC-patched kernel. An unsuitable voltage can make the system unstable.").during(3, 3),
    ]),
    ("Radio", &[
        field("RESTORE_DEVICE_STATE_ON_STARTUP", SWITCH, "Restore radio states remembered from the last session instead of choosing them at startup. Deprecated in TLP 1.10.").during(3, 10),
        field("DEVICES_TO_ENABLE_ON_STARTUP", RADIOS, "Turn these radios on when the system starts."),
        field("DEVICES_TO_DISABLE_ON_STARTUP", RADIOS, "Turn these radios off when the system starts."),
        field("DEVICES_TO_ENABLE_ON_SHUTDOWN", RADIOS, "Leave these radios enabled during shutdown.").during(3, 6),
        field("DEVICES_TO_DISABLE_ON_SHUTDOWN", RADIOS, "Switch these radios off during shutdown.").during(3, 6),
        field("DEVICES_TO_ENABLE_ON_AC", RADIOS, "Enable these radios when AC power is connected.").during(3, 10),
        field("DEVICES_TO_DISABLE_ON_BAT", RADIOS, "Disable these radios when switching to battery power.").during(3, 10),
        field("DEVICES_TO_DISABLE_ON_BAT_NOT_IN_USE", RADIOS, "Disable these radios on battery power only if they are idle.").during(3, 10),
        profiles("DEVICES_TO_ENABLE", 11, RADIOS, "Enable these radios when this profile becomes active.").during(11, 12),
        profiles("DEVICES_TO_DISABLE", 11, RADIOS, "Disable these radios when this profile becomes active.").during(11, 12),
        profiles("DEVICES_TO_DISABLE", 11, RADIOS, "Disable these radios on profile entry only if they are idle.").with_tail("_NOT_IN_USE").in_group("IDLE_RADIOS").during(11, 12),
    ]),
    ("Radio automation", &[
        field("DEVICES_TO_DISABLE_ON_LAN_CONNECT", RDW_RADIOS, "Turn off selected radios when a wired network connects."),
        field("DEVICES_TO_ENABLE_ON_LAN_DISCONNECT", RDW_RADIOS, "Turn on selected radios when a wired network disconnects."),
        field("DEVICES_TO_DISABLE_ON_WIFI_CONNECT", RDW_RADIOS, "Turn off selected radios when Wi-Fi connects."),
        field("DEVICES_TO_ENABLE_ON_WIFI_DISCONNECT", RDW_RADIOS, "Turn on selected radios when Wi-Fi disconnects."),
        field("DEVICES_TO_DISABLE_ON_WWAN_CONNECT", RDW_RADIOS, "Turn off selected radios when mobile broadband connects."),
        field("DEVICES_TO_ENABLE_ON_WWAN_DISCONNECT", RDW_RADIOS, "Turn on selected radios when mobile broadband disconnects."),
        field("DEVICES_TO_ENABLE_ON_DOCK", RDW_RADIOS, "Turn on selected radios when attaching to a dock."),
        field("DEVICES_TO_DISABLE_ON_DOCK", RDW_RADIOS, "Turn off selected radios when attaching to a dock."),
        field("DEVICES_TO_ENABLE_ON_UNDOCK", RDW_RADIOS, "Turn on selected radios when removing the laptop from the dock."),
        field("DEVICES_TO_DISABLE_ON_UNDOCK", RDW_RADIOS, "Turn off selected radios when removing the laptop from the dock."),
    ]),
    ("USB", &[
        field("USB_AUTOSUSPEND", SWITCH, "Suspend idle USB devices to reduce power use."),
        field("USB_BLACKLIST", USB_IDS, "Keep these USB devices awake. Identify each device by its vendor and product IDs.").during(3, 3),
        field("USB_DENYLIST", USB_IDS, "Keep these USB devices awake. Identify each device by its vendor and product IDs.").during(4, 12),
        field("USB_WHITELIST", USB_IDS, "Allow these USB devices to suspend despite other exclusions.").during(3, 3),
        field("USB_ALLOWLIST", USB_IDS, "Allow these USB devices to suspend despite other exclusions.").during(4, 10),
        field("USB_ALLOWLIST", USB_IDS, "Allow these USB devices to suspend despite other exclusions. TLP keeps USB serial adapters awake by default. Add an adapter’s ID here to allow autosuspend.").during(11, 12),
        field("USB_EXCLUDE_AUDIO", SWITCH, "Keep USB audio hardware awake to avoid delays or interruptions.").during(4, 12),
        field("USB_BLACKLIST_BTUSB", SWITCH, "Keep Bluetooth USB adapters awake.").during(3, 3),
        field("USB_EXCLUDE_BTUSB", SWITCH, "Keep Bluetooth USB adapters awake.").during(4, 12),
        field("USB_BLACKLIST_PHONE", SWITCH, "Keep USB-attached phones awake, for example to allow charging.").during(3, 3),
        field("USB_EXCLUDE_PHONE", SWITCH, "Keep USB-attached phones awake, for example to allow charging.").during(4, 12),
        field("USB_BLACKLIST_PRINTER", SWITCH, "Keep USB printers awake.").during(3, 3),
        field("USB_EXCLUDE_PRINTER", SWITCH, "Keep USB printers awake.").during(4, 12),
        field("USB_BLACKLIST_WWAN", SWITCH, "Keep mobile broadband devices on USB awake.").during(3, 3),
        field("USB_EXCLUDE_WWAN", SWITCH, "Keep mobile broadband devices on USB awake.").during(4, 12),
        field("USB_AUTOSUSPEND_DISABLE_ON_SHUTDOWN", SWITCH, "Turn autosuspend off before shutdown to work around devices that hang during power-off.").during(3, 6),
    ]),
    ("Battery", &[
        field("START_CHARGE_THRESH_BAT0", number("0-99"), "Allow charging below this percentage. Check battery support for limits and special values.").in_group("CHARGE_THRESH_BAT0"),
        field("STOP_CHARGE_THRESH_BAT0", number("0-100"), "Stop charging at this percentage. Check battery support for limits and special values.").in_group("CHARGE_THRESH_BAT0"),
        field("START_CHARGE_THRESH_BAT1", number("0-99"), "Allow the second battery to charge below this percentage, if the hardware supports it.").in_group("CHARGE_THRESH_BAT1"),
        field("STOP_CHARGE_THRESH_BAT1", number("0-100"), "Stop charging the second battery at this percentage, if the hardware supports it.").in_group("CHARGE_THRESH_BAT1"),
        field("RESTORE_THRESHOLDS_ON_BAT", SWITCH, "Restore the configured thresholds when unplugging the charger, including after a temporary full charge."),
        field("NATACPI_ENABLE", SWITCH, "Allow TLP's native battery drivers. Disabling this may remove support for charge thresholds on your laptop."),
        field("TPACPI_ENABLE", SWITCH, "Allow the legacy ThinkPad ACPI battery backend.").during(3, 6),
        field("TPSMAPI_ENABLE", SWITCH, "Allow the legacy SMAPI battery backend on older ThinkPads."),
    ]),
];

pub(super) fn categories(minor: u32) -> Vec<Category> {
    SECTIONS
        .iter()
        .map(|(name, rules)| {
            let mut groups: Vec<Group> = Vec::new();
            for rule in rules
                .iter()
                .filter(|rule| (rule.first..=rule.last).contains(&minor))
            {
                let variants: &[&str] = match rule.saver_since {
                    Some(since) if minor >= 11 => {
                        &(["PRF", "BAL", "SAV"])[..2 + usize::from(minor >= since)]
                    }
                    Some(since) => &(["AC", "BAT", "SAV"])[..2 + usize::from(minor >= since)],
                    None => &[""],
                };
                let (kind, values) = if rule.editor == RADIOS && minor < 5 {
                    RDW_RADIOS
                } else {
                    rule.editor
                };
                if groups.last().is_none_or(|group| group.id != rule.group) {
                    groups.push(Group {
                        id: rule.group.into(),
                        settings: Vec::new(),
                    });
                }
                groups
                    .last_mut()
                    .unwrap()
                    .settings
                    .extend(variants.iter().map(|profile| Setting {
                        id: if profile.is_empty() {
                            rule.key.into()
                        } else {
                            format!("{}_ON_{profile}{}", rule.key, rule.tail)
                        },
                        kind,
                        values: values.into(),
                        raw_epp: false,
                        doc: rule.help,
                        default: None,
                        effective: None,
                        source: Source::Unset,
                        saved: Override::Inherit,
                    }));
            }
            Category {
                name: (*name).into(),
                groups,
            }
        })
        .collect()
}

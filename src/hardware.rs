use anyhow::{Context, Result};
use std::{collections::BTreeMap, fs, path::Path, process::Command};

#[derive(Debug, Default)]
pub struct CpuOptions {
    pub governors: Vec<String>,
    pub epp: Vec<String>,
    pub raw_epp: bool,
}

pub fn cpu_options(tlp_minor: u32) -> CpuOptions {
    let release = fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
    let cpuinfo = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    read_cpu_options(
        Path::new("/sys/devices/system/cpu/cpufreq"),
        &release,
        &cpuinfo,
        tlp_minor,
    )
}

fn read_cpu_options(root: &Path, release: &str, cpuinfo: &str, tlp_minor: u32) -> CpuOptions {
    let Ok(entries) = fs::read_dir(root) else {
        return CpuOptions::default();
    };
    let mut policies: Vec<_> = entries
        .flatten()
        .filter(|entry| {
            entry.file_name().to_str().is_some_and(|name| {
                name.strip_prefix("policy")
                    .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            })
        })
        .map(|entry| entry.path())
        .collect();
    policies.sort_unstable();

    let shared = |attribute| {
        let lists: Vec<_> = policies
            .iter()
            .filter_map(|policy| fs::read_to_string(policy.join(attribute)).ok())
            .filter(|text| !text.trim().is_empty())
            .collect();
        let Some((first, rest)) = lists.split_first() else {
            return Vec::new();
        };
        let mut common = Vec::new();
        for token in first.split_whitespace() {
            if rest
                .iter()
                .all(|list| list.split_whitespace().any(|option| option == token))
                && !common.iter().any(|option| option == token)
            {
                common.push(token.to_owned());
            }
        }
        common
    };
    let mut fields = release.trim().split(['.', '-']).map(str::parse::<u32>);
    let kernel = fields
        .next()
        .and_then(Result::ok)
        .zip(fields.next().and_then(Result::ok));
    let intel_hwp_epp = cpuinfo.lines().any(|line| {
        line.split_once(':').is_some_and(|(key, flags)| {
            key.trim() == "flags" && flags.split_whitespace().any(|flag| flag == "hwp_epp")
        })
    });
    let mut epp_policies = policies
        .iter()
        .filter(|policy| policy.join("energy_performance_preference").is_file())
        .peekable();
    // TLP sends the same value to every policy exposing EPP. Check the two
    // drivers' upstream version cutoffs without probing with a sysfs write.
    let raw_epp = epp_policies.peek().is_some()
        && epp_policies.all(|policy| {
            let Some(kernel) = kernel else {
                return false;
            };
            match fs::read_to_string(policy.join("scaling_driver"))
                .as_deref()
                .map(str::trim)
            {
                Ok("intel_pstate" | "intel_cpufreq") => {
                    tlp_minor >= 4 && kernel >= (5, 9) && intel_hwp_epp
                }
                Ok("amd-pstate-epp") => tlp_minor >= 6 && kernel >= (7, 1),
                _ => false,
            }
        });
    CpuOptions {
        governors: shared("scaling_available_governors"),
        epp: shared("energy_performance_available_preferences"),
        raw_epp,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct DiskDevice {
    /// Kernel block device basename (e.g. `sda`).
    pub name: String,
    /// Preferred TLP-compatible ID, without `/dev/disk/by-id/`.
    pub stable_id: String,
    /// Other whole-disk IDs resolving to the same device.
    pub aliases: Vec<String>,
}

impl DiskDevice {
    /// Match the bare block name or a bare `/dev/disk/by-id` basename.
    pub fn matches(&self, token: &str) -> bool {
        self.name == token || self.stable_id == token || self.aliases.iter().any(|id| id == token)
    }
}

/// Read stable IDs using TLP without elevation. Run on a background thread.
pub fn disk_devices() -> Result<Vec<DiskDevice>> {
    let output = Command::new("tlp")
        .arg("diskid")
        .env("LC_ALL", "C")
        .output()
        .context("Could not run tlp diskid")?;
    crate::system::check_command(&output, "tlp diskid", false)?;
    let mut disks = parse_disk_ids(&String::from_utf8_lossy(&output.stdout));
    if !disks.is_empty() {
        add_disk_aliases(&mut disks, Path::new("/dev/disk/by-id"));
    }
    Ok(disks)
}

fn parse_disk_ids(stdout: &str) -> Vec<DiskDevice> {
    let mut disks = BTreeMap::new();
    for (name, id) in stdout.lines().filter_map(|line| line.split_once(":")) {
        let (name, id) = (name.trim(), id.trim());
        if name.is_empty()
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
            || !is_whole_disk_id(id)
        {
            continue;
        }
        let disk = disks.entry(name).or_insert_with(|| DiskDevice {
            name: name.to_owned(),
            stable_id: id.to_owned(),
            aliases: Vec::new(),
        });
        if !disk.matches(id) {
            disk.aliases.push(id.to_owned());
        }
    }
    disks.into_values().collect()
}

fn is_whole_disk_id(id: &str) -> bool {
    let partition = id
        .rsplit_once("-part")
        .is_some_and(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    // TLP emits names found in /dev/disk/by-id (e.g. ata-*, nvme-*, usb-*).
    !partition
        && id
            .split_once('-')
            .is_some_and(|(prefix, suffix)| !prefix.is_empty() && !suffix.is_empty())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.:".contains(&b))
}

fn add_disk_aliases(disks: &mut [DiskDevice], by_id: &Path) {
    let Ok(entries) = fs::read_dir(by_id) else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(id) = entry.file_name().into_string() else {
            continue;
        };
        if !is_whole_disk_id(&id) {
            continue;
        }
        let Ok(target) = fs::read_link(entry.path()) else {
            continue;
        };
        // udev symlinks normally point to ../../<name>; TLP also uses the basename.
        if let Some(disk) = disks.iter_mut().find(|disk| {
            target
                .file_name()
                .is_some_and(|name| name == disk.name.as_str())
        }) && !disk.matches(&id)
        {
            disk.aliases.push(id);
        }
    }
    for disk in disks {
        disk.aliases.sort_unstable();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiskListFill {
    /// DISK_APM_LEVEL and DISK_SPINDOWN_TIMEOUT repeat the final configured token.
    RepeatLast,
    /// DISK_IOSCHED leaves drives beyond the last configured token unchanged.
    Keep,
}

/// Pair each configured drive with its effective token, preserving position even for
/// unknown/unplugged drives. Empty lists are unconfigured, not explicit overrides.
/// Values beyond the number of drives are ignored, as in TLP. Explicit `keep` or `_`
/// are returned verbatim; both are no-ops in TLP.
pub fn pair_disk_values<'a>(
    devices: &'a str,
    values: &'a str,
    fill: DiskListFill,
) -> Vec<(&'a str, Option<&'a str>)> {
    let mut values = values.split_whitespace().peekable();
    let mut last = None;
    let fallback = match (values.peek(), fill) {
        (Some(_), DiskListFill::Keep) => Some("keep"),
        _ => None,
    };
    devices
        .split_whitespace()
        .map(|device| {
            let value = values.next().or(fallback).or(last);
            last = value;
            (device, value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_common_cpu_options_independently() {
        let sysfs = tempfile::tempdir().unwrap();
        let policy = |name: &str| {
            let dir = sysfs.path().join(name);
            fs::create_dir(&dir).unwrap();
            dir
        };
        let gov = "scaling_available_governors";
        let epp = "energy_performance_available_preferences";
        let first = policy("policy0");
        fs::write(
            first.join(gov),
            "performance schedutil powersave schedutil\n",
        )
        .unwrap();
        fs::write(first.join(epp), "default power balance_power\n").unwrap();
        let second = policy("policy2");
        fs::write(second.join(gov), "ondemand schedutil performance\n").unwrap();
        fs::write(policy("policy8").join(epp), "power performance\n").unwrap();
        fs::write(policy("other").join(gov), "not_a_policy\n").unwrap();

        let options = read_cpu_options(sysfs.path(), "", "", 11);
        assert_eq!(options.governors, ["performance", "schedutil"]);
        assert_eq!(options.epp, ["power"]);
        assert!(!options.raw_epp);
        fs::write(second.join(gov), "ondemand\n").unwrap();
        assert!(
            read_cpu_options(sysfs.path(), "", "", 11)
                .governors
                .is_empty()
        );
        assert!(
            read_cpu_options(&sysfs.path().join("absent"), "", "", 11)
                .epp
                .is_empty()
        );
    }

    #[test]
    fn raw_epp_requires_a_supported_kernel_driver_and_tlp_version() {
        let sysfs = tempfile::tempdir().unwrap();
        let policy = sysfs.path().join("policy0");
        fs::create_dir(&policy).unwrap();
        let flags = "flags\t: hwp hwp_epp epb\n";
        let driver_file = policy.join("scaling_driver");
        let has_raw = |release, cpuinfo, tlp_minor| {
            read_cpu_options(sysfs.path(), release, cpuinfo, tlp_minor).raw_epp
        };
        fs::write(&driver_file, "intel_pstate\n").unwrap();
        assert!(!has_raw("6.18.1", flags, 11));
        fs::write(policy.join("energy_performance_preference"), "power\n").unwrap();
        for (driver, release, cpuinfo, minor, expected) in [
            ("intel_pstate", "5.8.18", flags, 11, false),
            ("intel_pstate", "5.9.0-arch1-1", flags, 3, false),
            ("intel_pstate", "5.9.0-arch1-1", flags, 4, true),
            ("intel_cpufreq", "6.18.1", flags, 11, true),
            ("intel_pstate", "6.18.1", "flags : hwp epb", 11, false),
            ("amd-pstate-epp", "7.0.9", "", 11, false),
            ("amd-pstate-epp", "7.1.0", "", 5, false),
            ("amd-pstate-epp", "7.1.0", "", 6, true),
            ("amd-pstate", "7.1.0", "", 11, false),
            ("acpi-cpufreq", "7.1.0", flags, 11, false),
            ("intel_pstate", "invalid", flags, 11, false),
        ] {
            fs::write(&driver_file, format!("{driver}\n")).unwrap();
            assert_eq!(
                has_raw(release, cpuinfo, minor),
                expected,
                "{driver} on Linux {release}, TLP 1.{minor}"
            );
        }
        fs::write(&driver_file, "intel_pstate\n").unwrap();
        let second = sysfs.path().join("policy2");
        fs::create_dir(&second).unwrap();
        assert!(has_raw("7.1.0", flags, 11));
        fs::write(second.join("energy_performance_preference"), "power\n").unwrap();
        assert!(!has_raw("7.1.0", flags, 11));
    }

    #[test]
    fn parses_tlp_diskid_device_names_and_stable_ids() {
        let disks = parse_disk_ids(
            "nvme0n1: nvme-Samsung_SSD_1TB_xxx\n\
             sda: ata-Vendor_Disk_A\n\
             sda: wwn-0x12345\n\
             sda: ata-Vendor_Disk_A\n\
             sda1: ata-Vendor_Disk_A-part1\n\
             sdb: ata-Vendor\\x20Disk\n\
             Warning: not a disk.\n\
             missing-separator\n\
             sdb: \n",
        );
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].stable_id, "nvme-Samsung_SSD_1TB_xxx");
        assert_eq!(disks[1].name, "sda");
        assert_eq!(disks[1].stable_id, "ata-Vendor_Disk_A");
        assert_eq!(disks[1].aliases, ["wwn-0x12345"]);
        assert!(disks[1].matches("sda"));
        assert!(disks[1].matches("wwn-0x12345"));
        assert!(!disks[1].matches("sda1"));
    }

    #[test]
    fn resolves_whole_disk_aliases_without_adding_unreported_drives() {
        use std::os::unix::fs::symlink;

        let dir = tempfile::tempdir().unwrap();
        for (id, target) in [
            ("nvme-Model", "../../nvme0n1"),
            ("nvme-Model_1", "../../nvme0n1"),
            ("nvme-eui.1234", "../../nvme0n1"),
            ("nvme-eui.1234-part1", "../../nvme0n1p1"),
            ("ata-Another_Disk", "../../sdb"),
        ] {
            symlink(target, dir.path().join(id)).unwrap();
        }
        let mut disks = parse_disk_ids("nvme0n1: nvme-Model\n");
        add_disk_aliases(&mut disks, dir.path());
        assert_eq!(disks.len(), 1);
        assert_eq!(disks[0].aliases, ["nvme-Model_1", "nvme-eui.1234"]);
    }

    #[test]
    fn pairs_in_configured_order_and_repeats_only_when_tlp_does() {
        let devices = "nvme0n1\t ata-missing  sdc ";
        assert_eq!(
            pair_disk_values(devices, "128 keep", DiskListFill::RepeatLast),
            [
                ("nvme0n1", Some("128")),
                ("ata-missing", Some("keep")),
                ("sdc", Some("keep"))
            ]
        );
        assert_eq!(
            pair_disk_values(devices, "none bfq", DiskListFill::Keep),
            [
                ("nvme0n1", Some("none")),
                ("ata-missing", Some("bfq")),
                ("sdc", Some("keep"))
            ]
        );
        for fill in [DiskListFill::RepeatLast, DiskListFill::Keep] {
            assert_eq!(
                pair_disk_values("sda sdb", "", fill),
                [("sda", None), ("sdb", None)]
            );
            assert_eq!(pair_disk_values("sda", "_ 128", fill), [("sda", Some("_"))]);
            assert!(pair_disk_values("", "128", fill).is_empty());
        }
    }
}

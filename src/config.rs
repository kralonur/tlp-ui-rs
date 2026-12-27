mod catalog;

use crate::hardware::{self, CpuOptions};
use anyhow::{Context, Result, bail, ensure};
use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::Path,
    process::{Command, Output},
};

pub const CONFIG_PATH: &str = "/etc/tlp.conf";
const SUPPORTED_VERSIONS: &str = "stable TLP 1.3–1.11 and the audited 1.12.0-alpha.0 preview";
const AUDITED_PREVIEW: &str = "1.12.0-alpha.0";
const DEMO_STATS: &str = "--- TLP 1.11.0 ---\n\n+++ TLP Status\ntlp            = enabled\nTLP profile    = balanced/BAL\nPower source   = AC\n";

fn supported_minor(version: &str) -> Result<u32> {
    if version == AUDITED_PREVIEW {
        return Ok(12);
    }
    match (version.starts_with("1."), tlp_minor(version)) {
        (true, minor @ 3..=11) => Ok(minor),
        _ => bail!("TLP {version} is unsupported. Supported versions: {SUPPORTED_VERSIONS}."),
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Override {
    Inherit,
    Custom(String),
    Disabled,
    /// Existing local `+=` entries, with no contributing local replacement.
    /// This is a snapshot, not an edit operation; editing replaces it with `=`.
    Append(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Default,
    DropIn(String),
    User,
    /// Ordered locations reported by TLP, including line numbers.
    Merged(Vec<String>),
    Unset,
}

pub struct Setting {
    pub id: String,
    pub kind: &'static str,
    pub values: String,
    pub raw_epp: bool,
    pub doc: &'static str,
    pub default: Option<String>,
    pub effective: Option<String>,
    pub source: Source,
    pub saved: Override,
}

impl Setting {
    pub fn options(&self) -> impl Iterator<Item = &str> {
        self.values.split(',').filter(|s| !s.is_empty())
    }

    pub fn range(&self) -> Option<(u32, u32)> {
        let (min, max) = self.values.split_once('-')?;
        Some((min.parse().ok()?, max.parse().ok()?))
    }

    pub fn validate(&self, state: &Override) -> Result<()> {
        let Override::Custom(value) = state else {
            return Ok(());
        };
        ensure!(!value.is_empty(), "Enter a value or choose Empty override.");
        ensure!(
            valid_chars(value),
            "Use only letters, digits, spaces and _ . : - [ ]."
        );
        match self.kind {
            "numeric" => {
                if let Some((min, max)) = self.range() {
                    ensure!(
                        in_range(value, min, max),
                        "Enter a whole number from {min} to {max}."
                    );
                } else {
                    ensure!(
                        in_range(value, 0, u32::MAX),
                        "Enter a non-negative whole number."
                    );
                }
            }
            "bselect" | "select" if !self.options().any(|option| value == option) => {
                ensure!(self.raw_epp, "Choose one of the listed values.");
                // AMD's sysfs parser treats a leading zero as octal, unlike Intel's.
                ensure!(
                    in_range(value, 0, 255) && (value == "0" || !value.starts_with('0')),
                    "Choose a preset or enter a whole number from 0 to 255 without leading zeroes."
                );
            }
            "check" | "multiselect" => {
                ensure!(
                    value
                        .split_whitespace()
                        .all(|token| self.options().any(|option| token == option)),
                    "Use the listed values, separated by spaces."
                );
            }
            "disklistview" => {
                let valid = value.split_whitespace().all(|token| {
                    matches!(token, "keep" | "_")
                        || match self.range() {
                            Some((min, max)) => in_range(token, min, max),
                            None => self.options().any(|option| token == option),
                        }
                });
                ensure!(
                    valid,
                    "Enter one allowed value (or keep) per drive, separated by spaces."
                );
            }
            _ => {}
        }
        Ok(())
    }
}

fn valid_chars(s: &str) -> bool {
    s.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b" _.:-[]".contains(&b))
}

fn in_range(s: &str, min: u32, max: u32) -> bool {
    s.bytes().all(|b| b.is_ascii_digit())
        && s.parse::<u32>().is_ok_and(|n| (min..=max).contains(&n))
}

pub struct Group {
    pub id: String,
    pub settings: Vec<Setting>,
}

pub struct Category {
    pub name: String,
    pub groups: Vec<Group>,
}

pub type Changes = BTreeMap<String, Override>;

pub struct Model {
    pub categories: Vec<Category>,
    pub original: String,
    pub version: String,
    pub demo: bool,
    pub status: String,
    /// Rename/deprecation annotations and stderr reported while reading configuration.
    pub config_warnings: Vec<String>,
    pub platform_profiles: Vec<String>,
    aliases: HashMap<String, String>,
}

impl Model {
    pub fn load(demo: bool) -> Result<Self> {
        if demo {
            let configured = concat!(
                "defaults.conf L0001: TLP_ENABLE=\"1\"\n",
                "defaults.conf L0002: TLP_WARN_LEVEL=\"3\"\n",
                "defaults.conf L0003: TLP_MSG_COLORS=\"91 93 1 92\"\n",
                "defaults.conf L0004: TLP_AUTO_SWITCH=\"2\"\n",
                "defaults.conf L0005: TLP_PROFILE_AC=\"PRF\"\n",
                "defaults.conf L0006: TLP_PROFILE_BAT=\"BAL\"\n",
                "defaults.conf L0007: DISK_APM_LEVEL_ON_BAL=\"128 128\"\n",
            );
            return Self::from_data(
                "# TLP UI demo — edits are not written to disk.\n".into(),
                configured,
                "",
                "CPU_BOOST_ON_AC CPU_BOOST_ON_PRF\nCPU_BOOST_ON_BAT CPU_BOOST_ON_BAL\nUSB_BLACKLIST USB_DENYLIST\n",
                DEMO_STATS.to_owned(),
                true,
            );
        }
        let (configured, status) = load_reports(|args| stats_output(args, false))?;
        let config_stdout = String::from_utf8_lossy(&configured.stdout);
        let version = version(&config_stdout).context("Missing TLP version in tlp-stat output")?;
        let original = fs::read_to_string(CONFIG_PATH).context("Could not read /etc/tlp.conf")?;
        let intrinsic = read_tlp_data("defaults.conf").unwrap_or_default();
        let renames = read_tlp_data("rename.conf").unwrap_or_default();
        let mut model = Self::from_data(
            original,
            &config_stdout,
            &intrinsic,
            &renames,
            status,
            false,
        )?;
        model.config_warnings.extend(
            String::from_utf8_lossy(&configured.stderr)
                .lines()
                .filter(|line| !line.trim().is_empty())
                .map(str::to_owned),
        );
        if let Ok(choices) = fs::read_to_string("/sys/firmware/acpi/platform_profile_choices") {
            model.set_platform_profiles(&choices);
        }
        model.set_cpu_options(hardware::cpu_options(tlp_minor(version)));
        Ok(model)
    }

    pub(crate) fn from_data(
        original: String,
        configured: &str,
        intrinsic: &str,
        renames: &str,
        status: String,
        demo: bool,
    ) -> Result<Self> {
        let version = version(configured)
            .or_else(|| version(&status))
            .context("Missing TLP version")?;
        let minor = supported_minor(version)?;
        let mut defaults: HashMap<_, _> = intrinsic
            .lines()
            .filter_map(|line| {
                let a = assignment(line)?;
                (!a.commented).then(|| (a.key, a.value.to_owned()))
            })
            .collect();
        let aliases: HashMap<_, _> = renames
            .lines()
            .filter_map(|line| {
                let mut tokens = line.split_whitespace();
                let (old, new) = (tokens.next()?, tokens.next()?);
                (valid_key(old) && valid_key(new)).then(|| (old.to_owned(), new.to_owned()))
            })
            .collect();
        let mut effective = HashMap::new();
        let mut config_warnings = Vec::new();
        for (key, setting) in configured.lines().filter_map(parse_stat_config_line) {
            if setting.source() == Source::Default {
                defaults.insert(key, setting.value.to_owned());
            }
            if let Some(warning) = setting.warning {
                config_warnings.push(format!("{key}: {warning}"));
            }
            effective.insert(key, setting);
        }
        let locals = local_overrides(&original, &aliases, minor);
        let original_lines: Vec<_> = original.lines().collect();
        let mut categories = catalog::categories(minor);
        for setting in categories
            .iter_mut()
            .flat_map(|c| &mut c.groups)
            .flat_map(|g| &mut g.settings)
        {
            let id = setting.id.as_str();
            let configured = effective.get(id);
            setting.effective = configured.map(|conf| conf.value.to_owned());
            setting.source = configured.map_or(Source::Unset, Configured::source);
            setting.saved = configured
                .and_then(|conf| conf.traced_local(&original_lines, &aliases, id, minor))
                .or_else(|| locals.get(id).cloned())
                .unwrap_or(Override::Inherit);
            setting.default = defaults.remove(id);
        }
        Ok(Self {
            categories,
            original,
            version: version.into(),
            demo,
            status,
            config_warnings,
            platform_profiles: Vec::new(),
            aliases,
        })
    }

    pub fn set_cpu_options(&mut self, options: CpuOptions) {
        for setting in self
            .categories
            .iter_mut()
            .flat_map(|c| &mut c.groups)
            .flat_map(|g| &mut g.settings)
        {
            if setting.id.starts_with("CPU_SCALING_GOVERNOR_ON_") && !options.governors.is_empty() {
                setting.values = options.governors.join(",");
            } else if setting.id.starts_with("CPU_ENERGY_PERF_POLICY_ON_") {
                setting.raw_epp = options.raw_epp;
                // Linux also reports modes such as AMD's `dynamic` and `custom`,
                // which aren't valid TLP presets.
                let presets: Vec<_> = options
                    .epp
                    .iter()
                    .filter(|value| setting.options().any(|option| option == value.as_str()))
                    .cloned()
                    .collect();
                if !presets.is_empty() {
                    setting.values = presets.join(",");
                }
            }
        }
    }

    fn set_platform_profiles(&mut self, choices: &str) {
        let choices: Vec<_> = choices.split_whitespace().collect();
        if choices.is_empty()
            || !choices.iter().all(|choice| {
                choice
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            })
        {
            return;
        }
        self.platform_profiles = choices.iter().map(|choice| (*choice).to_owned()).collect();
        // Restrict legacy single-choice controls, but keep 1.11's editable fallback list.
        let options = choices.join(",");
        for group in self.categories.iter_mut().flat_map(|c| &mut c.groups) {
            for setting in &mut group.settings {
                if setting.id.starts_with("PLATFORM_PROFILE_ON_") && setting.kind == "select" {
                    setting.values.clone_from(&options);
                }
            }
        }
    }

    pub fn aliases(&self) -> &HashMap<String, String> {
        &self.aliases
    }

    pub fn setting(&self, id: &str) -> Option<&Setting> {
        self.categories
            .iter()
            .flat_map(|c| &c.groups)
            .flat_map(|g| &g.settings)
            .find(|s| s.id == id)
    }

    pub fn review(&self, changes: &Changes) -> Result<String> {
        let minor = tlp_minor(&self.version);
        for (key, state) in changes {
            let setting = self
                .setting(key)
                .context("Setting is not in the current catalog")?;
            if matches!(state, Override::Append(_)) {
                ensure!(
                    state == &setting.saved,
                    "Edit {key} as a replacement, not as an append."
                );
            }
            setting
                .validate(state)
                .with_context(|| format!("Invalid value for {key}"))?;
            ensure!(
                minor >= 10
                    || !matches!(state, Override::Custom(value) if value.contains(['[', ']'])),
                "TLP {} does not read brackets in {key} values.",
                self.version
            );
        }
        Ok(patch_config(&self.original, changes, &self.aliases, minor))
    }
}

fn read_tlp_data(name: &str) -> Option<String> {
    ["/usr/share/tlp-pm", "/usr/share/tlp"]
        .into_iter()
        .find_map(|dir| fs::read_to_string(Path::new(dir).join(name)).ok())
}

pub fn version(output: &str) -> Option<&str> {
    output.lines().find_map(|line| {
        line.trim_start()
            .strip_prefix("--- TLP ")?
            .split_whitespace()
            .next()
    })
}

pub fn status_field<'a>(output: &'a str, key: &str) -> &'a str {
    output
        .lines()
        .find_map(|line| {
            let (label, value) = line.split_once('=')?;
            (label.trim() == key).then(|| value.trim())
        })
        .unwrap_or("Unknown")
}

/// TLP emits configuration before system status when both flags are requested.
/// Keep the header and warnings in both reports, but not the settings in Diagnostics.
fn load_reports(mut run: impl FnMut(&[&str]) -> Result<Output>) -> Result<(Output, String)> {
    if let Ok(mut report) = run(&["-c", "-s"])
        && let Ok(text) = str::from_utf8(&report.stdout)
        && let Some(config) = text.find("+++ Configured Settings:\n")
        && let Some(system) = text.find("+++ System Info\n")
        && config < system
        && text[system..].contains("\n+++ TLP Status\n")
    {
        let mut status = diagnostic_text(&report.stdout, &report.stderr);
        status.replace_range(config..system, "");
        report.stdout.truncate(system);
        return Ok((report, status));
    }

    // Keep the editor usable if the combined format differs or status fails.
    let config = run(&["-c"]).context("Could not load TLP settings. Is TLP installed?")?;
    let status = match run(&["-s"]) {
        Ok(output) => diagnostic_text(&output.stdout, &output.stderr),
        Err(err) => {
            let text = String::from_utf8_lossy(&config.stdout);
            let version = version(&text).context("Missing TLP version in tlp-stat output")?;
            format!("--- TLP {version} ---\n{err}")
        }
    };
    Ok((config, status))
}

/// Run `tlp-stat` for display, retaining warnings and notices sent to stderr.
pub fn diagnostic_stats(args: &[&str], elevated: bool) -> Result<String> {
    let output = stats_output(args, elevated)?;
    Ok(diagnostic_text(&output.stdout, &output.stderr))
}

fn diagnostic_text(stdout: &[u8], stderr: &[u8]) -> String {
    let mut text = String::from_utf8_lossy(stdout).into_owned();
    if !stderr.is_empty() {
        if !text.is_empty() && !text.ends_with('\n') {
            text.push('\n');
        }
        text.push_str(&String::from_utf8_lossy(stderr));
    }
    text
}

fn stats_output(args: &[&str], elevated: bool) -> Result<Output> {
    let mut cmd = if elevated {
        let mut pkexec = crate::system::pkexec();
        let tlp_stat = ["/usr/bin/tlp-stat", "/usr/sbin/tlp-stat"]
            .into_iter()
            .find(|bin| Path::new(bin).is_file())
            .context("Cannot find tlp-stat in /usr/bin or /usr/sbin")?;
        pkexec.arg(tlp_stat);
        pkexec
    } else {
        Command::new("tlp-stat")
    };
    let output = cmd
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .with_context(|| {
            if elevated {
                "Could not start pkexec. Make sure PolicyKit is installed"
            } else {
                "Could not run tlp-stat"
            }
        })?;
    crate::system::check_command(&output, "tlp-stat", elevated)?;
    Ok(output)
}

struct Configured<'a> {
    value: &'a str,
    locations: Vec<&'a str>,
    warning: Option<&'a str>,
}

impl Configured<'_> {
    fn source(&self) -> Source {
        match self.locations.as_slice() {
            [location] => match trace_location(location)
                .expect("validated trace location")
                .0
            {
                CONFIG_PATH => Source::User,
                path if path.starts_with("/etc/tlp.d/") => Source::DropIn(path.to_owned()),
                _ => Source::Default,
            },
            locations => Source::Merged(locations.iter().map(|loc| (*loc).to_owned()).collect()),
        }
    }

    fn traced_local(
        &self,
        original_lines: &[&str],
        aliases: &HashMap<String, String>,
        key: &str,
        minor: u32,
    ) -> Option<Override> {
        // With defaults disabled, TLP can replace even on `+=` and discard
        // earlier assignments. Only fold the local lines still in its trace.
        let mut local = LocalValue::default();
        for location in &self.locations {
            let (path, number) = trace_location(location)?;
            if path != CONFIG_PATH {
                continue;
            }
            let index = number.parse::<usize>().ok()?.checked_sub(1)?;
            let (name, append, value) = readconfs_assignment(original_lines.get(index)?, minor)?;
            if canonical(name, aliases) != key {
                return None;
            }
            local.store(append, value);
        }
        local.into_override()
    }
}

fn trace_location(location: &str) -> Option<(&str, &str)> {
    let (path, number) = location.rsplit_once(" L")?;
    (path.ends_with(".conf") && !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()))
        .then_some((path, number))
}

fn parse_stat_config_line(line: &str) -> Option<(&str, Configured<'_>)> {
    // `tlp-readconfs` prints `path Lnnnn & path Lnnnn: KEY="merged value"  #> message`.
    // Paths can include spaces, colons, or ampersands; a delimiter follows a line number.
    let line = line.trim_start();
    let mut start = 0;
    let mut locations = Vec::new();
    for (end, ch) in line.char_indices() {
        let delimiter = match ch {
            ' ' if line[end..].starts_with(" & ") => " & ",
            ':' if line[end..].starts_with(": ") => ": ",
            _ => continue,
        };
        let location = &line[start..end];
        if trace_location(location).is_none() {
            continue;
        }
        let next = end + delimiter.len();
        if delimiter == " & " {
            locations.push(location);
            start = next;
        } else if let Some(a) = assignment(&line[next..]).filter(|a| !a.commented && !a.append) {
            locations.push(location);
            let comment = a.comment.trim_start();
            let warning = comment
                .strip_prefix("#! ")
                .or_else(|| comment.strip_prefix("#> "))
                .map(str::trim_end);
            return Some((
                a.key,
                Configured {
                    value: a.value,
                    locations,
                    warning,
                },
            ));
        }
    }
    None
}

fn valid_key(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase())
        && s.bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

struct Assignment<'a> {
    key: &'a str,
    value: &'a str,
    commented: bool,
    append: bool,
    comment: &'a str,
}
fn assignment(line: &str) -> Option<Assignment<'_>> {
    let line = line.trim_start();
    let commented = line.starts_with('#');
    let (key, value) = line.strip_prefix('#').unwrap_or(line).split_once('=')?;
    let append = key.ends_with('+');
    let key = key.strip_suffix('+').unwrap_or(key);
    let (value, comment) = if let Some(i) = value.find('#') {
        let unpadded = value[..i].trim_end();
        (
            unpadded,
            value[unpadded.len()..].trim_end_matches(['\n', '\r']),
        )
    } else {
        (value, "")
    };
    let value = value.trim();
    let value = value
        .strip_prefix('"')
        .and_then(|v| v.strip_suffix('"'))
        .unwrap_or(value);
    valid_key(key).then_some(Assignment {
        key,
        value,
        commented,
        append,
        comment,
    })
}

fn readconfs_assignment(line: &str, minor: u32) -> Option<(&str, bool, &str)> {
    let comment = match minor {
        // 1.3–1.5 do not strip inline comments.
        ..=5 => line.len(),
        // 1.6–1.9 only strip a '#' if no quotes follow it.
        6..=9 => {
            let start = line.rfind('"').map_or(0, |i| i + 1);
            line[start..].find('#').map_or(line.len(), |i| start + i)
        }
        // 1.10+ strips comments outside paired quotes.
        _ => {
            let mut rest = line;
            loop {
                let Some(i) = rest.find(['#', '"']) else {
                    break line.len();
                };
                if rest.as_bytes()[i] == b'#' {
                    break line.len() - rest.len() + i;
                }
                rest = &rest[i + 1..];
                if let Some(end) = rest.find('"') {
                    rest = &rest[end + 1..];
                }
            }
        }
    };
    let (key, raw) = line[..comment].trim_end().split_once('=')?;
    let bare = key.strip_suffix('+').unwrap_or(key);
    let append = bare != key;
    let name = bare.trim_end_matches(|c: char| c.is_ascii_digit());
    let value = if minor >= 10 {
        let raw = raw.strip_prefix('"').unwrap_or(raw);
        raw.strip_suffix('"').unwrap_or(raw)
    } else if let Some(quoted) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        quoted
    } else {
        if minor == 3 && raw.contains(' ') {
            return None;
        }
        raw
    };
    (!name.is_empty()
        && name.bytes().all(|b| b.is_ascii_uppercase() || b == b'_')
        && (!append || minor >= 4)
        && (minor >= 10 || !value.contains(['[', ']']))
        && valid_chars(value))
    .then_some((bare, append, value))
}

fn tlp_minor(version: &str) -> u32 {
    version
        .split('.')
        .nth(1)
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

#[derive(Default)]
struct LocalValue {
    append_only: bool,
    value: Option<String>,
}

impl LocalValue {
    fn store(&mut self, append: bool, value: &str) {
        if append && let Some(current) = &mut self.value {
            current.push(' ');
            current.push_str(value);
        } else {
            self.append_only = append;
            self.value = Some(value.to_owned());
        }
    }

    fn into_override(self) -> Option<Override> {
        let value = self.value?;
        Some(if self.append_only {
            Override::Append(value)
        } else if value.is_empty() {
            Override::Disabled
        } else {
            Override::Custom(value)
        })
    }
}

fn local_overrides<'a>(
    original: &'a str,
    aliases: &'a HashMap<String, String>,
    minor: u32,
) -> HashMap<&'a str, Override> {
    let mut locals: HashMap<&str, LocalValue> = HashMap::new();
    for line in original.lines() {
        let Some((key, append, value)) = readconfs_assignment(line, minor) else {
            continue;
        };
        let key = canonical(key, aliases);
        locals.entry(key).or_default().store(append, value);
    }
    locals
        .into_iter()
        .filter_map(|(key, local)| Some((key, local.into_override()?)))
        .collect()
}

fn canonical<'a>(key: &'a str, aliases: &'a HashMap<String, String>) -> &'a str {
    aliases.get(key).map_or(key, String::as_str)
}

fn patch_config(
    input: &str,
    changes: &Changes,
    aliases: &HashMap<String, String>,
    minor: u32,
) -> String {
    let lines: Vec<_> = input.split_inclusive('\n').collect();
    let mut target = HashMap::new();
    for (i, line) in lines.iter().enumerate() {
        if let Some(a) = assignment(line) {
            let key = canonical(a.key, aliases);
            if changes
                .get(key)
                .is_some_and(|state| !matches!(state, Override::Append(_)))
            {
                if readconfs_assignment(line, minor).is_some() {
                    target.insert(key, (i, true));
                } else if a.commented
                    && a.key == key
                    && !a.append
                    && (a.comment.is_empty()
                        || minor >= 10
                        || (minor >= 6 && !a.comment.contains('"')))
                    && !target.get(key).is_some_and(|(_, active)| *active)
                {
                    target.insert(key, (i, false));
                }
            }
        }
    }
    let mut output = String::new();
    let write_assignment = |out: &mut String, key: &str, state: &Override| {
        out.push_str(key);
        out.push_str("=\"");
        if let Override::Custom(value) = state {
            out.push_str(value);
        }
        out.push('"');
    };
    for (i, line) in lines.into_iter().enumerate() {
        if let Some(a) = assignment(line) {
            let key = canonical(a.key, aliases);
            if let Some(state) = changes.get(key) {
                if *state == Override::Inherit && readconfs_assignment(line, minor).is_some() {
                    output.push('#');
                } else if *state != Override::Inherit
                    && target.get(key).is_some_and(|(at, _)| *at == i)
                {
                    write_assignment(&mut output, key, state);
                    output.push_str(a.comment);
                    if line.ends_with("\r\n") {
                        output.push_str("\r\n");
                    } else if line.ends_with('\n') {
                        output.push('\n');
                    }
                    continue;
                }
            }
        }
        output.push_str(line);
    }
    for (key, state) in changes {
        if !matches!(state, Override::Inherit | Override::Append(_))
            && !target.contains_key(key.as_str())
        {
            if !output.is_empty() && !output.ends_with('\n') {
                output.push('\n');
            }
            write_assignment(&mut output, key, state);
            output.push('\n');
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_unique_keys_and_complete_help_for_every_supported_release() {
        use std::collections::BTreeSet;

        // Audited templates plus still-active keys only in the defaults or deprecated list.
        for (minor, count) in (3..=12).zip([99, 107, 107, 109, 108, 108, 119, 130, 141, 141]) {
            let mut ids = BTreeSet::new();
            for setting in catalog::categories(minor)
                .into_iter()
                .flat_map(|c| c.groups)
                .flat_map(|g| g.settings)
            {
                assert!(
                    valid_key(&setting.id) && !setting.doc.is_empty(),
                    "{}",
                    setting.id
                );
                if setting.id == "USB_ALLOWLIST" {
                    assert_eq!(setting.doc.contains("serial"), minor >= 11);
                }
                assert!(ids.insert(setting.id.clone()), "duplicate: {}", setting.id);
                assert_eq!(setting.source, Source::Unset);
                assert!(setting.default.is_none() && setting.effective.is_none());
            }
            assert_eq!(ids.len(), count, "TLP 1.{minor}");
            assert_eq!(ids.contains("CPU_BOOST_ON_AC"), minor <= 10);
            assert_eq!(ids.contains("CPU_BOOST_ON_PRF"), minor >= 11);
            assert_eq!(ids.contains("CPU_BOOST_ON_SAV"), minor >= 9);
            assert_eq!(ids.contains("USB_DENYLIST"), minor >= 4);
            assert_eq!(ids.contains("INTEL_GPU_POWER_PROFILE_ON_AC"), minor == 10);
            assert_eq!(ids.contains("RADEON_DPM_STATE_ON_SAV"), minor == 10);
            assert!(ids.contains("NATACPI_ENABLE"));
        }
    }

    #[test]
    fn parses_effective_defaults_user_and_drop_ins() {
        let output = "--- TLP 1.11.0 ---\n\ndefaults.conf L0006: TLP_ENABLE=\"1\"\n/etc/tlp.d/10 local.conf L0021: USB_DENYLIST=\"1234:5678 abcd:0123\"\n/etc/tlp.conf L0042: DISK_DEVICES=\"\"  #> renamed: use the canonical name\n";
        let parsed: HashMap<_, _> = output.lines().filter_map(parse_stat_config_line).collect();
        assert_eq!(parsed["TLP_ENABLE"].source(), Source::Default);
        assert_eq!(
            parsed["USB_DENYLIST"].source(),
            Source::DropIn("/etc/tlp.d/10 local.conf".into())
        );
        assert_eq!(parsed["USB_DENYLIST"].value, "1234:5678 abcd:0123");
        assert_eq!(parsed["DISK_DEVICES"].value, "");
        assert_eq!(parsed["DISK_DEVICES"].source(), Source::User);
        assert_eq!(
            parsed["DISK_DEVICES"].warning,
            Some("renamed: use the canonical name")
        );
    }

    #[test]
    fn append_only_keeps_local_text_separate_from_effective_and_can_be_reset_or_replaced() {
        let original = "USB_BLACKLIST+=beef:0001  # alias\nUSB_DENYLIST+=beef:0002\nTLP_ENABLE=1\n";
        let configured = concat!(
            "--- TLP 1.11.0 ---\n",
            "defaults.conf L0100 & /etc/tlp.d/20 alt: USB & battery.conf L0007 & ",
            "/etc/tlp.conf L0001 & /etc/tlp.conf L0002: USB_DENYLIST=\"abcd:0123 abcd:4567 beef:0001 beef:0002\"\n",
            "defaults.conf L0101: USB_ALLOWLIST=\"abcd:2222\"  #! deprecated setting\n",
        );
        let model = Model::from_data(
            original.into(),
            configured,
            "USB_DENYLIST=abcd:0123\n",
            "USB_BLACKLIST USB_DENYLIST",
            String::new(),
            false,
        )
        .unwrap();
        let setting = model.setting("USB_DENYLIST").unwrap();
        assert_eq!(
            setting.saved,
            Override::Append("beef:0001 beef:0002".into())
        );
        assert_eq!(setting.default.as_deref(), Some("abcd:0123"));
        assert_eq!(
            setting.effective.as_deref(),
            Some("abcd:0123 abcd:4567 beef:0001 beef:0002")
        );
        assert_eq!(
            setting.source,
            Source::Merged(
                [
                    "defaults.conf L0100",
                    "/etc/tlp.d/20 alt: USB & battery.conf L0007",
                    "/etc/tlp.conf L0001",
                    "/etc/tlp.conf L0002",
                ]
                .map(str::to_owned)
                .to_vec()
            )
        );
        assert_eq!(model.config_warnings, ["USB_ALLOWLIST: deprecated setting"]);
        let change = |state| Changes::from([(String::from("USB_DENYLIST"), state)]);
        assert_eq!(
            model.review(&change(setting.saved.clone())).unwrap(),
            original
        );
        assert!(
            model
                .review(&change(Override::Append("abcd:0000".into())))
                .is_err()
        );
        assert_eq!(
            model.review(&change(Override::Inherit)).unwrap(),
            "#USB_BLACKLIST+=beef:0001  # alias\n#USB_DENYLIST+=beef:0002\nTLP_ENABLE=1\n"
        );
        assert_eq!(
            model
                .review(&change(Override::Custom("abcd:5678".into())))
                .unwrap(),
            "USB_BLACKLIST+=beef:0001  # alias\nUSB_DENYLIST=\"abcd:5678\"\nTLP_ENABLE=1\n"
        );
    }

    #[test]
    fn local_replacement_and_appends_respect_order_empty_values_and_tlp_syntax() {
        let input = concat!(
            "KEY+=discarded\nOLD=\"\"\nKEY+=\" first \"  # preserve spaces\nKEY+=second\n",
            "KEY=\"not#a comment\"\n KEY=ignored\nKEY1BAD=ignored\n",
            "EMPTY+=\nDISABLED=\n",
        );
        let aliases = HashMap::from([("OLD".into(), "KEY".into())]);
        let locals = local_overrides(input, &aliases, 11);
        assert_eq!(locals.len(), 3);
        assert_eq!(locals["KEY"], Override::Custom("  first  second".into()));
        assert_eq!(locals["EMPTY"], Override::Append(String::new()));
        assert_eq!(locals["DISABLED"], Override::Disabled);
    }

    #[test]
    fn assignment_syntax_matches_each_tlp_reader_generation() {
        for (line, first_minor, expected) in [
            ("KEY=sda sdb", 4, ("KEY", false, "sda sdb")),
            ("KEY+=sdb", 4, ("KEY", true, "sdb")),
            ("KEY=sdb # note", 6, ("KEY", false, "sdb")),
            ("KEY=sdb # \"quoted note\"", 10, ("KEY", false, "sdb")),
            ("KEY=\" sdb \"", 3, ("KEY", false, " sdb ")),
            ("KEY=\"sdb", 10, ("KEY", false, "sdb")),
            ("KEY=[sdb]", 10, ("KEY", false, "[sdb]")),
        ] {
            for minor in 3..=12 {
                assert_eq!(
                    readconfs_assignment(line, minor),
                    (minor >= first_minor).then_some(expected),
                    "TLP 1.{minor}: {line}"
                );
            }
        }
    }

    #[test]
    fn legacy_config_does_not_read_or_activate_ignored_lines() {
        for version in ["1.3.1", "1.5.0"] {
            let original = concat!(
                "TLP_ENABLE=1\n",
                " TLP_ENABLE=0\n",
                "TLP_ENABLE=0 # ignored by these versions\n",
                "#DISK_DEVICES=sda # keep this example\n",
            );
            let model = Model::from_data(
                original.into(),
                &format!("--- TLP {version} ---\n/etc/tlp.conf L0001: TLP_ENABLE=\"1\"\n"),
                "",
                "",
                String::new(),
                false,
            )
            .unwrap();
            assert_eq!(
                model.setting("TLP_ENABLE").unwrap().saved,
                Override::Custom("1".into())
            );
            let updated = model
                .review(&Changes::from([
                    ("TLP_ENABLE".into(), Override::Custom("0".into())),
                    ("DISK_DEVICES".into(), Override::Custom("sdb".into())),
                ]))
                .unwrap();
            assert_eq!(
                updated,
                format!(
                    "{}DISK_DEVICES=\"sdb\"\n",
                    original.replacen("TLP_ENABLE=1", "TLP_ENABLE=\"0\"", 1)
                )
            );
        }
    }

    #[test]
    fn drop_in_only_merges_stay_inherited_and_single_source_appends_stay_local() {
        let model = Model::from_data(
            "USB_DENYLIST+=beef:0001\n".into(),
            concat!(
                "--- TLP 1.11.0 ---\n",
                "defaults.conf L0001 & /etc/tlp.d/11.conf L0001: DISK_DEVICES=\"sda sdb\"\n",
                "/etc/tlp.conf L0001: USB_DENYLIST=\"beef:0001\"\n",
            ),
            "",
            "",
            String::new(),
            false,
        )
        .unwrap();
        let inherited = model.setting("DISK_DEVICES").unwrap();
        assert_eq!(inherited.saved, Override::Inherit);
        assert!(matches!(inherited.source, Source::Merged(_)));
        assert_eq!(inherited.effective.as_deref(), Some("sda sdb"));
        let local = model.setting("USB_DENYLIST").unwrap();
        assert_eq!(local.saved, Override::Append("beef:0001".into()));
        assert_eq!(local.source, Source::User);
    }

    #[test]
    fn disabled_defaults_can_make_an_append_replace_an_earlier_local_assignment() {
        for minor in 9..=11 {
            let model = Model::from_data(
                "TLP_DISABLE_DEFAULTS=1\nDISK_DEVICES=sda\nDISK_DEVICES+=sdb\n".into(),
                &format!("--- TLP 1.{minor}.0 ---\n/etc/tlp.conf L0003: DISK_DEVICES=\"sdb\"\n"),
                "DISK_DEVICES=nvme0n1\n",
                "",
                String::new(),
                false,
            )
            .unwrap();
            let setting = model.setting("DISK_DEVICES").unwrap();
            assert_eq!(setting.saved, Override::Append("sdb".into()));
            assert_eq!(setting.effective.as_deref(), Some("sdb"));
            assert_eq!(
                model
                    .review(&Changes::from([("DISK_DEVICES".into(), Override::Inherit)]))
                    .unwrap(),
                "TLP_DISABLE_DEFAULTS=1\n#DISK_DEVICES=sda\n#DISK_DEVICES+=sdb\n"
            );
        }
    }

    #[test]
    fn accepts_only_the_audited_1_12_preview_and_uses_its_intel_gpu_note() {
        for version in [
            "1.12.0",
            "1.12.0-alpha.1",
            "1.12.0-alpha.00",
            "1.12.1",
            "2.0.0",
        ] {
            assert!(supported_minor(version).is_err(), "{version}");
        }
        for (version, note) in [
            ("1.11.0", "Requires the xe driver"),
            (AUDITED_PREVIEW, "both i915 and xe"),
        ] {
            let model = Model::from_data(
                String::new(),
                &format!("--- TLP {version} ---"),
                "",
                "",
                DEMO_STATS.into(),
                false,
            )
            .unwrap();
            assert_eq!(model.version, version);
            for profile in ["PRF", "BAL", "SAV"] {
                let setting = model
                    .setting(&format!("INTEL_GPU_POWER_PROFILE_ON_{profile}"))
                    .unwrap();
                assert!(
                    setting.doc.contains(note),
                    "{version}/{profile}: {}",
                    setting.doc
                );
            }
        }
    }

    fn report(stdout: &str) -> Output {
        use std::os::unix::process::ExitStatusExt;
        Output {
            status: std::process::ExitStatus::from_raw(0),
            stdout: stdout.as_bytes().to_vec(),
            stderr: b"warning\n".to_vec(),
        }
    }

    #[test]
    fn load_uses_one_call_and_keeps_config_and_status_separate() {
        let header = "--- TLP 1.11.0 ---\n\n";
        let settings = "+++ Configured Settings:\ndefaults.conf L0001: TLP_ENABLE=\"1\"\n\n";
        let system = "+++ System Info\nSystem = test\n\n+++ TLP Status\ntlp = enabled\n";
        let mut calls = 0;
        let (config, status) = load_reports(|args| {
            calls += 1;
            assert_eq!(args, ["-c", "-s"]);
            Ok(report(&format!("{header}{settings}{system}")))
        })
        .unwrap();
        assert_eq!(calls, 1);
        assert_eq!(config.stdout, format!("{header}{settings}").as_bytes());
        assert_eq!(config.stderr, b"warning\n");
        assert_eq!(status, format!("{header}{system}warning\n"));
    }

    #[test]
    fn incomplete_or_failed_combined_reports_fall_back_to_independent_reads() {
        let config = "--- TLP 1.3.1 ---\n+++ Configured Settings:\n";
        for incomplete in [false, true] {
            let (settings, status) = load_reports(|args| match args {
                ["-c", "-s"] if incomplete => Ok(report(config)),
                ["-c", "-s"] => bail!("unsupported combination"),
                ["-c"] => Ok(report(config)),
                ["-s"] if incomplete => Ok(report("Mode = BAT\n")),
                ["-s"] => bail!("status unavailable"),
                _ => panic!("unexpected arguments: {args:?}"),
            })
            .unwrap();
            assert_eq!(settings.stdout, config.as_bytes());
            if incomplete {
                assert_eq!(status, "Mode = BAT\nwarning\n");
            } else {
                assert_eq!(status, "--- TLP 1.3.1 ---\nstatus unavailable");
            }
        }
    }

    #[test]
    fn diagnostics_keep_both_streams_and_separate_unterminated_stdout() {
        for (stdout, stderr, expected) in [
            ("status\n", "warning\n", "status\nwarning\n"),
            ("status", "warning", "status\nwarning"),
            ("status", "", "status"),
            ("", "warning", "warning"),
        ] {
            assert_eq!(
                diagnostic_text(stdout.as_bytes(), stderr.as_bytes()),
                expected
            );
        }
    }

    #[test]
    fn patches_active_and_commented_assignments_and_adds_missing_ones() {
        let changes = Changes::from([
            ("A".into(), Override::Custom("Y".into())),
            ("B".into(), Override::Disabled),
            ("C".into(), Override::Custom("x y".into())),
        ]);
        assert_eq!(
            patch_config(
                "# keep this\nA=1\nA+=2  # keep this too\n#B=0\nOTHER=1",
                &changes,
                &HashMap::new(),
                11,
            ),
            "# keep this\nA=1\nA=\"Y\"  # keep this too\nB=\"\"\nOTHER=1\nC=\"x y\"\n"
        );
    }

    #[test]
    fn inheritance_removes_all_active_overrides_including_aliases() {
        let aliases = HashMap::from([("OLD".into(), "KEY".into())]);
        let changes = Changes::from([("KEY".into(), Override::Inherit)]);
        assert_eq!(
            patch_config("#KEY=1\r\nOLD=2\r\nKEY+=3\r\n", &changes, &aliases, 11),
            "#KEY=1\r\n#OLD=2\r\n#KEY+=3\r\n"
        );
    }

    #[test]
    fn adds_missing_profile_keys_to_a_pre_1_10_config() {
        let mut model = Model::load(true).unwrap();
        model.original = "# /etc/tlp.conf (version 1.9.1)\nTLP_ENABLE=1\n# Preserve custom settings\nUSB_AUTOSUSPEND=0\n".into();
        let changes = Changes::from([
            ("TLP_PROFILE_AC".into(), Override::Custom("BAL".into())),
            ("TLP_PROFILE_BAT".into(), Override::Custom("SAV".into())),
        ]);
        let updated = model.review(&changes).unwrap();
        assert_eq!(
            updated,
            format!(
                "{}TLP_PROFILE_AC=\"BAL\"\nTLP_PROFILE_BAT=\"SAV\"\n",
                model.original
            )
        );
    }

    #[test]
    fn legacy_profile_edits_follow_tlp_renames_without_touching_power_sources() {
        let original = "TLP_PROFILE_BAT=SAV\nCPU_BOOST_ON_BAT=1  # keep\n";
        for (version, key, renames) in [
            ("1.10.2", "CPU_BOOST_ON_BAT", ""),
            (
                "1.11.0",
                "CPU_BOOST_ON_BAL",
                "CPU_BOOST_ON_BAT CPU_BOOST_ON_BAL",
            ),
        ] {
            let model = Model::from_data(
                original.into(),
                &format!("--- TLP {version} ---\n/etc/tlp.conf L0002: {key}=\"1\"\n"),
                "",
                renames,
                String::new(),
                false,
            )
            .unwrap();
            assert_eq!(
                model.setting(key).unwrap().saved,
                Override::Custom("1".into())
            );
            assert_eq!(
                model
                    .review(&Changes::from([(key.into(), Override::Custom("0".into()))]))
                    .unwrap(),
                format!("TLP_PROFILE_BAT=SAV\n{key}=\"0\"  # keep\n")
            );
            assert_eq!(
                model
                    .review(&Changes::from([(key.into(), Override::Inherit)]))
                    .unwrap(),
                "TLP_PROFILE_BAT=SAV\n#CPU_BOOST_ON_BAT=1  # keep\n"
            );
        }
    }

    #[test]
    fn platform_profiles_use_kernel_choices_without_removing_fallback_lists() {
        let mut old = Model::from_data(
            String::new(),
            "--- TLP 1.10.2 ---",
            "",
            "",
            String::new(),
            false,
        )
        .unwrap();
        old.set_platform_profiles("(not available)");
        assert!(old.platform_profiles.is_empty());
        assert!(
            old.setting("PLATFORM_PROFILE_ON_AC")
                .unwrap()
                .options()
                .any(|v| v == "low-power")
        );
        old.set_platform_profiles("quiet balanced performance max-power\n");
        let setting = old.setting("PLATFORM_PROFILE_ON_AC").unwrap();
        assert_eq!(
            setting.options().collect::<Vec<_>>(),
            ["quiet", "balanced", "performance", "max-power"]
        );
        assert!(
            setting
                .validate(&Override::Custom("low-power".into()))
                .is_err()
        );

        let mut new = Model::load(true).unwrap();
        new.set_platform_profiles("quiet balanced performance max-power\n");
        assert_eq!(new.platform_profiles, old.platform_profiles);
        let setting = new.setting("PLATFORM_PROFILE_ON_SAV").unwrap();
        assert_eq!(setting.kind, "entry");
        assert!(
            setting
                .validate(&Override::Custom("low-power cool quiet".into()))
                .is_ok()
        );
    }

    #[test]
    fn validates_settings_before_creating_a_review() {
        let model = Model::load(true).unwrap();
        let min_freq = model.setting("CPU_SCALING_MIN_FREQ_ON_BAL").unwrap();
        assert!(
            min_freq
                .validate(&Override::Custom("400000".into()))
                .is_ok()
        );
        assert!(
            min_freq
                .validate(&Override::Custom("400MHz".into()))
                .is_err()
        );
        assert!(
            model
                .review(&Changes::from([(
                    "TLP_ENABLE".into(),
                    Override::Custom("2".into())
                )]))
                .is_err()
        );
        assert!(
            model
                .review(&Changes::from([(
                    "TLP_MSG_COLORS".into(),
                    Override::Custom("1\nTLP_ENABLE=0".into())
                )]))
                .is_err()
        );
        assert!(
            model
                .review(&Changes::from([(
                    "TLP_MSG_COLORS".into(),
                    Override::Custom("91 93 1 92".into())
                )]))
                .is_ok()
        );
        assert!(
            model
                .review(&Changes::from([(
                    "START_CHARGE_THRESH_BAT0".into(),
                    Override::Custom("101".into())
                )]))
                .is_err()
        );
    }
}

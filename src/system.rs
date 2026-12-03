use crate::config::CONFIG_PATH;
use anyhow::{Context, Result, bail, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    os::unix::fs::{MetadataExt, OpenOptionsExt, PermissionsExt, chown},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
};

const PACKAGED_WRITER: &str = "/usr/lib/tlp-ui-rs/tlp-ui-rs";
const LOCAL_WRITER: &str = "/usr/local/bin/tlp-ui-rs";
pub const SAVE_ARG: &str = "--write-system-config";
pub const DROP_IN_SAVE_ARG: &str = "--write-system-drop-in";
pub const DROP_IN_DIR: &str = "/etc/tlp.d";

#[derive(Serialize, Deserialize)]
pub struct SaveRequest {
    pub original: String,
    pub updated: String,
}

#[derive(Serialize, Deserialize)]
struct DropInSaveRequest {
    name: String,
    contents: SaveRequest,
}

pub fn system_save() -> Result<()> {
    ensure!(
        unsafe { libc::geteuid() } == 0,
        "The system writer requires administrator authorization."
    );
    let request: SaveRequest =
        serde_json::from_reader(io::stdin().lock()).context("Could not read requested changes")?;
    write_config(Path::new(CONFIG_PATH), &request)?;
    Ok(())
}

pub fn save(request: SaveRequest) -> Result<()> {
    match write_config(Path::new(CONFIG_PATH), &request) {
        Ok(()) => return Ok(()),
        Err(err)
            if err
                .downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::PermissionDenied) => {}
        Err(err) => return Err(err),
    }
    let writer = [PACKAGED_WRITER, LOCAL_WRITER]
        .into_iter()
        .find(|path| trusted_writer(path))
        .context(
            "No trusted configuration writer found. Install the Arch package or see README.md for manual installation.",
        )?;
    run_writer(writer, SAVE_ARG, &request)
}

fn trusted_writer(path: &str) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.is_file() && m.uid() == 0 && m.mode() & 0o022 == 0 && m.mode() & 0o100 != 0
    })
}

fn run_writer(writer: &str, arg: &str, request: &impl Serialize) -> Result<()> {
    let payload = serde_json::to_vec(request)?;
    let mut child = pkexec()
        .arg(writer)
        .arg(arg)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("Could not start pkexec. Make sure PolicyKit is installed")?;
    let write = child.stdin.take().expect("piped stdin").write_all(&payload);
    let result = child.wait_with_output()?;
    check_command(&result, "The configuration writer", true)?;
    write?;
    Ok(())
}

fn valid_drop_in_name(name: &str) -> bool {
    name.strip_suffix(".conf")
        .is_some_and(|stem| !stem.is_empty())
        && !name.starts_with('.')
        && !name.contains('/')
        && !name.chars().any(char::is_control)
}

fn drop_in_directory(dir: &Path) -> Result<fs::Metadata> {
    let meta = fs::symlink_metadata(dir).context("Could not inspect the drop-in directory")?;
    ensure!(
        meta.is_dir(),
        "The drop-in directory must not be a symlink."
    );
    Ok(meta)
}

fn drop_in_path(dir: &Path, name: &str) -> Result<PathBuf> {
    ensure!(
        valid_drop_in_name(name),
        "Expected a single .conf filename."
    );
    drop_in_directory(dir)?;
    let path = dir.join(name);
    ensure!(
        fs::symlink_metadata(&path)
            .context("Could not inspect the drop-in file")?
            .is_file(),
        "The drop-in must be an existing regular file (not a symlink)."
    );
    Ok(path)
}

fn list_drop_ins(dir: &Path) -> Result<Vec<String>> {
    if let Err(err) = drop_in_directory(dir) {
        if err
            .downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::NotFound)
        {
            return Ok(Vec::new());
        }
        return Err(err);
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(dir).context("Could not list drop-in files")? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && let Ok(name) = entry.file_name().into_string()
            && valid_drop_in_name(&name)
        {
            names.push(name);
        }
    }
    names.sort();
    Ok(names)
}

pub fn drop_in_names() -> Result<Vec<String>> {
    list_drop_ins(Path::new(DROP_IN_DIR))
}

pub fn read_drop_in(name: &str) -> Result<String> {
    let path = drop_in_path(Path::new(DROP_IN_DIR), name)?;
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(path)
        .context("Could not open the drop-in file")?;
    ensure!(
        file.metadata()?.is_file(),
        "The drop-in must be a regular file."
    );
    let mut text = String::new();
    file.read_to_string(&mut text)
        .context("Could not read the drop-in as UTF-8 text")?;
    Ok(text)
}

impl DropInSaveRequest {
    fn write(&self, dir: &Path, owner: u32) -> Result<()> {
        // Non-administrators must not be able to replace directory entries between
        // the symlink checks and the atomic rename.
        let meta = drop_in_directory(dir)?;
        ensure!(
            meta.uid() == owner && meta.mode() & 0o022 == 0,
            "The drop-in directory must be root-owned and not group- or world-writable."
        );
        write_config(&drop_in_path(dir, &self.name)?, &self.contents)
    }
}

pub fn system_save_drop_in() -> Result<()> {
    ensure!(
        unsafe { libc::geteuid() } == 0,
        "The system writer requires administrator authorization."
    );
    let request: DropInSaveRequest = serde_json::from_reader(io::stdin().lock())
        .context("Could not read requested drop-in changes")?;
    request.write(Path::new(DROP_IN_DIR), 0)
}

pub fn save_drop_in(name: String, contents: SaveRequest) -> Result<()> {
    ensure!(
        trusted_writer(PACKAGED_WRITER),
        "Install an up-to-date Arch package to save drop-in files. The manual writer only supports /etc/tlp.conf."
    );
    run_writer(
        PACKAGED_WRITER,
        DROP_IN_SAVE_ARG,
        &DropInSaveRequest { name, contents },
    )
}

pub fn apply_saved() -> Result<String> {
    let tlp = ["/usr/bin/tlp", "/usr/sbin/tlp"]
        .into_iter()
        .find(|bin| Path::new(bin).is_file())
        .context("Cannot find tlp in /usr/bin or /usr/sbin")?;
    let output = pkexec()
        .arg(tlp)
        .arg("start")
        .output()
        .context("Could not start pkexec. Make sure PolicyKit is installed")?;
    check_command(&output, "tlp start", true)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok(format!("{}{}", stdout, stderr).trim().to_owned())
}

pub fn pkexec() -> Command {
    let mut command = Command::new("/usr/bin/pkexec");
    command.arg("--disable-internal-agent").env("LC_ALL", "C");
    command
}

pub fn check_command(output: &Output, program: &str, elevated: bool) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if stderr.trim().is_empty() {
        stdout.trim()
    } else {
        stderr.trim()
    };
    if elevated {
        match output.status.code() {
            Some(126) => bail!("Administrator authorization was cancelled. Try again when ready."),
            Some(127)
                if detail
                    .to_ascii_lowercase()
                    .contains("no authentication agent") =>
            {
                bail!(
                    "No PolicyKit authentication agent is running. Install or start one in your desktop session, then try again."
                );
            }
            Some(127) => {
                bail!(
                    "Administrator authorization failed. Check that PolicyKit and its desktop authentication agent are running and that your account can authorize this action.\n{detail}"
                );
            }
            _ => {}
        }
    }
    if detail.is_empty() {
        bail!("{program} did not complete ({}).", output.status);
    }
    bail!("{detail}");
}

fn write_config(path: &Path, request: &SaveRequest) -> Result<()> {
    let parent = path.parent().context("Configuration path has no parent")?;
    let meta = fs::symlink_metadata(path).context("Could not inspect the configuration file")?;
    ensure!(
        meta.is_file(),
        "The configuration must be a regular file (not a symlink)."
    );
    let check_snapshot = || -> Result<()> {
        ensure!(
            fs::read_to_string(path)? == request.original,
            "The file changed on disk. Reload before saving."
        );
        Ok(())
    };
    check_snapshot()?;
    let mut tmp = tempfile::Builder::new()
        .prefix(".tlp-ui-")
        .tempfile_in(parent)
        .context("Could not create a temporary configuration file")?;
    tmp.write_all(request.updated.as_bytes())?;
    let tmp_meta = tmp.as_file().metadata()?;
    if (tmp_meta.uid(), tmp_meta.gid()) != (meta.uid(), meta.gid()) {
        chown(tmp.path(), Some(meta.uid()), Some(meta.gid()))?;
    }
    tmp.as_file()
        .set_permissions(fs::Permissions::from_mode(meta.mode() & 0o777))?;
    tmp.as_file().sync_all()?;
    check_snapshot()?;
    tmp.persist(path)
        .map_err(|e| e.error)
        .context("Could not replace the configuration file")?;
    Ok(())
}

pub struct Device {
    pub value: String,
    pub label: String,
}

pub fn devices(kind: &str) -> Vec<Device> {
    let dir = match kind {
        "usblist" => "/sys/bus/usb/devices",
        "pcilist" => "/sys/bus/pci/devices",
        "disklist" => "/sys/block",
        _ => return Vec::new(),
    };
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut devices: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let name = entry.file_name().into_string().ok()?;
            let field = |attr| {
                fs::read_to_string(path.join(attr))
                    .ok()
                    .map(|s| s.trim().to_owned())
            };
            let (value, label) = match kind {
                "usblist" => (
                    format!("{}:{}", field("idVendor")?, field("idProduct")?),
                    field("product").unwrap_or_else(|| name.clone()),
                ),
                "pcilist" => (
                    name.strip_prefix("0000:").unwrap_or(&name).to_owned(),
                    format!(
                        "PCI {}:{}",
                        field("vendor")?.trim_start_matches("0x"),
                        field("device")?.trim_start_matches("0x")
                    ),
                ),
                _ => (name, field("device/model")?),
            };
            Some(Device { value, label })
        })
        .collect();
    devices.sort_by(|a, b| a.value.cmp(&b.value));
    devices.dedup_by(|a, b| a.value == b.value);
    devices
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphical_authorization_failures_are_actionable() {
        use std::{ffi::OsStr, os::unix::process::ExitStatusExt};
        assert_eq!(
            pkexec().get_args().next(),
            Some(OsStr::new("--disable-internal-agent"))
        );
        let failure = |code, stderr: &str| {
            check_command(
                &Output {
                    status: std::process::ExitStatus::from_raw(code << 8),
                    stdout: Vec::new(),
                    stderr: stderr.as_bytes().to_vec(),
                },
                "The configuration writer",
                true,
            )
            .unwrap_err()
            .to_string()
        };
        assert!(failure(126, "").contains("cancelled"));
        assert!(failure(127, "No authentication agent found.").contains("Install or start one"));
        assert!(failure(127, "Denied").contains("Denied"));
        assert_eq!(
            failure(1, "The file changed on disk."),
            "The file changed on disk."
        );
    }

    #[test]
    fn writer_checks_snapshot_and_keeps_permissions() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tlp.conf");
        fs::write(&path, "old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).unwrap();
        let request = SaveRequest {
            original: "old".into(),
            updated: "new".into(),
        };
        write_config(&path, &request).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert_eq!(fs::metadata(&path).unwrap().mode() & 0o777, 0o640);
        assert!(write_config(&path, &request).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
    }

    #[test]
    fn drop_in_names_are_literal_and_listing_skips_non_config_files() {
        for name in [
            ".conf",
            "../extra.conf",
            "/etc/tlp.conf",
            "./extra.conf",
            "dir/extra.conf",
            "readme",
            "x\n.conf",
            "x\0.conf",
        ] {
            assert!(!valid_drop_in_name(name), "accepted {name:?}");
        }
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("90 extra.conf"), "old").unwrap();
        fs::write(dir.path().join("10-base.conf"), "old").unwrap();
        fs::write(dir.path().join("README"), "old").unwrap();
        fs::write(dir.path().join(".hidden.conf"), "old").unwrap();
        fs::create_dir(dir.path().join("dir.conf")).unwrap();
        std::os::unix::fs::symlink("10-base.conf", dir.path().join("symlink.conf")).unwrap();
        assert_eq!(
            list_drop_ins(dir.path()).unwrap(),
            ["10-base.conf", "90 extra.conf"]
        );
    }

    #[test]
    fn drop_in_writer_replaces_an_existing_snapshot_only() {
        let parent = tempfile::tempdir().unwrap();
        let dir = parent.path().join("tlp.d");
        fs::create_dir(&dir).unwrap();
        let file = dir.join("10-local.conf");
        let owner = fs::metadata(&dir).unwrap().uid();
        let mut request = DropInSaveRequest {
            name: "10-local.conf".into(),
            contents: SaveRequest {
                original: "old\n".into(),
                updated: "new\n".into(),
            },
        };
        assert!(request.write(&dir, owner).is_err());
        assert!(!file.exists());
        fs::write(&file, "old\n").unwrap();
        fs::set_permissions(&file, fs::Permissions::from_mode(0o640)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o770)).unwrap();
        assert!(request.write(&dir, owner).is_err());
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        let file_link = dir.join("20-link.conf");
        std::os::unix::fs::symlink(&file, &file_link).unwrap();
        request.name = "20-link.conf".into();
        assert!(request.write(&dir, owner).is_err());
        request.name = "10-local.conf".into();
        let dir_link = parent.path().join("tlp-link.d");
        std::os::unix::fs::symlink(&dir, &dir_link).unwrap();
        assert!(list_drop_ins(&dir_link).is_err());
        assert!(request.write(&dir_link, owner).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "old\n");
        let before = fs::metadata(&file).unwrap();
        request.write(&dir, owner).unwrap();
        let after = fs::metadata(&file).unwrap();
        assert_eq!(
            (after.uid(), after.gid(), after.mode()),
            (before.uid(), before.gid(), before.mode())
        );
        assert_ne!(after.ino(), before.ino());
        assert!(request.write(&dir, owner).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "new\n");
    }

    #[test]
    fn writer_refuses_symlinks() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("target");
        let link = dir.path().join("link");
        fs::write(&target, "old").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(
            write_config(
                &link,
                &SaveRequest {
                    original: "old".into(),
                    updated: "new".into()
                }
            )
            .is_err()
        );
        assert_eq!(fs::read_to_string(target).unwrap(), "old");
    }
}

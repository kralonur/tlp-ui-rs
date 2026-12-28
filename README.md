# TLP UI

Manage your Linux laptop's [TLP](https://linrunner.de/tlp/) power settings
on Wayland or X11. The available settings match your TLP version: stable
releases from 1.3 through 1.11 or the `1.12.0-alpha.0` preview.

**[Download for Linux](https://github.com/kralonur/tlp-ui-rs/releases/latest)** · [Try the demo](#try-the-demo) · [Install](#install) · [Troubleshooting](#troubleshooting)

<p align="center">
  <a href="docs/images/settings.png">
    <img src="docs/images/settings.png" width="760"
      alt="TLP UI in demo mode showing Performance when plugged in and Balanced on battery. Both settings come from TLP defaults.">
  </a>
</p>

## Main features

- **Power profiles:** Set different profiles for AC and battery power (TLP 1.10+).
- **Battery care:** Check which charge limits your laptop supports and set them in TLP.
- **Configuration review:** Trace each setting to its source and preview the
  changes to `/etc/tlp.conf` before saving.
- **Diagnostics:** Run `tlp-stat` reports for the processor, battery or power supply.
- **Demo mode:** Try edits on sample settings without installing TLP or saving changes.

## Download

The prebuilt app requires **x86-64 Linux with glibc 2.39 or newer**.
On Arch Linux, you can [install from the AUR](#install) instead.

Download the `.tar.gz` archive and matching `.sha256` file from the
[latest release](https://github.com/kralonur/tlp-ui-rs/releases/latest).
In a directory containing just that pair, verify the download:

```sh
sha256sum -c tlp-ui-rs-v*-x86_64-unknown-linux-gnu.sha256
```

If the check prints `OK`, unpack the archive:

```sh
tar -xzf tlp-ui-rs-v*-x86_64-unknown-linux-gnu.tar.gz
cd tlp-ui-rs-v*-x86_64-unknown-linux-gnu
```

### Try the demo

Try a change without installing TLP or entering a password. Demo mode uses
sample TLP 1.11 settings and can't save or apply changes.

From the [unpacked directory](#download), run `./tlp-ui-rs --demo`. If
already installed, run `tlp-ui-rs --demo`.

1. In **Power & profiles**, change **Profile on battery** from **Balanced**
   to **Power saver**. The setting now says **Unsaved edit**.
2. Press **Ctrl+S** to review the diff. Look for `TLP_PROFILE_BAT="SAV"`.
3. Choose **Back to settings**, then **Undo** next to the profile. The
   original value returns and the footer shows **No pending changes**.

## Install

To edit your laptop's settings, install TLP, polkit and a graphical polkit
agent. GNOME and KDE Plasma normally provide an agent. On a standalone
compositor or window manager, start one in your session.

Choose one installation method:

- **Release archive:** Run `sudo ./install.sh` in the [unpacked directory](#download).
  This installs the app in `/usr/local/bin` and adds a menu entry.
- **Arch Linux:** Install [tlp-ui-rs-bin](https://aur.archlinux.org/packages/tlp-ui-rs-bin)
  from the AUR for the prebuilt app, or [tlp-ui-rs](https://aur.archlinux.org/packages/tlp-ui-rs)
  to build the package from source.
- **Source checkout:** [Build and install with Rust](#build-from-source).

Open **TLP UI** from your app menu or run `tlp-ui-rs` as your normal user.
**Don't launch the app with sudo.** When a write needs administrator access,
polkit asks for authorization and runs the installed, root-owned copy as
the configuration writer.

To remove a manual install, run the same installer with `--uninstall`
(for example, `sudo ./install.sh --uninstall`). This leaves your TLP
configuration intact. For an AUR package, use your package manager instead.

## Usage

### Find and change a setting

Press **Ctrl+F** and try `processor boost balanced`. Search matches labels,
categories, help text and profile names. Older keys from TLP's `rename.conf`
work too: on TLP 1.11, `CPU_BOOST_ON_BAT` finds `CPU_BOOST_ON_BAL`.

Use the switch or menu next to a setting. For numbers and text, click the
value box or **Set value…** and type a value. **Undo** discards just that
edit. **Reset** schedules removal of a saved override; you can undo that too.

### Save or apply changes

**Ctrl+S** opens **Review changes**. It doesn't save anything by itself.

| Action | What happens |
| --- | --- |
| **Back to settings** | Keep editing without writing to disk. |
| **Save only** | Write `/etc/tlp.conf` without applying the new settings. |
| **Save & apply** | Save first, then run `tlp start`. You may see two authorization prompts. |
| **Apply saved settings** | Run `tlp start` on the configuration already on disk and leave manual profile mode. Save or discard pending edits first. |

If you cancel the save prompt, your edits stay pending. If you cancel the
apply prompt **after saving**, the file has already changed. Choose
**Apply saved settings** in the toolbar when you're ready.

### Where values come from

The badge under a setting describes its source, not necessarily what TLP is
applying right now.

| Badge | Meaning |
|---|---|
| **TLP default** | TLP uses its built-in default. |
| **Not set** | No value. TLP leaves this hardware setting alone. |
| **Drop-in** | Set in a file under `/etc/tlp.d/`. |
| **Saved override** | Set in `/etc/tlp.conf`. |
| **Unsaved edit** / **Reset on save** | Your pending change, not on disk yet. |

### Advanced options

Click the **Advanced** chevron under a setting to see its help and three ways
to set it:

- **Use default or drop-in** removes your entry, same as **Reset**.
- **Set a custom value** uses the value you type.
- **Set a blank value** writes `KEY=""`. Blank isn't the same as **Not set**
  and doesn't necessarily mean off.

If TLP combined `+=` assignments, **Advanced** lists each contribution in
order. A custom value replaces the combined value; **Reset** removes only your
local override.

### Pages

- **Power & profiles:** with a running `tlp-pd` and a compatible `tlpctl`, you
  can switch live profiles without a password prompt. This doesn't change the
  saved defaults. **Apply saved settings** leaves manual mode.
- **Processor:** governor, energy preference, and platform-profile choices come
  from what Linux reports. On supported hardware, **Custom EPP…** accepts 0 to
  255. This needs Intel HWP (Linux 5.9+, TLP 1.4+) or active AMD P-State
  (Linux 7.1+, TLP 1.6+).
- **Battery:** **Check battery support (admin)** shows the charge controls TLP
  confirms for your laptop. Discharge and recalibration give you a terminal
  command, so you can watch progress and cancel with Ctrl+C.
- **Storage:** find stable drive IDs with `tlp diskid`. Per-drive values follow
  the order in `DISK_DEVICES`.
- **Diagnostics:** focused `tlp-stat` reports. **Drop-in files** lets you edit
  an existing `/etc/tlp.d/*.conf`. TLP reads `/etc/tlp.conf` after the
  drop-ins, so a value there overrides them.

### Keyboard shortcuts

| Keys | Action |
|---|---|
| Ctrl+F | Search all settings, selecting any previous search text |
| Esc in search | Clear the search and return to the selected category |
| Ctrl+S | Review changes |
| Ctrl+Q | Quit (asks first if you have unsaved edits) |

## Troubleshooting

- **No password prompt:** Check that a graphical polkit agent is running in
  your desktop session.
- **No trusted configuration writer found:** [Install the app](#install).
  Running a copy from your downloads or build directory isn't enough for
  privileged writes.
- **The file changed on disk:** Note your pending edits before choosing
  **Reload**. Reloading discards them, so make those changes again against
  the latest file.
- **Wrong GPU on a hybrid laptop:** Set `ZED_DEVICE_ID` to the four-digit PCI
  device ID shown after the colon in `lspci -nn`.

[Report an issue](https://github.com/kralonur/tlp-ui-rs/issues) · [TLP settings reference](https://linrunner.de/tlp/settings/index.html)

## Development

TLP UI is written in Rust with [GPUI](https://gpui.rs/).

### Build from source

Use stable Rust and the native development libraries listed in the
[Linux build workflow](.github/workflows/release.yml). From the repository root:

```sh
cargo build --release --locked
sudo packaging/install.sh
```

To try the [demo](#try-the-demo) from source without installing, run
`cargo run --release --locked -- --demo`.

### Run the checks

```sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

The [settings catalog](src/config/catalog.rs) determines which controls
appear for each TLP version. Live values and defaults come from the
installed TLP.

<details>
<summary><strong>For maintainers: publish a release or correct its notes</strong></summary>

### Publishing a release

In the version PR, update `Cargo.toml` and `Cargo.lock` and write
[`release-notes/<tag>.md`](release-notes/) with the exact tag, for example
`release-notes/v0.3.0.md` or `release-notes/v0.3.0-beta.1.md`. Describe the
changes for users. Leave downloads and checksums in Assets and report only
tests already completed. Check the code, issues and replies. Beside each
change, credit external contributors with `@username`, explain how their
reports, tests, research, suggestions, documentation or code helped, and
link to the issue, comment or pull request. No merged pull request is required
for credit. Exclude maintainers, bots and casual commenters. GitHub generates
the contributor list.

The [notes check](.github/workflows/check-release-notes.yml) runs on release
PRs and again on the tag. Notes must be nonblank, under 10,000 characters and
free of template placeholders. End with a full changelog link to the exact
tag (full history for a first release). The publisher uses the tag as the title
and the validated Markdown from that commit as the body. Missing or invalid
notes block publication. There is no generated fallback.

After merging, tag the reviewed commit on `main` with `v` followed by the
package version. Pushing the tag starts the [release workflow](.github/workflows/release.yml).
It builds and verifies the Linux package before publication. A suffix such
as `-beta.1` marks a prerelease, never Latest.

### Correcting published release notes

Edit the existing Markdown file in a pull request. On a push to `main`, the
[sync workflow](.github/workflows/release-notes.yml) updates only the matching
published release body. It skips drafts, missing releases and descriptions
that already match. Adding, renaming or deleting files does nothing to releases.

If a direct GitHub edit conflicts with a correction, first merge the live
description into the file unchanged. Then submit the correction in a separate
pull request. After synchronization, check both the individual release and
the releases list for formatting, credits, links and the final changelog.

</details>

## Acknowledgements

Inspired by [TLPUI](https://github.com/d4nj1/TLPUI). Icons
from [Lucide](https://lucide.dev/).

## License

This project's code, catalog, and app icon are dual-licensed under either
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option
(`MIT OR Apache-2.0`). Bundled Lucide icons keep their
[original licenses](data/icons/LICENSE). See
[upstream references](data/UPSTREAM.md).

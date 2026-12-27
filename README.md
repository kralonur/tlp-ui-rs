# tlp-ui-rs

A desktop app for changing [TLP](https://linrunner.de/tlp/) power settings
on Linux laptops. Instead of editing `/etc/tlp.conf` by hand, you pick values
from switches and menus, check the diff, and save. Works with TLP 1.3 to 1.11
and the `1.12.0-alpha.0` preview.

<p align="center">
  <img src="docs/images/settings.png" width="600"
    alt="TLP UI showing the Power & profiles page with TLP enabled, profile switches, and source badges">
</p>

- **Every setting your TLP version supports**, grouped by topic and searchable
  with **Ctrl+F**.
- **See where each value comes from:** a TLP default, a drop-in file, or your
  own setting.
- **Review before saving:** every edit is shown as a diff first. Nothing is
  written until you confirm.
- **Native Wayland and X11 app** written in Rust with
  [GPUI](https://www.gpui.rs/).

## Install

You need TLP, polkit, and a graphical polkit agent for the password prompt.
KDE Plasma and GNOME include one. On standalone Wayland compositors or window
managers, start one yourself.

### Download

Grab the `x86_64-unknown-linux-gnu` archive from the
[latest release](../../releases/latest), then:

```sh
tar -xzf tlp-ui-rs-v*-x86_64-unknown-linux-gnu.tar.gz
cd tlp-ui-rs-v*-x86_64-unknown-linux-gnu
sudo ./install.sh
```

This puts the app in `/usr/local/bin` with a menu entry. Open **TLP UI** from
your app menu, or run `tlp-ui-rs` as your normal user, without `sudo`. The
root-owned copy is what lets the app save `/etc/tlp.conf`: when you approve the
password prompt, it runs as the config writer.

**To remove it:** `sudo ./install.sh --uninstall`. Your TLP configuration stays
as it is.

### Build from source

```sh
cargo build --release --locked
sudo packaging/install.sh
```

To try the app without TLP or write access, run demo mode. It uses sample data
and never saves anything:

```sh
cargo run --release --locked -- --demo
```

## Usage

1. Open **Power & profiles** to turn TLP on or off and choose profiles for
   charger and battery use. Other categories are in the sidebar.
2. Use the switch or menu next to a setting. For numbers and text, click the
   value box (or **Set value…**) and type a value. Your change is marked
   **Unsaved edit**. Choose **Undo** to discard just that change. **Reset**
   on a saved override schedules its removal; you can undo that too.
3. Click **Review changes** (**Ctrl+S**) and check the diff. **Save only**
   writes `/etc/tlp.conf`. **Save & apply** also runs `tlp start`, so you may
   see two password prompts. If you cancel a prompt, your edits stay pending.

**Apply saved settings** in the top bar applies the config on disk, even with
no unsaved edits.

The badge under each value shows where it comes from:

| Badge | Meaning |
|---|---|
| **TLP default** | TLP uses its built-in default. |
| **Not set** | No value. TLP leaves this hardware setting alone. |
| **Drop-in** | Set in a file under `/etc/tlp.d/`. |
| **Saved override** | Set in `/etc/tlp.conf`. |
| **Unsaved edit** / **Reset on save** | Your pending change, not on disk yet. |

Saved badges describe the config on disk, not what TLP is applying right now.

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

| Keys | Action |
|---|---|
| Ctrl+F | Search all settings, selecting any previous search text |
| Esc in search | Clear the search and return to the selected category |
| Ctrl+S | Review changes |
| Ctrl+Q | Quit (asks first if you have unsaved edits) |

Search matches setting names, help text, categories, and profile labels. For
example, try `processor boost balanced`. Older names from TLP’s `rename.conf`
also work: on TLP 1.11, `CPU_BOOST_ON_BAT` finds `CPU_BOOST_ON_BAL`.

### Troubleshooting

- **No password prompt appears:** check that a graphical polkit agent is
  running in your session.
- **Save is refused:** the file changed on disk after the app read it. Click
  **Reload** and make your edit again.
- **Wrong GPU on a hybrid laptop:** set `ZED_DEVICE_ID` to the four-digit PCI
  device ID shown after the colon in `lspci -nn`.

## Development

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
```

The settings catalog in [`src/config/catalog.rs`](src/config/catalog.rs)
decides which controls to show for each TLP version. Live values and defaults
come from the installed TLP. See the
[TLP settings reference](https://linrunner.de/tlp/settings/index.html) for what
each setting does.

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

## Acknowledgements

Inspired by [TLPUI](https://github.com/d4nj1/TLPUI). Icons
from [Lucide](https://lucide.dev/).

## License

This project's code, catalog, and app icon are dual-licensed under either
[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option
(`MIT OR Apache-2.0`). Bundled Lucide icons keep their
[original licenses](data/icons/LICENSE). See
[upstream references](data/UPSTREAM.md).

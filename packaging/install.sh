#!/bin/sh
# Installs TLP UI system-wide. The binary must be root-owned in
# /usr/local/bin: the app runs that copy through pkexec to save /etc/tlp.conf.
set -eu

case "${1:-}" in
    '') action=install ;;
    --uninstall) action=uninstall ;;
    -h|--help) printf 'Usage: sudo %s [--uninstall]\n' "$0"; exit 0 ;;
    *) printf 'Unknown argument: %s\n' "$1" >&2; exit 2 ;;
esac
[ "$(id -u)" -eq 0 ] || { printf 'Run with sudo.\n' >&2; exit 1; }

src=$(CDPATH= cd -P "$(dirname "$0")" && pwd)
# Release archive: everything sits beside this script. Source checkout:
# use the release build and the icon from data/.
app=$src/tlp-ui-rs; [ -f "$app" ] || app=$src/../target/release/tlp-ui-rs
svg=$src/io.github.tlp_ui_rs.svg; [ -f "$svg" ] || svg=$src/../data/io.github.tlp_ui_rs.svg
bin=/usr/local/bin/tlp-ui-rs
desktop=/usr/local/share/applications/io.github.tlp_ui_rs.desktop
icon=/usr/local/share/icons/hicolor/scalable/apps/io.github.tlp_ui_rs.svg

if [ "$action" = uninstall ]; then
    rm -f "$bin" "$desktop" "$icon"
    printf 'Removed TLP UI. Your TLP configuration is unchanged.\n'
else
    [ -f "$app" ] || { printf 'Build it first: cargo build --release --locked\n' >&2; exit 1; }
    install -D -o root -g root -m 0755 "$app" "$bin"
    install -D -o root -g root -m 0644 "$src/io.github.tlp_ui_rs.desktop" "$desktop"
    install -D -o root -g root -m 0644 "$svg" "$icon"
    printf 'Installed %s. Open "TLP UI" from your app menu.\n' "$bin"
fi
if command -v update-desktop-database >/dev/null 2>&1; then
    update-desktop-database -q /usr/local/share/applications || true
fi

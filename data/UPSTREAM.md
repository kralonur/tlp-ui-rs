# Upstream references and third-party assets

- [TLP](https://github.com/linrunner/TLP) is an external program. The editor
  invokes the system installation and does not distribute TLP's code, config
  templates, or documentation. The editor's catalog uses TLP's public
  configuration interface: parameter names, accepted values, and version
  availability. Its interface metadata and explanatory text live in
  `src/config/catalog.rs`. The catalog was checked against TLP release tags
  `1.3.1`, `1.4.0`, `1.5.0`, `1.6.1`, `1.7.0`, `1.8.0`, `1.9.1`, `1.10.2`,
  `1.11.0`, and preview commit `231b6b1`. It includes still-active options such
  as battery backend switches listed outside the installed config template.
  The [1.11.0 release](https://github.com/linrunner/TLP/releases/tag/1.11.0)
  has 138 keys in [tlp.conf.in](https://github.com/linrunner/TLP/blob/1.11.0/tlp.conf.in).
  The editor also supports `NATACPI_ENABLE`, `TPSMAPI_ENABLE` and the deprecated
  `TLP_PERSISTENT_DEFAULT`. Profile renames come from the installed
  [rename.conf](https://github.com/linrunner/TLP/blob/1.11.0/rename.conf).
  See [USB settings](https://linrunner.de/tlp/settings/usb.html) for the new
  serial adapter exclusion.
- [TLPUI](https://github.com/d4nj1/TLPUI) was a behavior and design reference. Its
  YAML schemas, reference configs, and app logo are not included.
- The icons under `data/icons/` are from [Lucide 0.577.0](https://github.com/lucide-icons/lucide/tree/0.577.0/icons).
  See `data/icons/LICENSE` for the ISC and Feather MIT notices.

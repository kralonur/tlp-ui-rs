use gpui::{AssetSource, Result, SharedString};
use gpui_component::IconNamed;
use std::borrow::Cow;

pub struct Assets;

macro_rules! lucide_icons {
    ($($icon:ident => $file:literal),+ $(,)?) => {
        pub enum Glyph {
            $($icon,)+
        }

        impl IconNamed for Glyph {
            fn path(self) -> SharedString {
                match self {
                    $(Self::$icon => concat!("tlp-icons/", $file, ".svg"),)+
                }.into()
            }
        }

        const ICONS: &[(&str, &[u8])] = &[
            $((concat!("tlp-icons/", $file, ".svg"), include_bytes!(concat!("../data/icons/", $file, ".svg"))),)+
        ];
    };
}

lucide_icons! {
    Zap => "zap",
    Volume => "volume-2",
    Drive => "hard-drive",
    Gpu => "gpu",
    Wifi => "wifi",
    CircuitBoard => "circuit-board",
    Cpu => "cpu",
    Radio => "radio",
    RadioTower => "radio-tower",
    Usb => "usb",
    Battery => "battery-charging",
    Reload => "refresh-cw",
    Review => "file-search",
    Apply => "play",
    Save => "save",
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ICONS.iter().find(|(name, _)| *name == path) {
            Some((_, svg)) => Ok(Some(Cow::Borrowed(svg))),
            None => gpui_component_assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut assets = gpui_component_assets::Assets.list(path)?;
        assets.extend(
            ICONS
                .iter()
                .filter(|(name, _)| name.starts_with(path))
                .map(|(name, _)| (*name).into()),
        );
        Ok(assets)
    }
}

mod config;
mod hardware;
mod icons;
mod runtime;
mod system;
mod ui;

use gpui_kit::component::Root;
use gpui_kit::{
    App, AppContext, Bounds, KeyBinding, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

fn main() -> anyhow::Result<()> {
    let demo = match std::env::args().nth(1).as_deref() {
        Some(system::SAVE_ARG) => return system::system_save(),
        Some(system::DROP_IN_SAVE_ARG) => return system::system_save_drop_in(),
        Some("--demo") => true,
        Some("--help" | "-h") => {
            println!("TLP UI — power management settings\n\nUsage: tlp-ui-rs [--demo]");
            return Ok(());
        }
        Some(other) => anyhow::bail!("Unknown option: {other}"),
        None => false,
    };
    gpui_kit::application()
        .with_assets(icons::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::component::init(cx);
            ui::init_theme(cx);
            cx.bind_keys([
                KeyBinding::new("ctrl-f", ui::Find, Some("TlpUi")),
                KeyBinding::new("ctrl-s", ui::Review, Some("TlpUi")),
                KeyBinding::new("ctrl-q", ui::Close, Some("TlpUi")),
            ]);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            let bounds = Bounds::centered(None, size(px(1100.), px(790.)), cx);
            cx.open_window(
                WindowOptions {
                    titlebar: Some(TitlebarOptions {
                        title: Some("TLP UI".into()),
                        ..Default::default()
                    }),
                    app_id: Some("io.github.tlp_ui_rs".into()),
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(820.), px(540.))),
                    ..Default::default()
                },
                |window, cx| {
                    let app = cx.new(|cx| ui::TlpUi::new(demo, window, cx));
                    let weak = app.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        weak.update(cx, |app, cx| app.may_close(window, cx))
                            .unwrap_or(true)
                    });
                    cx.new(|cx| Root::new(app, window, cx))
                },
            )
            .expect("could not open TLP UI window");
            cx.activate(true);
        });
    Ok(())
}

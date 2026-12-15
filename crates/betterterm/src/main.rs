#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! betterterm: a terminal built with GPUI, an add-on of rustyfiles.

mod app;
mod args;
mod defterm;
mod glass;
mod i18n_tr;
mod items;
mod keys;
mod palette;
mod settings_page;
mod shells;
mod state;
mod update;

use std::sync::OnceLock;
use std::time::Duration;

use futures::StreamExt as _;
use gpui_kit::component::TitleBar;
use gpui_kit::*;
use better_ui::look::{self, ThemePref};
use crate::state::State;

/// The `--lang` rustyfiles started us with (the language setting's "Automatic" falls back to it).
pub static LANG_ARG: OnceLock<Option<String>> = OnceLock::new();

const FONTS: [&[u8]; 4] = [
    include_bytes!("../assets/fonts/BetterSans-Regular.ttf"),
    include_bytes!("../assets/fonts/BetterSans-Medium.ttf"),
    include_bytes!("../assets/fonts/BetterSans-SemiBold.ttf"),
    include_bytes!("../assets/fonts/BetterSans-Bold.ttf"),
];

/// gpui-kit's icon catalogue plus betterterm's own logo (`betterterm/icon.svg`).
struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> anyhow::Result<Option<std::borrow::Cow<'static, [u8]>>> {
        match path {
            app::LOGO_ICON => Ok(Some(include_bytes!("../assets/icon.svg").as_slice().into())),
            _ => gpui_kit::assets::AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> anyhow::Result<Vec<SharedString>> {
        gpui_kit::assets::AllAssets.list(path)
    }
}

fn main() {
    // Velopack's install hooks, and a downloaded update applied before anything opens (see update.rs)
    update::startup();
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
    let args = args::parse(std::env::args().skip(1));
    let theme_arg = args.theme.as_deref().map(ThemePref::from_setting);
    // rustyfiles' and betterterm's settings, the theme folder and the accent: small files read once before the window
    // opens, so its first frame is already in the right colours; a thread keeps them live after that.
    let first = look::watch::read_now(theme_arg);
    better_ui::i18n::init(Some(&first.settings.language), args.lang.as_deref());
    better_ui::i18n::add_turkish(i18n_tr::TR);
    let _ = LANG_ARG.set(args.lang.clone());
    // rustyfiles' "open in betterterm" passes a folder: a fresh window there; else the last layout comes back
    let start = match args.cwd.clone() {
        Some(cwd) => app::Start::Folder(Some(cwd)),
        None => app::Start::Restore,
    };
    // an update moved the exe: point the registered class at the new path
    defterm::ensure_registration();
    // a running copy receives consoles handed over to it; a copy COM started registers before the
    // activation call that follows, then opens a window only when a console arrives. The queue
    // holds them until a tab can take them.
    #[allow(unused_mut)]
    let (handoff_tx, mut handoff_rx) = futures::channel::mpsc::unbounded::<(better_term::Pty, Option<String>)>();
    // register the handoff class before COM's activation call can arrive
    defterm::listen(handoff_tx);

    gpui_kit::application().with_assets(Assets).run(move |cx| {
        // Better Sans (Cal Sans UI, renamed), embedded so it need not be installed
        if let Err(e) = cx.text_system().add_fonts(FONTS.iter().map(|f| std::borrow::Cow::Borrowed(*f)).collect()) {
            log::warn!("embedded fonts: {e}");
        }
        gpui_kit::init(cx);
        better_ui::theme::init(&first, look::is_dark(cx.window_appearance()), cx);
        better_zed::init(cx);
        shells::init(cx);
        keys::bind_keys(cx);
        palette::bind_keys(cx);
        cx.on_action(|_: &keys::Quit, cx| cx.quit());

        let mut updates = look::watch::watch(theme_arg, first.clone());
        cx.spawn(async move |cx| {
            while let Some(update) = updates.next().await {
                cx.update(|cx| better_ui::theme::apply_update(update, cx));
            }
        })
        .detach();

        // several windows may be open; the app ends with the last one
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        #[cfg(windows)]
        {
            cx.spawn(async move |cx| {
                while let Some((pty, title)) = handoff_rx.next().await {
                    cx.update(|cx| open_handoff_window(title, pty, cx));
                }
            })
            .detach();
        }
        #[cfg(not(windows))]
        let _ = handoff_rx;
        if args.handoff {
            // a stray `-Embedding` must not leave a windowless process: without a console, open the
            // usual window after a few seconds
            cx.spawn(async move |cx| {
                cx.background_executor().timer(Duration::from_secs(4)).await;
                // a console that arrived in the meantime already opened a window
                cx.update(|cx| {
                    if cx.windows().is_empty() {
                        open_main_window(app::Start::Restore, cx);
                    }
                });
            })
            .detach();
        } else {
            open_main_window(start, cx);
        }
        cx.activate(true);
        update::check_in_background();
    });
}

/// Opens a main window: where the last one was (if that place is still on a screen), else centred.
pub fn open_main_window(start: app::Start, cx: &mut App) {
    open_window_at(start, state::State::load(), None, cx);
}

/// Opens a window whose first terminal takes over a console Windows handed over (see `defterm`).
#[cfg(windows)]
pub fn open_handoff_window(title: Option<String>, pty: better_term::Pty, cx: &mut App) {
    open_window_at(app::Start::Folder(None), state::State::default(), Some((pty, title)), cx);
}

fn open_window_at(start: app::Start, state: State, handoff: Option<(better_term::Pty, Option<String>)>, cx: &mut App) {
    let saved = state;
    let screens: Vec<state::Rect> = cx
        .displays()
        .iter()
        .map(|d| {
            let b = d.bounds();
            state::Rect {
                x: f32::from(b.origin.x),
                y: f32::from(b.origin.y),
                w: f32::from(b.size.width),
                h: f32::from(b.size.height),
            }
        })
        .collect();
    // a second window opens a little lower and to the right of the saved place
    let offset = if cx.windows().is_empty() { 0. } else { 28. * cx.windows().len() as f32 };
    let place = saved.window.and_then(|w| state::fit(&w, &screens).map(|r| (r, w.maximized)));
    let window_bounds = match place {
        Some((r, maximized)) => {
            let b = Bounds::new(point(px(r.x + offset), px(r.y + offset)), size(px(r.w), px(r.h)));
            if maximized && offset == 0. { WindowBounds::Maximized(b) } else { WindowBounds::Windowed(b) }
        }
        None => WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(state::DEFAULT_WIDTH), px(state::DEFAULT_HEIGHT)),
            cx,
        )),
    };
    // gpui-kit's title bar draws the caption itself (in the palette's colours) and moves the window
    let base = TitleBar::window_options();
    let options = WindowOptions {
        window_bounds: Some(window_bounds),
        window_min_size: Some(size(px(state::MIN_WIDTH), px(state::MIN_HEIGHT))),
        titlebar: base.titlebar.map(|t| TitlebarOptions { title: Some("BetterTerminal".into()), ..t }),
        window_background: better_ui::Theme::get(cx).look.material,
        ..base
    };
    let result = gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| app::Workspace::build(start, saved, handoff, window, cx)));
    if let Err(e) = result {
        log::error!("could not open a window: {e}");
    }
}

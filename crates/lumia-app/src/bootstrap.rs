use std::{path::PathBuf, sync::Arc, thread, time::Instant};

use async_channel;
use gpui_kit::{px, size, App, AppContext, Bounds, TaskExt as _, WindowBounds, WindowOptions};

use crate::{
    app::LumiaApp, custom_icons::CustomAssets, large_image::large_image_cache_dir,
    reqwest_client::ReqwestClient, single_instance, util::cleanup_large_image_cache, Quit, APP_ID,
    APP_TITLE,
};

const LARGE_IMAGE_DISK_CACHE_BYTES: u64 = 8 * 1024 * 1024 * 1024;

pub(crate) fn run_gui(
    initial_path: Option<PathBuf>,
    startup_started: Option<Instant>,
) -> anyhow::Result<()> {
    let Some(primary_instance) = single_instance::acquire(initial_path.as_deref())? else {
        return Ok(());
    };
    let cache_dir = large_image_cache_dir();
    let _ = thread::Builder::new()
        .name("lumia-large-cache-cleanup".into())
        .spawn(move || {
            let _ = cleanup_large_image_cache(&cache_dir, LARGE_IMAGE_DISK_CACHE_BYTES);
        });

    let (platform_open_sender, platform_open_receiver) = async_channel::unbounded();
    let application = gpui_kit::application().with_assets(CustomAssets);
    application.on_open_urls(move |urls| {
        for path in urls
            .into_iter()
            .filter_map(|url| crate::platform_open::file_path(&url))
        {
            let _ = platform_open_sender.send_blocking(path);
        }
    });
    application.run(move |cx: &mut App| {
        gpui_kit::init(cx);
        let http_client = ReqwestClient::user_agent(concat!("Lumia/", env!("CARGO_PKG_VERSION")))
            .expect("failed to initialize Lumia HTTP client");
        cx.set_http_client(Arc::new(http_client));
        #[cfg(target_os = "macos")]
        set_macos_dock_icon();
        cx.on_action(|_: &Quit, cx| cx.quit());

        open_viewer_window(initial_path, startup_started, cx);
        primary_instance.listen(cx);
        crate::platform_open::listen(platform_open_receiver, cx);
        cx.activate(true);
    });

    Ok(())
}

pub(crate) fn open_viewer_window(
    initial_path: Option<PathBuf>,
    startup_started: Option<Instant>,
    cx: &mut App,
) {
    let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
    gpui_kit::open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui_kit::TitlebarOptions {
                title: Some(APP_TITLE.into()),
                ..Default::default()
            }),
            // Compositors match window rules and resolve the app icon through
            // this identifier, so it must match the `lumia.desktop` file name.
            app_id: Some(APP_ID.into()),
            ..Default::default()
        },
        cx,
        move |window, cx| {
            let view =
                cx.new(|cx| LumiaApp::new(window, cx, initial_path.clone(), startup_started));
            view.update(cx, |app, cx| {
                app.set_self_handle(view.downgrade(), cx);
                app.maybe_check_for_updates_on_startup(cx);
            });
            // `App::activate` is a no-op on Windows. Activate the window that
            // received this launch directly so file-open requests can replace
            // Explorer as the foreground application.
            window.activate_window();
            view
        },
    )
    .detach_and_log_err(cx);
    cx.activate(true);
}

/// On macOS a bare binary launched outside a `.app` bundle shows the generic
/// "exec" Dock icon. Windows embeds its icon at build time via `winres`; the
/// equivalent for macOS is to set the application icon image at runtime through
/// AppKit. This keeps the proper Lumia icon in the Dock regardless of how the
/// binary is launched.
#[cfg(target_os = "macos")]
fn set_macos_dock_icon() {
    use objc2::{AnyThread, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;

    let Some(mtm) = MainThreadMarker::new() else {
        return;
    };
    let bytes = include_bytes!("../resources/logo.png");
    let data = NSData::with_bytes(bytes);
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        let app = NSApplication::sharedApplication(mtm);
        unsafe {
            app.setApplicationIconImage(Some(&image));
        }
    }
}

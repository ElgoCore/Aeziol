#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

#[cfg(not(windows))]
compile_error!("Aeziol cible Windows.");

#[cfg(windows)]
mod audio;
#[cfg(windows)]
mod automation;
#[cfg(windows)]
mod discord;
#[cfg(windows)]
mod discord_auth;
#[cfg(windows)]
mod discord_voice;
#[cfg(windows)]
mod passage;
#[cfg(windows)]
mod routing;
#[cfg(windows)]
mod windows_route;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    use gpui::{
        App, AppContext, Application, Bounds, QuitMode, TitlebarOptions, WindowBounds,
        WindowOptions, px, size,
    };
    use std::{cell::Cell, process::ExitCode, rc::Rc};

    let platform = match gpui_windows::WindowsPlatform::new(false) {
        Ok(platform) => platform,
        Err(error) => {
            report_startup_error(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    let failed = Rc::new(Cell::new(false));
    Application::with_platform(Rc::new(platform))
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run({
            let failed = Rc::clone(&failed);
            move |cx: &mut App| {
                let bounds = Bounds::centered(None, size(px(740.), px(570.)), cx);
                let result = cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        window_min_size: Some(size(px(400.), px(425.))),
                        titlebar: Some(TitlebarOptions {
                            title: Some("Aeziol".into()),
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    |window, cx| cx.new(|cx| passage::Passage::new(window, cx)),
                );
                match result {
                    Ok(_) => cx.activate(true),
                    Err(error) => {
                        failed.set(true);
                        report_startup_error(&error.to_string());
                        cx.quit();
                    }
                }
            }
        });
    if failed.get() {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(windows)]
fn report_startup_error(detail: &str) {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
    use windows::core::{HSTRING, w};

    let message = HSTRING::from(format!("Impossible d’ouvrir Aeziol.\n\n{detail}"));
    // Both strings are valid and NUL-terminated for the duration of this synchronous call.
    unsafe { MessageBoxW(None, &message, w!("Aeziol"), MB_OK | MB_ICONERROR) };
}

#[cfg(not(windows))]
fn main() {}

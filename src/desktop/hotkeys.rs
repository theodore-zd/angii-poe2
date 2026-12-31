use super::History;
use gpui::{Context, Task};

#[derive(Clone, Copy)]
enum Action {
    Capture,
    Toggle,
}

impl Action {
    fn run(self, view: &mut History, cx: &mut Context<History>) {
        match self {
            Self::Capture => view.capture(cx),
            Self::Toggle => view.toggle_overlay(cx),
        }
    }
}

pub(super) struct Status {
    pub capture: bool,
    pub toggle: bool,
    pub message: String,
}

impl Status {
    pub fn starting() -> Self {
        Self {
            capture: false,
            toggle: false,
            message: "Checking global shortcuts…".into(),
        }
    }

    fn registered(capture: bool, toggle: bool, labels: &str) -> Self {
        let fallback = if capture && toggle {
            ""
        } else {
            " · Use the companion controls for missing shortcuts"
        };
        Self {
            capture,
            toggle,
            message: format!("{labels}{fallback}"),
        }
    }

    fn unavailable() -> Self {
        Self {
            capture: false,
            toggle: false,
            message: "Global shortcuts unavailable · F11 works in Angii".into(),
        }
    }

    #[cfg(target_os = "linux")]
    fn portal_bindings<'a>(bindings: impl IntoIterator<Item = (&'a str, &'a str)>) -> Self {
        let mut capture = None;
        let mut toggle = None;
        for (id, trigger) in bindings {
            let trigger = trigger.trim();
            if trigger.is_empty() {
                continue;
            }
            match id {
                "capture" => capture = Some(trigger),
                "toggle-overlay" => toggle = Some(trigger),
                _ => {}
            }
        }
        let labels = format!(
            "Capture: {} · Overlay: {}",
            capture.unwrap_or("not registered"),
            toggle.unwrap_or("not registered"),
        );
        Self::registered(capture.is_some(), toggle.is_some(), &labels)
    }
}

#[cfg(target_os = "linux")]
pub(super) fn start(cx: &mut Context<History>) -> Task<()> {
    if cx.compositor_name() == "X11"
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
        && std::env::var_os("XDG_SESSION_TYPE").is_none_or(|kind| kind != "wayland")
    {
        return start_native(cx);
    }
    start_portal(cx)
}

#[cfg(target_os = "linux")]
fn start_portal(cx: &mut Context<History>) -> Task<()> {
    use anyhow::Context as _;
    use ashpd::{
        desktop::global_shortcuts::{
            Activated, BindShortcutsOptions, Deactivated, GlobalShortcuts, NewShortcut, Shortcut,
            ShortcutsChanged,
        },
        zbus::{Connection, MatchRule, MessageStream, message::Type},
    };
    use futures_lite::{StreamExt, pin};

    let status_for = |shortcuts: &[Shortcut]| {
        Status::portal_bindings(
            shortcuts
                .iter()
                .map(|key| (key.id(), key.trigger_description())),
        )
    };
    cx.spawn(async move |view, cx| {
        let run = async {
            let connection = Connection::session()
                .await
                .context("Could not connect to the desktop portal")?;
            let identity = ashpd::register_host_app_with_connection(
                connection.clone(),
                super::APP_ID.parse()?,
            )
            .await;
            if let Err(error) = &identity {
                eprintln!("Angii portal identity: {error}");
            }
            let portal = GlobalShortcuts::with_connection(connection.clone())
                .await
                .context("Global Shortcuts portal unavailable")?;
            let session = portal
                .create_session(Default::default())
                .await
                .with_context(|| {
                    if identity.is_err() {
                        "Shortcut session failed · Check the Angii desktop entry"
                    } else {
                        "Desktop portal could not start a shortcut session"
                    }
                })?;
            let session_path: String = serde_json::from_value(serde_json::to_value(&session)?)?;
            let rule = MatchRule::builder()
                .msg_type(Type::Signal)
                .sender("org.freedesktop.portal.Desktop")
                .interface("org.freedesktop.portal.GlobalShortcuts")
                .path("/org/freedesktop/portal/desktop")
                .build()?;
            // A single stream preserves press/release ordering.
            let mut signals = MessageStream::for_match_rule(rule, &connection, None).await?;
            let closed = session.receive_closed().await?;
            let request = portal
                .bind_shortcuts(
                    &session,
                    &[
                        NewShortcut::new("capture", "Capture Currency Exchange")
                            .preferred_trigger("F11"),
                        NewShortcut::new("toggle-overlay", "Toggle Angii overlay")
                            .preferred_trigger("SHIFT+F11"),
                    ],
                    None,
                    BindShortcutsOptions::default(),
                )
                .await
                .context("Desktop portal did not bind the shortcuts")?;
            let response = request
                .response()
                .context("Desktop portal did not bind the shortcuts")?;
            if view
                .update(cx, |view, cx| {
                    view.shortcuts = status_for(response.shortcuts());
                    cx.notify();
                })
                .is_err()
            {
                return Ok::<(), anyhow::Error>(());
            }

            use futures_lite::future::race;
            pin!(closed);
            let mut pressed = [false; 2];
            loop {
                let event = race(signals.next(), async {
                    closed.next().await;
                    None
                })
                .await;
                let Some(message) = event else {
                    break;
                };
                let message = message?;
                let (shortcut, down) = match message.header().member().map(|member| member.as_str())
                {
                    Some("Activated") => {
                        let event: Activated = message.body().deserialize()?;
                        if event.session_handle().as_str() != session_path {
                            continue;
                        }
                        (event.shortcut_id().to_owned(), true)
                    }
                    Some("Deactivated") => {
                        let event: Deactivated = message.body().deserialize()?;
                        if event.session_handle().as_str() != session_path {
                            continue;
                        }
                        (event.shortcut_id().to_owned(), false)
                    }
                    Some("ShortcutsChanged") => {
                        let event: ShortcutsChanged = message.body().deserialize()?;
                        if event.session_handle().as_str() != session_path {
                            continue;
                        }
                        pressed = [false; 2];
                        if view
                            .update(cx, |view, cx| {
                                view.shortcuts = status_for(event.shortcuts());
                                cx.notify();
                            })
                            .is_err()
                        {
                            break;
                        }
                        continue;
                    }
                    _ => continue,
                };
                let (idx, action) = match shortcut.as_str() {
                    "capture" => (0, Action::Capture),
                    "toggle-overlay" => (1, Action::Toggle),
                    _ => continue,
                };
                let initial_press = down && !pressed[idx];
                pressed[idx] = down;
                if initial_press && view.update(cx, |view, cx| action.run(view, cx)).is_err() {
                    break;
                }
            }
            Ok(())
        };
        let mut status = Status::unavailable();
        if let Err(error) = run.await {
            status.message = format!("{error} · F11 works in Angii");
            eprintln!("Angii global shortcuts: {error:#}");
        }
        _ = view.update(cx, |view, cx| {
            view.shortcuts = status;
            cx.notify();
        });
    })
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub(super) fn start(cx: &mut Context<History>) -> Task<()> {
    start_native(cx)
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn start_native(cx: &mut Context<History>) -> Task<()> {
    use global_hotkey::{
        GlobalHotKeyEvent, GlobalHotKeyManager, HotKeyState,
        hotkey::{Code, HotKey, Modifiers},
    };
    use std::time::Duration;

    cx.spawn(async |view, cx| {
        let Ok(manager) = GlobalHotKeyManager::new() else {
            _ = view.update(cx, |view, cx| {
                view.shortcuts = Status::unavailable();
                cx.notify();
            });
            return;
        };
        let capture = HotKey::new_with_repeat(None, Code::F11, false);
        let toggle = HotKey::new_with_repeat(Some(Modifiers::SHIFT), Code::F11, false);
        let has_capture = manager.register(capture).is_ok();
        let has_toggle = manager.register(toggle).is_ok();
        let labels = format!(
            "Capture: {} · Overlay: {}",
            if has_capture { "F11" } else { "not registered" },
            if has_toggle {
                "Shift+F11"
            } else {
                "not registered"
            }
        );
        if view
            .update(cx, |view, cx| {
                view.shortcuts = Status::registered(has_capture, has_toggle, &labels);
                cx.notify();
            })
            .is_err()
        {
            return;
        }
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(40))
                .await;
            for event in GlobalHotKeyEvent::receiver().try_iter() {
                if event.state != HotKeyState::Pressed {
                    continue;
                }
                let action = if has_capture && event.id == capture.id() {
                    Action::Capture
                } else if has_toggle && event.id == toggle.id() {
                    Action::Toggle
                } else {
                    continue;
                };
                if view.update(cx, |view, cx| action.run(view, cx)).is_err() {
                    return;
                }
            }
            if view.update(cx, |_, _| {}).is_err() {
                return;
            }
        }
    })
}

#[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
pub(super) fn start(cx: &mut Context<History>) -> Task<()> {
    cx.spawn(async |view, cx| {
        _ = view.update(cx, |view, cx| {
            view.shortcuts = Status::unavailable();
            cx.notify();
        });
    })
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::Status;

    #[test]
    fn an_empty_desktop_binding_keeps_the_focused_shortcut_available() {
        let status = Status::portal_bindings([("capture", "  "), ("toggle-overlay", "Shift+F11")]);
        assert!(!status.capture);
        assert!(status.toggle);
    }
}

mod history_view;
mod hotkeys;
mod overlay;
mod shortcut_help;

use angii::{
    capture, client_log,
    ledger::{Entry, Ledger},
    market::MarketHour,
};
use gpui::{
    App, Bounds, Context, FocusHandle, KeyDownEvent, Task, TitlebarOptions, Window, WindowBounds,
    WindowHandle, WindowOptions, prelude::*, px, size,
};
use std::{collections::BTreeMap, path::PathBuf, time::Duration};

const APP_ID: &str = "io.github.angii.Angii";

pub fn run(ledger: Ledger, data: PathBuf, cache: PathBuf) {
    gpui_platform::application().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(820.), px(460.)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                app_id: Some(APP_ID.into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Angii".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |window, cx| {
                cx.new(|cx| {
                    let view = History::new(ledger, data, cache, cx);
                    view.focus.focus(window, cx);
                    view
                })
            },
        )
        .detach_and_log_err(cx);
        cx.activate(true);
    });
}

struct History {
    ledger: Ledger,
    rows: Vec<Entry>,
    history_limit: u32,
    has_older: bool,
    history_error: Option<String>,
    details_open: bool,
    selected_trade: Option<i64>,
    markets: BTreeMap<i64, MarketHour>,
    market_loading: Option<i64>,
    market_error: Option<(i64, String)>,
    status: String,
    data: PathBuf,
    cache: PathBuf,
    focus: FocusHandle,
    log_status: String,
    registrations: usize,
    capturing: bool,
    shortcuts: hotkeys::Status,
    shortcut_help: Option<shortcut_help::ShortcutHelp>,
    overlay: Option<WindowHandle<overlay::Toast>>,
    overlay_epoch: u64,
    overlay_enabled: bool,
    _hotkeys: Task<()>,
}

impl History {
    fn new(ledger: Ledger, data: PathBuf, cache: PathBuf, cx: &mut Context<Self>) -> Self {
        let path = client_log::locate();
        let mut view = Self {
            ledger,
            rows: Vec::new(),
            history_limit: 50,
            has_older: false,
            history_error: None,
            details_open: false,
            selected_trade: None,
            markets: BTreeMap::new(),
            market_loading: None,
            market_error: None,
            status: String::new(),
            data,
            cache,
            focus: cx.focus_handle(),
            log_status: path.as_ref().map_or_else(
                || "Client.txt not found. Set ANGII_CLIENT_LOG for a custom install.".into(),
                |path| format!("Opening Client.txt · {}", path.display()),
            ),
            registrations: 0,
            capturing: false,
            shortcuts: hotkeys::Status::starting(),
            shortcut_help: None,
            overlay: None,
            overlay_epoch: 0,
            overlay_enabled: true,
            _hotkeys: hotkeys::start(cx),
        };
        view.refresh();
        cx.spawn(async move |view, cx| {
            let mut log = path.clone().map(client_log::ClientLog::new);
            loop {
                let log_update = if let Some(mut watcher) = log.take() {
                    let (watcher, result) = cx
                        .background_executor()
                        .spawn(async move {
                            let result = watcher.poll();
                            (watcher, result)
                        })
                        .await;
                    log = Some(watcher);
                    Some(result)
                } else {
                    None
                };
                let path = path.as_ref();
                if view
                    .update(cx, move |view, cx| {
                        if let (Some(path), Some(result)) = (path, log_update) {
                            let (status, count) = match result {
                                Ok(count) => {
                                    (format!("Watching Client.txt · {}", path.display()), count)
                                }
                                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                                    (format!("Waiting for Client.txt · {}", path.display()), 0)
                                }
                                Err(error) => (format!("Client.txt could not be read: {error}"), 0),
                            };
                            if status != view.log_status {
                                view.log_status = status;
                                cx.notify();
                            }
                            if count > 0 {
                                view.registrations += count;
                                if !view.capturing {
                                    view.show_overlay(
                                        "Order registered · Capture after it fills".into(),
                                        cx,
                                    );
                                }
                                cx.notify();
                            }
                        }
                        if view.refresh() {
                            cx.notify();
                        }
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
            }
        })
        .detach();
        view
    }

    fn refresh(&mut self) -> bool {
        if self.capturing {
            return false;
        }
        let status = match self.ledger.status() {
            Ok(Some(status)) => status,
            Ok(None) => "Waiting for the first capture".to_owned(),
            Err(error) => format!("Could not read capture status: {error:#}"),
        };
        let status_changed = status != self.status;
        self.status = status;
        match self.ledger.history(self.history_limit + 1) {
            Ok(mut rows) => {
                let has_older = rows.len() > self.history_limit as usize;
                rows.truncate(self.history_limit as usize);
                let recovered = self.history_error.take().is_some();
                let changed = rows != self.rows || has_older != self.has_older || recovered;
                if changed {
                    self.rows = rows;
                    self.has_older = has_older;
                }
                changed || status_changed
            }
            Err(error) => {
                let error = format!("Could not read trade history: {error:#}");
                let changed = self.history_error.as_ref() != Some(&error);
                self.history_error = Some(error);
                changed || status_changed
            }
        }
    }

    fn capture(&mut self, cx: &mut Context<Self>) {
        if self.capturing {
            return;
        }
        self.dismiss_overlay(cx);
        self.capturing = true;
        self.status = "Reading the Currency Exchange…".into();
        cx.notify();
        let data = self.data.clone();
        let cache = self.cache.clone();
        let worker = cx
            .background_executor()
            .spawn(async move { capture::save(&data, &cache) });
        cx.spawn(async move |view, cx| {
            let result = worker.await;
            _ = view.update(cx, |view, cx| {
                view.capturing = false;
                view.refresh();
                view.status = match result {
                    Ok(summary) => summary,
                    Err(error) => format!("Capture failed: {error:#}"),
                };
                view.show_overlay(view.status.clone(), cx);
                cx.notify();
            });
        })
        .detach();
    }

    fn toggle_overlay(&mut self, cx: &mut Context<Self>) {
        self.overlay_enabled = !self.overlay_enabled;
        if self.overlay_enabled && !self.capturing {
            self.show_overlay(self.status.clone(), cx);
        } else {
            self.dismiss_overlay(cx);
        }
        cx.notify();
    }

    fn local_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let key = &event.keystroke;
        if event.is_held
            || key.key != "f11"
            || key.modifiers.control
            || key.modifiers.alt
            || key.modifiers.platform
            || key.modifiers.function
        {
            return;
        }
        if key.modifiers.shift && !self.shortcuts.toggle {
            self.toggle_overlay(cx);
        } else if !key.modifiers.shift && !self.shortcuts.capture {
            self.capture(cx);
        }
    }
}

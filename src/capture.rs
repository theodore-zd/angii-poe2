#[cfg(target_os = "linux")]
mod niri;

use crate::{
    exchange::{ExchangeReader, Scan},
    ledger::Ledger,
};
use anyhow::{Context, Result, ensure};
use image::{DynamicImage, RgbImage};
use std::{
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};

#[cfg(target_os = "linux")]
pub use niri::select_window;

pub fn save(data: &Path, cache: &Path) -> Result<String> {
    std::fs::create_dir_all(data)?;
    let lock = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(false)
        .open(data.join("capture.lock"))?;
    match lock.try_lock() {
        Ok(()) => {}
        Err(std::fs::TryLockError::WouldBlock) => anyhow::bail!("A capture is already running"),
        Err(error) => return Err(error.into()),
    }
    let mut ledger = Ledger::open(&data.join("trades.sqlite3"))?;
    let result = record(cache, &mut ledger);
    let status = match &result {
        Ok(message) => message.clone(),
        Err(error) => format!("Capture failed: {error:#}"),
    };
    ledger.set_status(&status)?;
    result
}

fn is_poe2_app(app: &str, title: &str) -> bool {
    let app = app.trim().to_ascii_lowercase();
    matches!(
        app.as_str(),
        "steam_app_2694490" | "path of exile 2" | "pathofexile2"
    ) || (matches!(
        app.as_str(),
        "pathofexile"
            | "pathofexile.exe"
            | "pathofexilesteam.exe"
            | "pathofexile2.exe"
            | "pathofexile2steam.exe"
    ) && title.trim().eq_ignore_ascii_case("path of exile 2"))
}

pub fn record(cache: &Path, ledger: &mut Ledger) -> Result<String> {
    let (image, backend) = screenshot()?;
    let captured_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)?
        .as_secs()
        .try_into()?;
    record_scan(
        ledger,
        ExchangeReader::open(cache)?.read(&image)?,
        captured_at,
        backend,
        true,
    )
}

/// Historical frames may recover trades, but cannot establish what is currently visible.
pub fn record_scan(
    ledger: &mut Ledger,
    scan: Scan,
    captured_at: i64,
    source: &str,
    live: bool,
) -> Result<String> {
    let Scan::Exchange {
        unavailable,
        unreadable,
        complete,
        trades,
        ..
    } = scan
    else {
        return Ok(format!("Currency Exchange not recognized ({source})."));
    };
    let added = ledger.record(&trades, live && complete, captured_at)?;
    Ok(summarize_orders(
        added,
        trades.len() - added,
        unavailable,
        unreadable,
        live && !complete && unavailable == 0 && unreadable == 0,
        source,
    ))
}

fn summarize_orders(
    added: usize,
    seen: usize,
    unavailable: usize,
    unreadable: usize,
    incomplete: bool,
    source: &str,
) -> String {
    let mut summary = format!("Saved {added}");
    if seen > 0 {
        summary.push_str(&format!(" · {seen} already saved"));
    }
    if unavailable > 0 {
        summary.push_str(&format!(" · {unavailable} other-league skipped"));
    }
    if unreadable > 0 {
        summary.push_str(&format!(" · {unreadable} unreadable"));
    }
    if incomplete {
        summary.push_str(" · Incomplete scan");
    }
    summary.push_str(&format!(" · {source}"));
    summary
}

fn screenshot() -> Result<(RgbImage, &'static str)> {
    match xcap_screenshot() {
        Ok(image) => Ok((image, "XCap")),
        #[cfg(target_os = "linux")]
        Err(error) if std::env::var_os("NIRI_SOCKET").is_some() => niri::screenshot()
            .map(|image| (image, "Niri fallback"))
            .with_context(|| format!("XCap capture failed: {error:#}")),
        Err(error) => Err(error).context("XCap capture failed"),
    }
}

fn xcap_screenshot() -> Result<RgbImage> {
    let windows = xcap::Window::all().context("Listing windows with XCap")?;
    let mut matches = windows.into_iter().filter(|window| {
        let Ok(app) = window.app_name() else {
            return false;
        };
        is_poe2_app(&app, &window.title().unwrap_or_default())
            && !window.is_minimized().unwrap_or(false)
    });
    let first = matches.next().context("PoE2 window not found")?;
    let target = match matches.next() {
        None => first,
        Some(second) => [first, second]
            .into_iter()
            .chain(matches)
            .find(|window| window.is_focused().unwrap_or(false))
            .context("Multiple PoE2 windows are open; focus the one to capture")?,
    };
    let frame = target
        .capture_image()
        .context("Capturing the PoE2 window")?;
    ensure!(!frame.is_empty(), "XCap returned an empty image");
    Ok(DynamicImage::ImageRgba8(frame).into_rgb8())
}

#[cfg(test)]
mod tests {
    use super::{is_poe2_app, summarize_orders};

    #[test]
    fn skipped_orders_are_not_reported_as_saved_or_deduplicated() {
        assert_eq!(
            summarize_orders(0, 0, 2, 1, false, "XCap"),
            "Saved 0 · 2 other-league skipped · 1 unreadable · XCap"
        );
    }

    #[test]
    fn selects_the_game_by_app_identity_not_by_document_or_launcher_name() {
        for (app, title) in [
            ("steam_app_2694490", ""),
            ("Path of Exile 2", ""),
            ("PathOfExile2", ""),
            ("PathOfExileSteam.exe", "Path of Exile 2"),
        ] {
            assert!(is_poe2_app(app, title), "{app}");
        }
        for app in [
            "Path of Exile",
            "Path of Exile 2 Launcher",
            "Firefox",
            "Steam",
        ] {
            assert!(!is_poe2_app(app, "Path of Exile 2"), "{app}");
        }
        assert!(!is_poe2_app("PathOfExileSteam.exe", "Path of Exile"));
    }
}

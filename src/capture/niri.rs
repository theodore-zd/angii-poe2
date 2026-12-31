use anyhow::{Context, Result, bail, ensure};
use image::RgbImage;
use serde::Deserialize;
use std::{
    process::Command,
    time::{Duration, Instant},
};

const POE2_APP_ID: &str = "steam_app_2694490";

#[derive(Deserialize)]
struct Window {
    id: u64,
    app_id: Option<String>,
    is_focused: bool,
}

pub fn select_window(json: &[u8]) -> Result<u64> {
    let windows: Vec<Window> = serde_json::from_slice(json)?;
    let mut matches = windows
        .iter()
        .filter(|window| window.app_id.as_deref() == Some(POE2_APP_ID));
    let first = matches.next().context("Steam PoE2 window not found")?;
    if first.is_focused {
        return Ok(first.id);
    }
    let Some(second) = matches.next() else {
        return Ok(first.id);
    };
    if let Some(focused) = std::iter::once(second)
        .chain(matches)
        .find(|window| window.is_focused)
    {
        return Ok(focused.id);
    }
    bail!("Multiple PoE2 windows are open; focus the one to capture");
}

pub(super) fn screenshot() -> Result<RgbImage> {
    let windows = Command::new("niri")
        .args(["msg", "--json", "windows"])
        .output()
        .context("Running the Niri window list command")?;
    ensure!(
        windows.status.success(),
        "Niri window list failed: {}",
        String::from_utf8_lossy(&windows.stderr)
    );
    let id = select_window(&windows.stdout)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("capture.png");
    let output = Command::new("niri")
        .args([
            "msg",
            "action",
            "screenshot-window",
            "--id",
            &id.to_string(),
            "--path",
        ])
        .arg(&path)
        .output()
        .context("Capturing the PoE2 window with Niri")?;
    ensure!(
        output.status.success(),
        "Niri screenshot failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match image::open(&path) {
            Ok(image) => return Ok(image.into_rgb8()),
            Err(error) if Instant::now() >= deadline => {
                return Err(error).context("Reading Niri screenshot");
            }
            Err(_) => std::thread::sleep(Duration::from_millis(30)),
        }
    }
}

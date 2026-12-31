use angii::{
    capture,
    exchange::ExchangeReader,
    paths::{cache_dir, data_dir},
    setup,
};
use anyhow::{Result, bail};
use std::{ffi::OsStr, path::Path};

#[cfg(feature = "desktop")]
mod desktop;

fn main() -> Result<()> {
    let arguments: Vec<_> = std::env::args_os().skip(1).collect();
    match arguments.as_slice() {
        [] => desktop(),
        [arg] if arg == "setup" => {
            let path = cache_dir()?;
            setup::fetch(&path)?;
            println!("OCR models and currency icons saved to {}", path.display());
            Ok(())
        }
        [arg] if arg == "capture" => capture_once(),
        [arg, path] if arg == "inspect" => {
            let image = image::open(Path::new(path))?.into_rgb8();
            println!("{:#?}", ExchangeReader::open(&cache_dir()?)?.read(&image)?);
            Ok(())
        }
        [arg] if arg == OsStr::new("--help") => {
            println!(
                "angii [setup | capture | inspect IMAGE]\nRun with no arguments to open the ledger."
            );
            Ok(())
        }
        _ => bail!("Usage: angii [setup | capture | inspect IMAGE]"),
    }
}

fn capture_once() -> Result<()> {
    let capture = capture::save(&data_dir()?, &cache_dir()?);
    let message = match &capture {
        Ok(message) => message.clone(),
        Err(error) => format!("Capture failed: {error:#}"),
    };
    println!("{message}");
    notify(&message);
    capture.map(|_| ())
}

fn notify(message: &str) {
    #[cfg(target_os = "linux")]
    let _ = std::process::Command::new("notify-send")
        .args(["--app-name=Angii", "Currency Exchange", message])
        .status();
    #[cfg(not(target_os = "linux"))]
    let _ = message;
}

#[cfg(feature = "desktop")]
fn desktop() -> Result<()> {
    let data = data_dir()?;
    std::fs::create_dir_all(&data)?;
    let ledger = angii::ledger::Ledger::open(&data.join("trades.sqlite3"))?;
    desktop::run(ledger, data, cache_dir()?);
    Ok(())
}

#[cfg(not(feature = "desktop"))]
fn desktop() -> Result<()> {
    bail!("Build with the desktop feature to open the ledger")
}

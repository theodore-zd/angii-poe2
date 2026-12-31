use crate::icons::{IconSource, SocketableCatalog};
use anyhow::{Context, Result, ensure};
use std::{path::Path, process::Command};

pub fn fetch(cache: &Path) -> Result<()> {
    let models = cache.join("models");
    std::fs::create_dir_all(&models)?;
    download(
        "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
        &models.join("text-recognition.onnx"),
    )?;
    let icons = cache.join("icons");
    std::fs::create_dir_all(&icons)?;
    let base = "https://raw.githubusercontent.com/philippedurocher/poe2-currency-overlay/e394f29c44efcb372ea80442ca93de13c869dd75/dev/currency-icons";
    let manifest = icons.join("manifest.json");
    download(&format!("{base}/manifest.json"), &manifest)?;
    let sources: Vec<IconSource> = serde_json::from_slice(&std::fs::read(manifest)?)?;
    for source in sources {
        ensure!(
            source.file.ends_with(".png")
                && source
                    .file
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-.".contains(&b)),
            "Invalid icon filename"
        );
        download(
            &format!("{base}/{}", source.file),
            &icons.join(&source.file),
        )?;
    }
    let rune_dir = cache.join("runes");
    std::fs::create_dir_all(&rune_dir)?;
    let catalog = rune_dir.join("catalog.json");
    let trade_site = "https://www.pathofexile.com";
    download(&format!("{trade_site}/api/trade2/data/static"), &catalog)?;
    for rune in SocketableCatalog::load(&rune_dir)? {
        let Some(path) = rune.image.filter(|path| path.starts_with("/gen/image/")) else {
            continue;
        };
        download(
            &format!("{trade_site}{path}"),
            &rune_dir.join(format!("{}.png", rune.id)),
        )?;
    }
    Ok(())
}

fn download(url: &str, path: &Path) -> Result<()> {
    if path.is_file() {
        return Ok(());
    }
    let target =
        tempfile::NamedTempFile::new_in(path.parent().context("Missing cache directory")?)?;
    let status = Command::new("curl")
        .args([
            "--fail",
            "--silent",
            "--show-error",
            "--location",
            "--max-time",
            "45",
            "--output",
        ])
        .arg(target.path())
        .arg(url)
        .status()
        .context("Running curl")?;
    ensure!(status.success(), "Could not download {url}");
    target.persist(path)?;
    Ok(())
}

use angii::client_log::ClientLog;
use std::{fs, io::Write, path::Path};

const REGISTERED: &str =
    "2026/12/30 17:10:32 36 123 [INFO Client 5] : Ange: Alright, your order is registered.\n";

fn append(path: &Path, text: &str) -> std::io::Result<()> {
    fs::OpenOptions::new()
        .append(true)
        .open(path)?
        .write_all(text.as_bytes())
}

#[test]
fn reports_only_new_complete_registration_messages() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Client.txt");
    fs::write(&path, REGISTERED)?;
    let mut log = ClientLog::new(path.clone());
    assert_eq!(log.poll()?, 0);
    append(&path, &REGISTERED[..REGISTERED.len() - 1])?;
    assert_eq!(log.poll()?, 0);
    append(&path, "\n")?;
    assert_eq!(log.poll()?, 1);
    assert_eq!(log.poll()?, 0);
    append(
        &path,
        "#someone: Ange: Alright, your order is registered.\n",
    )?;
    assert_eq!(log.poll()?, 0);
    Ok(())
}

#[test]
fn reads_new_lines_after_rotation_and_truncation() -> anyhow::Result<()> {
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("Client.txt");
    fs::write(&path, REGISTERED.repeat(2))?;
    let mut log = ClientLog::new(path.clone());
    assert_eq!(log.poll()?, 0);
    fs::rename(&path, folder.path().join("Client.txt.old"))?;
    assert_eq!(log.poll().unwrap_err().kind(), std::io::ErrorKind::NotFound);
    fs::write(&path, REGISTERED.repeat(3))?;
    assert_eq!(log.poll()?, 3);
    fs::write(&path, REGISTERED)?;
    assert_eq!(log.poll()?, 1);
    Ok(())
}

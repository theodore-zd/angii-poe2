use same_file::Handle;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

pub struct ClientLog {
    path: PathBuf,
    identity: Option<Handle>,
    offset: u64,
    pending: Vec<u8>,
    dropping_line: bool,
    started: bool,
}

impl ClientLog {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            identity: None,
            offset: 0,
            pending: Vec::new(),
            dropping_line: false,
            started: false,
        }
    }

    pub fn poll(&mut self) -> io::Result<usize> {
        let mut file = match File::open(&self.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                self.started = true;
                return Err(error);
            }
            Err(error) => return Err(error),
        };
        let identity = Handle::from_file(file.try_clone()?)?;
        let len = file.metadata()?.len();
        if !self.started || self.identity.as_ref() != Some(&identity) || len < self.offset {
            self.identity = Some(identity);
            self.offset = if self.started { 0 } else { len };
            self.started = true;
            self.pending.clear();
            self.dropping_line = false;
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut tail = Vec::new();
        file.take(1024 * 1024).read_to_end(&mut tail)?;
        self.offset += tail.len() as u64;
        let mut registered = 0;
        for line in tail.split_inclusive(|&byte| byte == b'\n') {
            if !self.dropping_line {
                if self.pending.len() + line.len() <= 64 * 1024 {
                    self.pending.extend_from_slice(line);
                } else {
                    self.dropping_line = true;
                    self.pending.clear();
                }
            }
            if line.ends_with(b"\n") {
                if is_registration(&self.pending) {
                    registered += 1;
                }
                self.pending.clear();
                self.dropping_line = false;
            }
        }
        Ok(registered)
    }
}

fn is_registration(line: &[u8]) -> bool {
    let Ok(line) = std::str::from_utf8(line) else {
        return false;
    };
    let Some((prefix, message)) = line.split_once("] ") else {
        return false;
    };
    prefix.contains("[INFO Client ")
        && message.trim().trim_start_matches(": ") == "Ange: Alright, your order is registered."
}

pub fn locate() -> Option<PathBuf> {
    if let Some(path) = std::env::var_os("ANGII_CLIENT_LOG").filter(|path| !path.is_empty()) {
        return Some(path.into());
    }
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let mut roots = Vec::new();
    if let Some(home) = home {
        roots.extend([
            home.join(".local/share/Steam"),
            home.join(".steam/steam"),
            home.join("Library/Application Support/Steam"),
        ]);
    }
    if let Some(xdg) = std::env::var_os("XDG_DATA_HOME") {
        roots.push(PathBuf::from(xdg).join("Steam"));
    }
    for variable in ["ProgramFiles(x86)", "ProgramFiles"] {
        if let Some(programs) = std::env::var_os(variable) {
            roots.push(PathBuf::from(programs).join("Steam"));
        }
    }
    let steam = roots
        .iter()
        .map(|root| root.join("steamapps/common/Path of Exile 2/logs/Client.txt"));
    let standalone = [Path::new(
        "/Applications/Path of Exile 2.app/Contents/Resources/logs/Client.txt",
    )];
    steam
        .chain(standalone.into_iter().map(Path::to_path_buf))
        .find(|path| path.is_file())
}

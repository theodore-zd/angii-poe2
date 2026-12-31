use gpui::{
    ClipboardItem, Context, InteractiveElement, IntoElement, ParentElement,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, rgb,
};

use super::History;

pub(super) struct ShortcutHelp {
    instructions: String,
    file: Option<(String, String)>,
    snippet: Option<String>,
    copied: bool,
}

impl ShortcutHelp {
    pub(super) fn new() -> Self {
        let executable = std::env::current_exe()
            .ok()
            .and_then(|path| path.to_str().map(str::to_owned));
        let Some(executable) = executable else {
            return Self {
                instructions: "Angii couldn't determine its executable path. Use the Capture button or F11 while Angii is focused.".into(),
                file: None,
                snippet: None,
                copied: false,
            };
        };

        #[cfg(target_os = "linux")]
        if let Some(config) = niri_config() {
            match niri_binding(&config, std::path::Path::new(&executable)) {
                Ok(binding) => {
                    let location = if binding.inside_binds {
                        "inside the existing binds { … } block"
                    } else {
                        "at the top level of the file"
                    };
                    return Self {
                        instructions: format!(
                            "Paste this {location} and save. Press {} with the Currency Exchange open.",
                            binding.key
                        ),
                        file: file_link(&binding.file),
                        snippet: Some(binding.snippet),
                        copied: false,
                    };
                }
                Err(error) => {
                    return Self {
                        instructions: format!(
                            "Couldn't suggest a Niri binding: {error}. Use the command below when assigning a shortcut manually."
                        ),
                        file: file_link(&config),
                        snippet: Some(capture_command(&executable)),
                        copied: false,
                    };
                }
            }
        }

        Self {
            instructions: "If your desktop lets you assign a key to a command, bind F11 to this command. Otherwise, use Capture or F11 while Angii is focused.".into(),
            file: None,
            snippet: Some(capture_command(&executable)),
            copied: false,
        }
    }

    pub(super) fn render(&self, cx: &mut Context<History>) -> impl IntoElement {
        div()
            .mx_4()
            .mb_3()
            .p_3()
            .rounded_md()
            .bg(rgb(0x23292f))
            .text_sm()
            .flex()
            .flex_col()
            .gap_2()
            .child("Global shortcut")
            .child(self.instructions.clone())
            .when_some(self.file.clone(), |panel, (path, link)| {
                panel.child(
                    div()
                        .id("open-shortcut-config")
                        .cursor_pointer()
                        .text_color(rgb(0x9cc9ff))
                        .child(format!("Open config: {path}"))
                        .on_click(move |_, _, cx| open_config(&path, &link, cx)),
                )
            })
            .when_some(self.snippet.clone(), |panel, snippet| {
                panel
                    .child(
                        div()
                            .bg(rgb(0x171b20))
                            .p_2()
                            .font_family("monospace")
                            .child(snippet.clone()),
                    )
                    .child(
                        div()
                            .id("copy-shortcut-setting")
                            .cursor_pointer()
                            .text_color(rgb(0x9cc9ff))
                            .child(if self.copied {
                                "Copied"
                            } else {
                                "Copy setting"
                            })
                            .on_click(cx.listener(move |view, _, _, cx| {
                                cx.write_to_clipboard(ClipboardItem::new_string(snippet.clone()));
                                if let Some(help) = &mut view.shortcut_help {
                                    help.copied = true;
                                    cx.notify();
                                }
                            })),
                    )
            })
    }
}

fn open_config(path: &str, link: &str, cx: &mut gpui::App) {
    for variable in ["VISUAL", "EDITOR"] {
        if let Some(editor) = std::env::var_os(variable)
            && let Ok(mut child) = std::process::Command::new(editor).arg(path).spawn()
        {
            cx.background_executor()
                .spawn(async move {
                    _ = child.wait();
                })
                .detach();
            return;
        }
    }
    cx.open_url(link);
}

fn capture_command(executable: &str) -> String {
    #[cfg(target_os = "windows")]
    return format!("\"{executable}\" capture");
    #[cfg(not(target_os = "windows"))]
    format!("'{}' capture", executable.replace('\'', "'\\''"))
}

#[cfg(target_os = "linux")]
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

#[cfg(target_os = "linux")]
fn niri_config() -> Option<PathBuf> {
    if std::env::var_os("NIRI_SOCKET").is_none()
        && !std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|desktop| {
            desktop
                .split(':')
                .any(|name| name.eq_ignore_ascii_case("niri"))
        })
    {
        return None;
    }
    std::env::var_os("NIRI_CONFIG")
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("XDG_CONFIG_HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .or_else(|| {
                    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config"))
                })
                .map(|root| root.join("niri/config.kdl"))
        })
}

#[cfg(target_os = "linux")]
fn file_link(path: &Path) -> Option<(String, String)> {
    let path = path.canonicalize().ok()?;
    let uri = url::Url::from_file_path(&path).ok()?;
    Some((path.display().to_string(), uri.to_string()))
}

#[cfg(target_os = "linux")]
struct NiriBinding {
    file: PathBuf,
    key: &'static str,
    snippet: String,
    inside_binds: bool,
}

#[cfg(target_os = "linux")]
fn niri_binding(config: &Path, executable: &Path) -> anyhow::Result<NiriBinding> {
    let mut files = Vec::new();
    let mut keys = HashSet::new();
    read_bindings(config, &mut HashSet::new(), &mut files, &mut keys)?;
    let key = ["F11", "Mod+Shift+F11", "Mod+Ctrl+F11"]
        .into_iter()
        .find(|key| !keys.contains(&normalized_key(key)))
        .ok_or_else(|| anyhow::anyhow!("F11, Mod+Shift+F11 and Mod+Ctrl+F11 are already bound"))?;
    let path = executable
        .to_str()
        .ok_or_else(|| anyhow::anyhow!("Angii's path is not UTF-8"))?;
    let line = format!(
        "{key} {{ spawn {} \"capture\"; }}",
        kdl::KdlValue::String(path.into())
    );
    let inside_binds = !files.is_empty();
    Ok(NiriBinding {
        file: files
            .into_iter()
            .next()
            .unwrap_or_else(|| config.to_owned()),
        key,
        snippet: if inside_binds {
            line
        } else {
            format!("binds {{\n    {line}\n}}")
        },
        inside_binds,
    })
}

#[cfg(target_os = "linux")]
fn normalized_key(key: &str) -> Vec<String> {
    let mut parts: Vec<_> = key
        .split('+')
        .map(|part| match part.to_ascii_lowercase().as_str() {
            "control" => "ctrl".into(),
            part => part.into(),
        })
        .collect();
    parts.sort_unstable();
    parts
}

#[cfg(target_os = "linux")]
fn read_bindings(
    path: &Path,
    seen: &mut HashSet<PathBuf>,
    files: &mut Vec<PathBuf>,
    keys: &mut HashSet<Vec<String>>,
) -> anyhow::Result<()> {
    use anyhow::Context as _;
    let canonical = path
        .canonicalize()
        .with_context(|| format!("couldn't find {}", path.display()))?;
    if !seen.insert(canonical) {
        return Ok(());
    }
    let document: kdl::KdlDocument = std::fs::read_to_string(path)?
        .parse()
        .with_context(|| format!("couldn't read settings in {}", path.display()))?;
    for node in document.nodes() {
        match node.name().value() {
            "binds" => {
                if let Some(children) = node.children() {
                    files.push(path.to_owned());
                    keys.extend(
                        children
                            .nodes()
                            .iter()
                            .map(|key| normalized_key(key.name().value())),
                    );
                }
            }
            "include" => {
                if let Some(include) = node.get(0).and_then(|entry| entry.value().as_string()) {
                    let include = if let Some(relative) = include.strip_prefix("~/") {
                        let home = std::env::var_os("HOME").context("HOME is not set")?;
                        PathBuf::from(home).join(relative)
                    } else {
                        path.with_file_name(include)
                    };
                    if node
                        .get("optional")
                        .and_then(|entry| entry.value().as_bool())
                        != Some(true)
                        || include.exists()
                    {
                        read_bindings(&include, seen, files, keys)?;
                    }
                }
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::niri_binding;
    use std::{fs, path::Path};

    #[test]
    fn opens_included_bindings_file_and_avoids_an_existing_f11() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let config = dir.path().join("config.kdl");
        let binds = dir.path().join("keys.kdl");
        fs::write(&config, "include \"keys.kdl\"\n")?;
        fs::write(&binds, "binds {\n    F11 { spawn \"existing\"; }\n}\n")?;
        let help = niri_binding(&config, Path::new("/opt/Angii Games/angii"))?;
        assert_eq!(help.file, binds);
        assert_eq!(
            help.snippet,
            "Mod+Shift+F11 { spawn \"/opt/Angii Games/angii\" \"capture\"; }"
        );
        assert!(help.inside_binds);
        Ok(())
    }
}

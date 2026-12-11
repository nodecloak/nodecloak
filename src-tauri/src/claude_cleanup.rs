use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
};

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Kind {
    Debug,
    StatsCache,
}

impl Kind {
    const ALL: [Self; 2] = [Self::Debug, Self::StatsCache];
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Status {
    Ready,
    Cleared,
    Missing,
    Skipped,
    Failed,
}

#[derive(Serialize)]
pub(crate) struct Item {
    kind: Kind,
    status: Status,
    count: usize,
    detail: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct Preview {
    directory: String,
    items: Vec<Item>,
}

fn config_dir() -> Result<PathBuf, String> {
    let root = match env::var_os("CLAUDE_CONFIG_DIR").filter(|value| !value.is_empty()) {
        Some(path) => PathBuf::from(path),
        None => env::home_dir()
            .ok_or("无法定位当前用户的主目录")?
            .join(".claude"),
    };
    if !root.is_absolute() {
        return Err("CLAUDE_CONFIG_DIR 必须使用绝对路径才能清理".into());
    }
    Ok(root)
}

fn metadata(path: &Path) -> io::Result<Option<fs::Metadata>> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => Ok(Some(metadata)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn inspect_root(root: &Path, kinds: &[Kind], clean: bool) -> Result<Vec<Item>, String> {
    let root_exists = match metadata(root).map_err(|error| error.to_string())? {
        Some(metadata) if metadata.is_dir() && !is_link(&metadata) => true,
        None => false,
        _ => return Err("Claude Code 配置目录不是普通文件夹，无法清理".into()),
    };
    Ok(kinds
        .iter()
        .copied()
        .map(|kind| {
            let mut item = Item {
                kind,
                status: Status::Missing,
                count: 0,
                detail: None,
            };
            if root_exists {
                if let Err(error) = item.inspect(root, clean) {
                    item.status = Status::Failed;
                    item.detail = Some(error.to_string());
                }
            }
            item
        })
        .collect())
}

impl Item {
    fn inspect(&mut self, root: &Path, clean: bool) -> io::Result<()> {
        match self.kind {
            Kind::StatsCache => self.file(&root.join("stats-cache.json"), clean),
            Kind::Debug => {
                let directory = root.join("debug");
                let Some(metadata) = metadata(&directory)? else {
                    return Ok(());
                };
                if !metadata.is_dir() || is_link(&metadata) {
                    self.skip();
                    return Ok(());
                }
                for entry in fs::read_dir(directory)? {
                    let path = entry?.path();
                    if is_debug_log(&path) {
                        if let Err(error) = self.file(&path, clean) {
                            self.status = Status::Failed;
                            self.detail.get_or_insert_with(|| error.to_string());
                        }
                    }
                }
                Ok(())
            }
        }
    }

    fn file(&mut self, path: &Path, clean: bool) -> io::Result<()> {
        let Some(metadata) = metadata(path)? else {
            return Ok(());
        };
        if !metadata.is_file() || is_link(&metadata) {
            self.skip();
            return Ok(());
        }
        if clean {
            match fs::remove_file(path) {
                Ok(()) => (),
                Err(error) if error.kind() == ErrorKind::NotFound => return Ok(()),
                Err(error) => return Err(error),
            }
        }
        self.count += 1;
        if self.status != Status::Failed {
            self.status = if clean {
                Status::Cleared
            } else {
                Status::Ready
            };
        }
        Ok(())
    }

    fn skip(&mut self) {
        if self.status != Status::Failed {
            if self.count == 0 {
                self.status = Status::Skipped;
            }
            self.detail = Some("已跳过链接或类型异常的文件".into());
        }
    }
}

fn is_debug_log(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "txt")
        && path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .is_some_and(|stem| uuid::Uuid::try_parse(stem).is_ok())
}

#[tauri::command]
pub(crate) async fn preview_claude_cleanup() -> Result<Preview, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let root = config_dir()?;
        Ok(Preview {
            directory: root.to_string_lossy().into_owned(),
            items: inspect_root(&root, &Kind::ALL, false)?,
        })
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub(crate) async fn clean_claude_environment(kinds: Vec<Kind>) -> Result<Vec<Item>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let requested: Vec<_> = Kind::ALL
            .into_iter()
            .filter(|kind| kinds.contains(kind))
            .collect();
        inspect_root(&config_dir()?, &requested, true)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG_NAME: &str = "fdb7be36-4cec-4342-a0fa-3b0e9721a34d.txt";

    #[test]
    fn cleans_only_reviewed_logs_and_regenerable_stats_cache() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(".claude");
        fs::create_dir_all(root.join("debug")).unwrap();
        fs::create_dir_all(root.join("projects")).unwrap();
        let protected = [
            home.path().join(".claude.json"),
            root.join("settings.json"),
            root.join("projects/session.jsonl"),
            root.join(".credentials.json"),
            root.join("debug/notes.txt"),
        ];
        for path in &protected {
            fs::write(path, b"keep").unwrap();
        }
        let log = root.join("debug").join(LOG_NAME);
        let cache = root.join("stats-cache.json");
        fs::write(&log, b"debug log").unwrap();
        fs::write(&cache, b"stats cache").unwrap();

        let preview = inspect_root(&root, &Kind::ALL, false).unwrap();
        assert!(preview
            .iter()
            .all(|item| item.status == Status::Ready && item.count == 1));
        assert!(log.exists() && cache.exists());
        let result = inspect_root(&root, &[Kind::Debug], true).unwrap();
        assert_eq!(result[0].status, Status::Cleared);
        assert!(!log.exists() && cache.exists());
        let result = inspect_root(&root, &Kind::ALL, true).unwrap();
        assert_eq!(result[0].status, Status::Missing);
        assert_eq!(result[1].status, Status::Cleared);
        assert!(!cache.exists());
        assert!(protected
            .iter()
            .all(|path| fs::read(path).unwrap() == b"keep"));
    }

    #[test]
    fn skips_unexpected_types_and_handles_missing_config() {
        let home = tempfile::tempdir().unwrap();
        let root = home.path().join(".claude");
        assert!(inspect_root(&root, &Kind::ALL, false)
            .unwrap()
            .iter()
            .all(|item| item.status == Status::Missing));
        fs::create_dir_all(root.join("stats-cache.json")).unwrap();
        fs::write(root.join("debug"), b"not a log directory").unwrap();
        assert!(inspect_root(&root, &Kind::ALL, true)
            .unwrap()
            .iter()
            .all(|item| item.status == Status::Skipped));
        assert!(root.join("stats-cache.json").is_dir());
        assert!(root.join("debug").is_file());
    }

    #[cfg(unix)]
    #[test]
    fn never_follows_config_or_log_symlinks() {
        use std::os::unix::fs::symlink;

        let home = tempfile::tempdir().unwrap();
        let external = home.path().join("external");
        let root = home.path().join(".claude");
        let log = external.join("session.txt");
        fs::create_dir(&external).unwrap();
        fs::write(&log, b"keep").unwrap();
        symlink(&external, &root).unwrap();
        assert!(inspect_root(&root, &Kind::ALL, true).is_err());

        fs::remove_file(&root).unwrap();
        fs::create_dir(&root).unwrap();
        symlink(&external, root.join("debug")).unwrap();
        symlink(&log, root.join("stats-cache.json")).unwrap();
        assert!(inspect_root(&root, &Kind::ALL, true)
            .unwrap()
            .iter()
            .all(|item| item.status == Status::Skipped));

        fs::remove_file(root.join("debug")).unwrap();
        fs::create_dir(root.join("debug")).unwrap();
        symlink(&log, root.join("debug").join(LOG_NAME)).unwrap();
        let result = inspect_root(&root, &[Kind::Debug], true).unwrap();
        assert_eq!(result[0].status, Status::Skipped);
        assert_eq!(fs::read(log).unwrap(), b"keep");
    }
}

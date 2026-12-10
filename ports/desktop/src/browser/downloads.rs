use std::collections::HashMap;
use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::PathBuf;

use roletab_core::downloads::resolve_unique_download_path;
use uuid::Uuid;

use super::web_url;

struct Transfer {
    stage: PathBuf,
    target: PathBuf,
    name: String,
}

#[derive(Default)]
pub struct Downloads {
    pending: HashMap<String, Transfer>,
}

impl Downloads {
    pub fn start(&mut self, url: &str, path: &mut PathBuf) -> bool {
        if self.pending.contains_key(url) || web_url(url).is_none() {
            return false;
        }
        let Some(target) = dirs::download_dir().map(|dir| dir.join(super::APP_NAME)) else {
            return false;
        };
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download")
            .to_owned();
        let scratch = target.join(format!(".partial-{}", Uuid::new_v4()));
        if fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&scratch)
            .is_err()
        {
            return false;
        }
        let stage = scratch.join("download");
        path.clone_from(&stage);
        self.pending.insert(
            url.to_owned(),
            Transfer {
                stage,
                target,
                name,
            },
        );
        true
    }

    pub fn finish(&mut self, url: &str, success: bool) -> Option<Result<PathBuf, String>> {
        let transfer = self.pending.remove(url)?;
        let result = if success {
            self.publish(&transfer)
        } else {
            Err(io::Error::other("Download interrupted"))
        };
        if result.is_ok() || !success {
            let _ = fs::remove_file(&transfer.stage);
            if let Some(dir) = transfer.stage.parent() {
                let _ = fs::remove_dir(dir);
            }
        }
        Some(result.map_err(|error| error.to_string()))
    }

    fn publish(&self, transfer: &Transfer) -> io::Result<PathBuf> {
        for _ in 0..8 {
            let path = resolve_unique_download_path(&transfer.target, &transfer.name);
            match fs::hard_link(&transfer.stage, &path) {
                Ok(()) => return Ok(path),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "Download destination already exists",
        ))
    }
}

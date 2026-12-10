#[cfg(target_os = "linux")]
use std::cell::Cell;
#[cfg(target_os = "macos")]
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
#[cfg(any(target_os = "macos", test))]
use std::{fs, io, os::unix::fs::DirBuilderExt, path::Path};

#[cfg(any(target_os = "macos", test))]
use roletab_core::downloads::resolve_unique_download_path;
#[cfg(any(target_os = "macos", test))]
use uuid::Uuid;

use super::web_url;

pub type Completion = Rc<dyn Fn(Result<PathBuf, String>)>;

#[cfg(any(target_os = "macos", test))]
struct Transfer {
    stage: PathBuf,
    target: PathBuf,
    name: String,
}

#[cfg(any(target_os = "macos", test))]
impl Transfer {
    #[cfg(target_os = "macos")]
    fn prepare(url: &str, name: &Path) -> Option<Self> {
        web_url(url)?;
        let target = dirs::download_dir()
            .or_else(|| dirs::home_dir().map(|home| home.join("Downloads")))?
            .join(super::APP_NAME);
        Self::stage(target, name).ok()
    }

    fn stage(target: PathBuf, name: &Path) -> io::Result<Self> {
        let name = name
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("download")
            .to_owned();
        let scratch = target.join(format!(".partial-{}", Uuid::new_v4()));
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&scratch)?;
        Ok(Self {
            stage: scratch.join("download"),
            target,
            name,
        })
    }

    fn finish(self, success: bool) -> Result<PathBuf, String> {
        let result = if success {
            self.publish()
        } else {
            Err(io::Error::other("Download interrupted"))
        };
        if result.is_ok() || !success {
            let _ = fs::remove_file(&self.stage);
            if let Some(dir) = self.stage.parent() {
                let _ = fs::remove_dir(dir);
            }
        }
        result.map_err(|error| error.to_string())
    }

    fn publish(&self) -> io::Result<PathBuf> {
        for _ in 0..8 {
            let path = resolve_unique_download_path(&self.target, &self.name);
            match fs::hard_link(&self.stage, &path) {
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

#[cfg(target_os = "linux")]
pub fn attach_linux(context: &webkit2gtk::WebContext, on_complete: Completion) {
    use webkit2gtk::{DownloadExt, URIRequestExt, WebContextExt};

    context.connect_download_started(move |_, download| {
        // Use the destination selected by WebKitGTK and never replace an existing file.
        download.set_allow_overwrite(false);
        download.connect_response_notify(|download| {
            if download
                .request()
                .and_then(|request| request.uri())
                .and_then(|uri| web_url(&uri))
                .is_none()
            {
                download.cancel();
            }
        });
        let failed = Rc::new(Cell::new(false));
        let interrupted = Rc::clone(&failed);
        let on_failure = Rc::clone(&on_complete);
        download.connect_failed(move |_, _| {
            interrupted.set(true);
            on_failure(Err("Download interrupted".into()));
        });
        let on_success = Rc::clone(&on_complete);
        download.connect_finished(move |download| {
            if !failed.get() {
                let destination = download
                    .destination()
                    .and_then(|uri| local_download_path(&uri))
                    .ok_or_else(|| "Download destination is unavailable".into());
                on_success(destination);
            }
        });
    });
}

#[cfg(target_os = "linux")]
fn local_download_path(location: &str) -> Option<PathBuf> {
    if location.starts_with("file:") {
        return url::Url::parse(location).ok()?.to_file_path().ok();
    }
    let path = PathBuf::from(location);
    path.is_absolute().then_some(path)
}

#[cfg(target_os = "macos")]
pub fn attach_macos(
    builder: wry::WebViewBuilder<'_>,
    on_complete: Completion,
) -> wry::WebViewBuilder<'_> {
    let pending = Rc::new(RefCell::new(std::collections::HashMap::new()));
    let started = Rc::clone(&pending);
    builder
        .with_download_started_handler(move |url, path| {
            let mut started = started.borrow_mut();
            if started.contains_key(&url) {
                return false;
            }
            let Some(transfer) = Transfer::prepare(&url, path) else {
                return false;
            };
            path.clone_from(&transfer.stage);
            started.insert(url, transfer);
            true
        })
        .with_download_completed_handler(move |url, _, success| {
            if let Some(transfer) = pending.borrow_mut().remove(&url) {
                on_complete(transfer.finish(success));
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn resolves_only_local_native_destinations() {
        let expected = PathBuf::from("/tmp/test download.txt");
        assert_eq!(
            local_download_path("file:///tmp/test%20download.txt"),
            Some(expected.clone())
        );
        assert_eq!(
            local_download_path("/tmp/test download.txt"),
            Some(expected)
        );
        assert!(local_download_path("test.txt").is_none());
        assert!(local_download_path("file://remote/tmp/test.txt").is_none());
    }

    #[test]
    fn completed_transfers_with_the_same_name_keep_separate_contents() {
        let target = std::env::temp_dir().join(format!("browserin-transfer-{}", Uuid::new_v4()));
        let first = Transfer::stage(target.clone(), Path::new("same.txt")).unwrap();
        let second = Transfer::stage(target.clone(), Path::new("same.txt")).unwrap();
        let interrupted = Transfer::stage(target.clone(), Path::new("same.txt")).unwrap();
        fs::write(&first.stage, b"first").unwrap();
        fs::write(&second.stage, b"second").unwrap();
        fs::write(&interrupted.stage, b"partial").unwrap();
        let partial = interrupted.stage.clone();
        assert!(interrupted.finish(false).is_err());
        assert!(!partial.exists());
        let first = first.finish(true).unwrap();
        let second = second.finish(true).unwrap();
        assert_ne!(first, second);
        assert_eq!(fs::read(&first).unwrap(), b"first");
        assert_eq!(fs::read(&second).unwrap(), b"second");
        fs::remove_file(first).unwrap();
        fs::remove_file(second).unwrap();
        fs::remove_dir(target).unwrap();
    }
}

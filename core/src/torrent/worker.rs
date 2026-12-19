use super::*;

pub(super) enum WorkerCmd {
    StartMagnet {
        task_id: String,
        uri: String,
        save_dir: PathBuf,
    },
    StartBytes {
        task_id: String,
        bytes: Vec<u8>,
        save_dir: PathBuf,
    },
    Pause {
        task_id: String,
    },
    Resume {
        task_id: String,
        source_uri: String,
        bytes: Option<Vec<u8>>,
        save_dir: PathBuf,
    },
    Remove {
        task_id: String,
        delete_files: bool,
        fallback_entry: Box<TorrentTaskEntry>,
        fallback_meta_bytes: Option<Vec<u8>>,
    },
    UpdatePrefs {
        prefs: TorrentPreferences,
        restart_session: bool,
    },
    AddFinished {
        task_id: String,
        generation: u64,
        result: Result<Arc<ManagedTorrent>, String>,
    },
    Shutdown(Sender<()>),
}

pub(super) struct WorkerHandle {
    pub(super) tx: Sender<WorkerCmd>,
    pub(super) join: Option<JoinHandle<()>>,
}
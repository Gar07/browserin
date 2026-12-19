use super::*;
use std::thread::JoinHandle;

#[allow(clippy::too_many_arguments)]
pub(super) fn monitor_segment_progress(
    handles: &[JoinHandle<()>],
    controls: &Arc<Mutex<HashMap<String, Arc<DownloadControl>>>>,
    dl_id: &str,
    ctrl: &Arc<DownloadControl>,
    counters: &[Arc<AtomicU64>],
    entries: &Arc<Mutex<Vec<DownloadEntry>>>,
    on_update: &Arc<dyn Fn() + Send + Sync>,
    initial_dones: &[u64],
) {
    let mut last_bytes = initial_dones.iter().sum::<u64>();
    let mut last_tick = Instant::now();
    let mut smoothed_bps = 0_u64;
    while handles.iter().any(|h| !h.is_finished()) {
        std::thread::sleep(Duration::from_millis(250));
        if !controls
            .lock()
            .unwrap()
            .get(&dl_id)
            .is_some_and(|c| Arc::ptr_eq(c, &ctrl))
        {
            break;
        }
        let live_threads = handles.iter().filter(|h| !h.is_finished()).count().min(255) as u8;
        let total_done: u64 = counters.iter().map(|c| c.load(Ordering::Relaxed)).sum();
        let elapsed_ms = last_tick.elapsed().as_millis() as u64;
        if elapsed_ms >= 200 {
            let delta = total_done.saturating_sub(last_bytes);
            let inst = delta.saturating_mul(1000) / elapsed_ms.max(1);
            smoothed_bps = if smoothed_bps == 0 {
                inst
            } else {
                (smoothed_bps * 3 + inst * 2) / 5
            };
            last_bytes = total_done;
            last_tick = Instant::now();
        }
        {
            let mut guard = entries.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(item) = guard.iter_mut().find(|d| d.id == dl_id) {
                item.received_bytes = total_done;
                item.speed_bps = smoothed_bps;
                item.active_threads = live_threads;
            }
        }
        on_update();
    }
}
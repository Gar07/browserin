//! Universal WASAPI audio volume & mute control across Browserin and all child WebView2 process trees.

use std::collections::{HashMap, HashSet};

/// Pure helper expanding `roots` across `(pid, parent_pid)` edges to catch `msedgewebview2.exe`
/// audio utility processes spawned under each isolated profile browser process.
pub(crate) fn expand_process_tree_pids(edges: &[(u32, u32)], roots: &[u32]) -> HashSet<u32> {
    let mut children_by_parent: HashMap<u32, Vec<u32>> = HashMap::new();
    for &(pid, ppid) in edges {
        if pid != 0 && ppid != 0 && pid != ppid {
            children_by_parent.entry(ppid).or_default().push(pid);
        }
    }
    let mut result = HashSet::new();
    let mut stack: Vec<u32> = roots.iter().copied().filter(|&p| p != 0).collect();
    while let Some(cur) = stack.pop() {
        if result.insert(cur) {
            if let Some(kids) = children_by_parent.get(&cur) {
                for &k in kids {
                    if !result.contains(&k) {
                        stack.push(k);
                    }
                }
            }
        }
    }
    result
}

#[cfg(windows)]
fn collect_windows_process_edges() -> Vec<(u32, u32)> {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };

    let mut edges = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return edges;
        };
        let mut pe = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        if Process32FirstW(snap, &mut pe).is_ok() {
            loop {
                edges.push((pe.th32ProcessID, pe.th32ParentProcessID));
                if Process32NextW(snap, &mut pe).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
    }
    edges
}

/// Applies universal volume (`0..=100`) and mute state via Windows WASAPI to all active audio
/// sessions belonging to Browserin or any of its WebView2 child process trees.
#[cfg(windows)]
pub(crate) fn apply_universal_audio(webview_root_pids: &[u32], volume_pct: u8, muted: bool) {
    use windows::core::Interface;
    use windows::Win32::Media::Audio::{
        eMultimedia, eRender, IAudioSessionControl2, IAudioSessionManager2, IMMDeviceEnumerator,
        ISimpleAudioVolume, MMDeviceEnumerator,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

    let mut roots = Vec::with_capacity(webview_root_pids.len() + 1);
    roots.push(std::process::id());
    roots.extend_from_slice(webview_root_pids);
    let edges = collect_windows_process_edges();
    let owned_pids = expand_process_tree_pids(&edges, &roots);
    if owned_pids.is_empty() {
        return;
    }

    let level = (f32::from(volume_pct.min(100)) / 100.0).clamp(0.0, 1.0);
    let effective_mute = muted || volume_pct == 0;

    unsafe {
        let Ok(enumerator) = CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL) else {
            return;
        };
        let Ok(device) = enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) else {
            return;
        };
        let Ok(manager) = device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) else {
            return;
        };
        let Ok(sessions) = manager.GetSessionEnumerator() else {
            return;
        };
        let Ok(count) = sessions.GetCount() else {
            return;
        };
        for idx in 0..count {
            let Ok(ctrl) = sessions.GetSession(idx) else {
                continue;
            };
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let Ok(pid) = ctrl2.GetProcessId() else {
                continue;
            };
            if !owned_pids.contains(&pid) {
                continue;
            }
            if let Ok(vol_iface) = ctrl.cast::<ISimpleAudioVolume>() {
                let _ = vol_iface.SetMasterVolume(level, std::ptr::null());
                let _ = vol_iface.SetMute(effective_mute, std::ptr::null());
            }
        }
    }
}

#[cfg(not(windows))]
pub(crate) fn apply_universal_audio(_webview_root_pids: &[u32], _volume_pct: u8, _muted: bool) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_process_tree_to_child_audio_utilities() {
        let edges = vec![
            (100, 1),   // browserin.exe
            (200, 100), // webview2 manager
            (201, 200), // audio utility process
            (300, 1),   // webview2 root reported via BrowserProcessId
            (301, 300), // audio utility under profile B
            (999, 555), // unrelated OS app
        ];
        let owned = expand_process_tree_pids(&edges, &[100, 300]);
        assert!(owned.contains(&100));
        assert!(owned.contains(&200));
        assert!(owned.contains(&201));
        assert!(owned.contains(&300));
        assert!(owned.contains(&301));
        assert!(!owned.contains(&999));
    }
}

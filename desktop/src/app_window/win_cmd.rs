use super::*;

#[derive(Clone, Copy, Debug)]
pub(super) enum PendingWinCmd {
    Minimize,
    ToggleMaximize,
    Close,
}

pub(super) fn exec_pending_win_cmd(bundle: &WindowBundle) {
    let cmd = {
        let Ok(mut bw) = bundle.state.try_borrow_mut() else {
            return;
        };
        bw.pending_win_cmd.take()
    };
    let Some(cmd) = cmd else {
        return;
    };
    unsafe {
        match cmd {
            PendingWinCmd::Minimize => { let _ = ShowWindow(bundle.hwnd, SW_MINIMIZE); }
            PendingWinCmd::ToggleMaximize => {
                let sw = if IsZoomed(bundle.hwnd).as_bool() { SW_RESTORE } else { SW_MAXIMIZE };
                let _ = ShowWindow(bundle.hwnd, sw);
            }
            PendingWinCmd::Close => { let _ = DestroyWindow(bundle.hwnd); }
        }
    }
}

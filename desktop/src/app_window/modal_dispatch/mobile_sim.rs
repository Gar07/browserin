//! Mobile-sim custom device/coords modals.
//!
//! Child of `app_window::modal_dispatch`: reaches shell state/helpers via
//! `super::super::*`. Behavior is unchanged by the move.

use super::*;

pub(super) fn modal_mobile_sim(bundle: &WindowBundle, modal: PendingModal, hwnd: HWND, factories: Rc<D2dFactorySet>, palette: ThemePalette, _core: Arc<CoreContext>) {
    match modal {
        PendingModal::MobileCustomDevice(tid) => {
            let (iw, ih, idpr) = {
                let bw = bundle.state.borrow();
                bw.tabs
                    .iter()
                    .find(|x| x.entry.id == tid)
                    .map(|t| (t.mobile_sim.custom_width, t.mobile_sim.custom_height, t.mobile_sim.custom_dpr))
                    .unwrap_or((390, 844, 2.0))
            };
            if let Some((w, h, dpr)) = show_mobile_custom_device_modal(
                hwnd,
                factories,
                palette,
                iw,
                ih,
                idpr,
            ) {
                let mut bw = bundle.state.borrow_mut();
                if let Some(t) = bw.tabs.iter_mut().find(|x| x.entry.id == tid) {
                    t.mobile_sim.preset = DevicePresetId::Custom;
                    t.mobile_sim.custom_width = w;
                    t.mobile_sim.custom_height = h;
                    t.mobile_sim.custom_dpr = dpr;
                    t.last_mobile_sim_sig = None;
                }
                bw.layout_children();
                bw.repaint();
            }
        }

        PendingModal::MobileCustomCoords(tid) => {
            let (ilat, ilon, iacc) = {
                let bw = bundle.state.borrow();
                bw.tabs
                    .iter()
                    .find(|x| x.entry.id == tid)
                    .map(|t| (t.mobile_sim.geo.latitude, t.mobile_sim.geo.longitude, t.mobile_sim.geo.accuracy))
                    .unwrap_or((roletab_core::mobile_sim::MEDAN_BASE_LAT, roletab_core::mobile_sim::MEDAN_BASE_LON, 15.0))
            };
            if let Some((lat, lon, acc)) = show_mobile_custom_coords_modal(
                hwnd,
                factories,
                palette,
                ilat,
                ilon,
                iacc,
            ) {
                let mut bw = bundle.state.borrow_mut();
                if let Some(t) = bw.tabs.iter_mut().find(|x| x.entry.id == tid) {
                    t.mobile_sim.geo.set_custom_coords(lat, lon, acc);
                    t.last_mobile_sim_sig = None;
                }
                bw.layout_children();
                bw.repaint();
            }
        }
        _ => {}
    }
}

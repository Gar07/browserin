use super::*;
use super::confirm::*;
use super::modal::*;

pub(crate) fn show_download_url_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_url: &str,
    error_msg: Option<&str>,
) -> Option<(String, Option<String>)> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Unduh dari URL".into(),
            message: None,
            is_warning: false,
            confirm_label: "Mulai Unduh".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "URL Unduhan (http / https)".into(),
            second_label: "Nama File (opsional)".into(),
            empty_error: "URL unduhan tidak boleh kosong.".into(),
            initial_name: initial_url.into(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| {
        let fname = if r.default_url.trim().is_empty() {
            None
        } else {
            Some(r.default_url.trim().to_string())
        };
        (r.name, fname)
    })
}

pub(crate) fn show_torrent_prompt_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_input: &str,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Unduh Torrent".into(),
            message: None,
            is_warning: false,
            confirm_label: "Mulai Unduh".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: true,
            allow_empty_confirm: false,
            first_label: "Link magnet:? / URL .torrent / Path file".into(),
            second_label: String::new(),
            empty_error: "Masukkan tautan magnet, URL, atau pilih berkas .torrent.".into(),
            initial_name: initial_input.into(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Quick modal for adding a domain to the Ad Blocker whitelist (silent single input).
pub(crate) fn show_adblock_whitelist_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Tambah Whitelist".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: Some("Subdomain ikut dikecualikan (contoh: staging.company.com).".into()),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Nama Domain (contoh: example.com)".into(),
            second_label: String::new(),
            empty_error: "Domain whitelist tidak boleh kosong.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Quick modal for entering a custom universal audio volume percentage (`0` - `100`).
pub(crate) fn show_custom_sound_volume_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_val: &str,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Volume Suara Custom".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: Some("Masukkan angka bulat antara 0 (bisu) hingga 100 (%).".into()),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Persentase Volume (0 - 100)".into(),
            second_label: String::new(),
            empty_error: "Volume suara wajib diisi (0-100).".into(),
            initial_name: initial_val.to_string(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Quick modal for configuring the global Torrent SOCKS5 proxy (empty saves as Direct).
pub(crate) fn show_torrent_proxy_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    initial_proxy: &str,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Proxy Torrent (SOCKS5)".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: true,
            mask_inputs: false,
            single_hint: Some("Saat SOCKS5 aktif, DHT torrent otomatis dimatikan.".into()),
            allow_torrent_file: false,
            allow_empty_confirm: true,
            first_label: "Alamat SOCKS5 (contoh: 127.0.0.1:1080, kosong = Direct)".into(),
            second_label: String::new(),
            empty_error: String::new(),
            initial_name: initial_proxy.into(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

pub(crate) fn show_setup_browser_lock_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<(String, String)> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Atur Sandi Browser".into(),
            message: None,
            is_warning: false,
            confirm_label: "Simpan".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: false,
            mask_inputs: true,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Sandi Baru (min. 4 karakter)".into(),
            second_label: "Konfirmasi Sandi Baru".into(),
            empty_error: "Sandi browser tidak boleh kosong.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| (r.name, r.default_url))
}

pub(crate) fn show_disable_browser_lock_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Hapus Sandi Browser".into(),
            message: None,
            is_warning: false,
            confirm_label: "Hapus Sandi".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: true,
            mask_inputs: true,
            single_hint: Some("Menonaktifkan kunci tidak menghapus kata sandi situs tersimpan.".into()),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Masukkan Sandi Browser Saat Ini".into(),
            second_label: String::new(),
            empty_error: "Masukkan sandi browser saat ini.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

/// Two-field masked passphrase dialog for encrypted profile export
/// (audit item 5). The caller validates length/match and re-shows with an
/// error message, mirroring the browser-lock setup flow.
pub(crate) fn show_export_profile_passphrase_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<(String, String)> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Passphrase Ekspor Profil".into(),
            message: None,
            is_warning: false,
            confirm_label: "Enkripsi & Simpan".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: false,
            mask_inputs: true,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Passphrase Ekspor (min. 10 karakter)".into(),
            second_label: "Konfirmasi Passphrase".into(),
            empty_error: "Passphrase ekspor tidak boleh kosong.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| (r.name, r.default_url))
}

/// Single-field masked passphrase dialog for importing an encrypted
/// profile archive (audit item 5).
pub(crate) fn show_import_profile_passphrase_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    error_msg: Option<&str>,
) -> Option<String> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: "Impor Profil Terenkripsi".into(),
            message: None,
            is_warning: false,
            confirm_label: "Dekripsi & Impor".into(),
            secondary_label: None,
            show_name_input: true,
            single_input: true,
            mask_inputs: true,
            single_hint: Some(
                "Arsip ini terenkripsi. Tanpa passphrase yang benar, impor dibatalkan. Proxy/DNS arsip selalu direset."
                    .into(),
            ),
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Passphrase Arsip Ekspor".into(),
            second_label: String::new(),
            empty_error: "Masukkan passphrase arsip ekspor.".into(),
            initial_name: String::new(),
            initial_default_url: String::new(),
            presets: vec![],
            selected_color: String::new(),
            error_msg: error_msg.map(str::to_string),
        },
    )
    .map(|r| r.name)
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn show_profile_form_modal(
    owner: HWND,
    factories: Rc<D2dFactorySet>,
    palette: ThemePalette,
    title: &str,
    confirm_label: &str,
    presets: Vec<String>,
    initial_name: &str,
    initial_color: &str,
    initial_default_url: &str,
    error_msg: Option<&str>,
) -> Option<ProfileFormResult> {
    run_modal(
        owner,
        factories,
        palette,
        ModalSpec {
            title: title.into(),
            message: None,
            is_warning: false,
            confirm_label: confirm_label.into(),
            secondary_label: None,
            show_name_input: true,
            single_input: false,
            mask_inputs: false,
            single_hint: None,
            allow_torrent_file: false,
            allow_empty_confirm: false,
            first_label: "Nama Profil".into(),
            second_label: "URL Default (opsional)".into(),
            empty_error: "Nama profil tidak boleh kosong.".into(),
            initial_name: initial_name.into(),
            initial_default_url: initial_default_url.into(),
            presets,
            selected_color: initial_color.into(),
            error_msg: error_msg.map(str::to_string),
        },
    )
}


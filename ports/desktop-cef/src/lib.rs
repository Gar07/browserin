mod cef_host;
mod config;
mod isolation_probe;
#[cfg(target_os = "macos")]
mod mac_app;
mod migration;
mod platform;
mod registration;
mod scheme;
mod simulation;
mod state;

use std::path::PathBuf;

use cef::args::Args;
use cef::*;

use cef_host::{BrowserinApp, LaunchConfig};
use config::{cef_app_data_root, parse_cli_args, CliAction, ProbePhase, BUILD_VERSION};

fn temp_smoke_dir() -> PathBuf {
    std::env::temp_dir().join(format!("browserin-cef-smoke-{}", uuid::Uuid::new_v4()))
}

fn default_local_base_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(target_os = "macos")]
    {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .map(|h| h.join("Library").join("Application Support"))
            .unwrap_or_else(std::env::temp_dir)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(PathBuf::from)
                    .map(|h| h.join(".local").join("share"))
            })
            .unwrap_or_else(std::env::temp_dir)
    }
}

fn default_roaming_base_dir() -> PathBuf {
    #[cfg(windows)]
    {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(default_local_base_dir)
    }
    #[cfg(not(windows))]
    {
        default_local_base_dir()
    }
}

#[cfg(not(windows))]
pub fn run() {
    run_browser(std::ptr::null_mut());
}

// CEF's bootstrap.exe initializes the Windows sandbox before loading our DLL.
#[cfg(windows)]
#[no_mangle]
unsafe extern "C" fn RunWinMain(
    _instance: sys::HINSTANCE,
    _command_line: *mut u16,
    _show: i32,
    sandbox_info: *mut u8,
    _version_info: *const std::ffi::c_void,
) -> i32 {
    if sandbox_info.is_null() {
        return 1;
    }
    run_browser(sandbox_info);
    0
}

#[test]
#[cfg(windows)]
fn windows_bootstrap_rejects_missing_sandbox() {
    let code = unsafe {
        RunWinMain(
            sys::HINSTANCE::default(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null(),
        )
    };
    assert_eq!(code, 1);
}

fn run_browser(sandbox_info: *mut u8) {
    let raw_args: Vec<String> = std::env::args().collect();
    let is_cef_subprocess = raw_args.iter().any(|arg| arg.starts_with("--type="));

    let action = parse_cli_args(&raw_args);
    if !is_cef_subprocess {
        match &action {
            CliAction::Version => {
                println!("{BUILD_VERSION}");
                return;
            }
            CliAction::MigrateCheck => {
                let local_base = default_local_base_dir();
                let roaming_base = default_roaming_base_dir();
                let data_root = cef_app_data_root(&local_base);
                match migration::migrate_legacy_v1_if_needed(&local_base, &roaming_base, &data_root)
                {
                    Ok(report) => {
                        println!(
                            "{}",
                            serde_json::to_string(&report).unwrap_or_else(|_| "{}".to_owned())
                        );
                        return;
                    }
                    Err(e) => {
                        eprintln!("Browserin CEF migration error: {e}");
                        std::process::exit(1);
                    }
                }
            }
            CliAction::IsolationProbe(ProbePhase::Orchestrate) => {
                std::process::exit(isolation_probe::run_orchestrator());
            }
            _ => {}
        }
    }

    #[cfg(target_os = "macos")]
    let _loader = {
        let exe = std::env::current_exe().expect("gagal menemukan lokasi executable");
        let loader = cef::library_loader::LibraryLoader::new(&exe, false);
        if !loader.load() {
            eprintln!("Browserin CEF: gagal memuat framework runtime");
            std::process::exit(1);
        }
        loader
    };

    let _ = api_hash(sys::CEF_API_VERSION_LAST, 0);

    #[cfg(target_os = "macos")]
    mac_app::ensure_mac_application();

    let (launch, temp_dir, root_cache) = match action {
        CliAction::Launch {
            initial_url,
            smoke_test: true,
            ..
        } => {
            let dir = temp_smoke_dir();
            (
                LaunchConfig::SmokeTest { initial_url },
                Some(dir.clone()),
                dir,
            )
        }
        CliAction::Launch {
            initial_url,
            smoke_test: false,
            shell_smoke,
        } => {
            let local_base = default_local_base_dir();
            let dir = if shell_smoke {
                temp_smoke_dir()
            } else {
                let root = cef_app_data_root(&local_base);
                if !is_cef_subprocess {
                    if let Err(error) = migration::migrate_legacy_v1_if_needed(
                        &local_base,
                        &default_roaming_base_dir(),
                        &root,
                    ) {
                        eprintln!("Browserin CEF migration error: {error}");
                        std::process::exit(1);
                    }
                }
                root
            };
            let profiles_root = dir.join("profiles");
            (
                LaunchConfig::Shell {
                    initial_url,
                    data_root: dir.clone(),
                    shell_smoke,
                },
                shell_smoke.then_some(dir),
                profiles_root,
            )
        }
        CliAction::IsolationProbe(ProbePhase::Write { dir, base_url }) => {
            let profiles_root = dir.join("profiles");
            (
                LaunchConfig::IsolationProbe {
                    write_phase: true,
                    probe_dir: dir,
                    base_url,
                },
                None,
                profiles_root,
            )
        }
        CliAction::IsolationProbe(ProbePhase::Verify { dir, base_url }) => {
            let profiles_root = dir.join("profiles");
            (
                LaunchConfig::IsolationProbe {
                    write_phase: false,
                    probe_dir: dir,
                    base_url,
                },
                None,
                profiles_root,
            )
        }
        CliAction::Version
        | CliAction::MigrateCheck
        | CliAction::IsolationProbe(ProbePhase::Orchestrate) => {
            // Subprocess CEF tidak seharusnya masuk ke jalur ini, sediakan fallback aman.
            let dir = cef_app_data_root(&default_local_base_dir());
            let profiles_root = dir.join("profiles");
            (
                LaunchConfig::Shell {
                    initial_url: "about:blank".to_owned(),
                    data_root: dir,
                    shell_smoke: false,
                },
                None,
                profiles_root,
            )
        }
    };

    let args = Args::new();
    let mut app = BrowserinApp::new(launch);

    let sub_code = execute_process(Some(args.as_main_args()), Some(&mut app), sandbox_info);
    if sub_code >= 0 {
        std::process::exit(sub_code);
    }

    let _ = std::fs::create_dir_all(&root_cache);

    // Pastikan stdout di-flush agar log sinkron di Windows saat piped.
    use std::io::Write;
    let _ = std::io::stdout().flush();

    let settings = Settings {
        // Windows bootstrap, macOS helper and Linux namespaces respectively.
        // A sandbox initialization error must not trigger an unsandboxed retry.
        no_sandbox: 0,
        root_cache_path: CefString::from(root_cache.to_string_lossy().as_ref()),
        ..Default::default()
    };

    if initialize(
        Some(args.as_main_args()),
        Some(&settings),
        Some(&mut app),
        sandbox_info,
    ) == 0
    {
        eprintln!("Browserin CEF: inisialisasi runtime gagal");
        std::process::exit(1);
    }

    run_message_loop();
    shutdown();

    if let Some(dir) = temp_dir {
        let _ = std::fs::remove_dir_all(dir);
    }
}

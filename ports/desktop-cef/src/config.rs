use std::path::{Path, PathBuf};

use roletab_core::profile::sanitize_profile_key;
use roletab_core::state::extract_cli_launch_target;

pub const BUILD_VERSION: &str = match option_env!("BROWSERIN_BUILD_VERSION") {
    Some(version) => version,
    None => env!("CARGO_PKG_VERSION"),
};

pub const APP_TITLE: &str = "Browserin";
pub const DATA_DIR_ID: &str = "com.browserin.browser.cef-preview";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProbePhase {
    Orchestrate,
    Write { dir: PathBuf, base_url: String },
    Verify { dir: PathBuf, base_url: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CliAction {
    Version,
    MigrateCheck,
    IsolationProbe(ProbePhase),
    Launch {
        initial_url: String,
        smoke_test: bool,
        shell_smoke: bool,
    },
}

fn flag_value(args: &[String], prefix: &str) -> Option<String> {
    args.iter()
        .skip(1)
        .find_map(|arg| arg.strip_prefix(prefix).map(ToOwned::to_owned))
}

/// Parses process arguments while ignoring CEF subprocess switches and validating URLs.
pub fn parse_cli_args(args: &[String]) -> CliAction {
    if args.iter().skip(1).any(|arg| arg == "--version") {
        return CliAction::Version;
    }

    if args.iter().skip(1).any(|arg| arg == "--migrate-check") {
        return CliAction::MigrateCheck;
    }

    if let (Some(phase), Some(dir), Some(base_url)) = (
        flag_value(args, "--isolation-probe-phase="),
        flag_value(args, "--probe-dir="),
        flag_value(args, "--probe-url="),
    ) {
        let dir_path = PathBuf::from(dir);
        return match phase.as_str() {
            "write" => CliAction::IsolationProbe(ProbePhase::Write {
                dir: dir_path,
                base_url,
            }),
            "verify" => CliAction::IsolationProbe(ProbePhase::Verify {
                dir: dir_path,
                base_url,
            }),
            _ => CliAction::IsolationProbe(ProbePhase::Orchestrate),
        };
    }

    if args.iter().skip(1).any(|arg| arg == "--isolation-probe") {
        return CliAction::IsolationProbe(ProbePhase::Orchestrate);
    }

    let smoke_test = args.iter().skip(1).any(|arg| arg == "--smoke-test");
    let shell_smoke = args.iter().skip(1).any(|arg| arg == "--shell-smoke");
    let initial_url = extract_cli_launch_target(args).unwrap_or_else(|| "about:blank".to_owned());

    CliAction::Launch {
        initial_url,
        smoke_test,
        shell_smoke,
    }
}

/// Returns the isolated application root directory for the CEF preview shell.
pub fn cef_app_data_root(base_local: &Path) -> PathBuf {
    base_local.join(DATA_DIR_ID)
}

/// Resolves an isolated profile cache path directly beneath `data_root/profiles/<profile_id>`.
pub fn cef_profile_dir_under(data_root: &Path, profile_id: &str) -> Result<PathBuf, String> {
    // Never silently map a different identifier onto an existing profile.
    if sanitize_profile_key(profile_id) != profile_id {
        return Err("ID profil tidak valid untuk direktori cache CEF.".to_owned());
    }
    let root = data_root.join("profiles");
    let dir = root.join(profile_id);
    if root.is_symlink() || dir.is_symlink() {
        return Err("Direktori profil berupa tautan simbolis.".to_owned());
    }
    Ok(dir)
}

/// Resolves an isolated profile cache path or rejects an invalid ID.
#[cfg_attr(not(test), allow(dead_code))]
pub fn cef_profile_cache_dir(base_local: &Path, profile_id: &str) -> Result<PathBuf, String> {
    cef_profile_dir_under(&cef_app_data_root(base_local), profile_id)
}

/// Returns the default initial window dimensions for CEF Views (`width`, `height`).
pub const fn default_window_size() -> (i32, i32) {
    (1280, 820)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_version_smoke_and_validated_urls() {
        let ver = parse_cli_args(&["browserin-cef".into(), "--version".into()]);
        assert_eq!(ver, CliAction::Version);

        let mig = parse_cli_args(&["browserin-cef".into(), "--migrate-check".into()]);
        assert_eq!(mig, CliAction::MigrateCheck);

        let smoke = parse_cli_args(&["browserin-cef".into(), "--smoke-test".into()]);
        assert_eq!(
            smoke,
            CliAction::Launch {
                initial_url: "about:blank".into(),
                smoke_test: true,
                shell_smoke: false,
            }
        );

        let nav = parse_cli_args(&[
            "browserin-cef".into(),
            "--type=renderer".into(),
            "https://example.test/login".into(),
        ]);
        assert_eq!(
            nav,
            CliAction::Launch {
                initial_url: "https://example.test/login".into(),
                smoke_test: false,
                shell_smoke: false,
            }
        );

        let blocked = parse_cli_args(&["browserin-cef".into(), "javascript:alert(1)".into()]);
        assert_eq!(
            blocked,
            CliAction::Launch {
                initial_url: "about:blank".into(),
                smoke_test: false,
                shell_smoke: false,
            }
        );

        assert_eq!(
            parse_cli_args(&["browserin-cef".into(), "--isolation-probe".into()]),
            CliAction::IsolationProbe(ProbePhase::Orchestrate)
        );
        assert_eq!(
            parse_cli_args(&[
                "browserin-cef".into(),
                "--isolation-probe-phase=verify".into(),
                "--probe-dir=/tmp/probe".into(),
                "--probe-url=http://127.0.0.1:8080".into(),
            ]),
            CliAction::IsolationProbe(ProbePhase::Verify {
                dir: PathBuf::from("/tmp/probe"),
                base_url: "http://127.0.0.1:8080".into(),
            })
        );
    }

    #[test]
    fn isolates_cef_profile_cache_dirs_and_rejects_traversal() {
        let base = Path::new("tmp-local");
        let dir = cef_profile_cache_dir(base, "663aa5d5-0593-4c2b-92fb-475ad4dca743").unwrap();
        assert_eq!(
            dir,
            base.join(DATA_DIR_ID)
                .join("profiles")
                .join("663aa5d5-0593-4c2b-92fb-475ad4dca743")
        );

        for invalid in ["", "   ", "../etc", "a\\b", "a/b", ".", "_admin", "admin ", "a:b"] {
            assert!(cef_profile_cache_dir(base, invalid).is_err(), "{invalid:?}");
        }
    }
}

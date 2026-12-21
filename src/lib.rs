use std::fs;
use zed_extension_api::LanguageServerId;
use zed_extension_api::{self as zed, Result};

const BINARY_NAME: &str = "crate-helper-lsp";
const GITHUB_REPO: &str = "hereparvezali/crate-helper";

struct CrateHelperExtension {
    cached_binary_path: Option<String>,
}

impl CrateHelperExtension {
    fn language_server_binary_path(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<String> {
        if let Some(path) = &self.cached_binary_path {
            if fs::metadata(path).is_ok_and(|stat| stat.is_file()) {
                return Ok(path.clone());
            }
        }

        // 1. Check if binary is in PATH
        if let Some(path) = worktree.which(BINARY_NAME) {
            self.cached_binary_path = Some(path.clone());
            return Ok(path);
        }

        // 2. Check ~/.cargo/bin or ~/.local/bin
        if let Ok(home) = std::env::var("HOME") {
            let cargo_bin = format!("{home}/.cargo/bin/{BINARY_NAME}");
            if fs::metadata(&cargo_bin).is_ok_and(|stat| stat.is_file()) {
                self.cached_binary_path = Some(cargo_bin.clone());
                return Ok(cargo_bin);
            }

            let local_bin = format!("{home}/.local/bin/{BINARY_NAME}");
            if fs::metadata(&local_bin).is_ok_and(|stat| stat.is_file()) {
                self.cached_binary_path = Some(local_bin.clone());
                return Ok(local_bin);
            }
        }

        // 3. Download prebuilt binary from GitHub Releases
        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let release = zed::latest_github_release(
            GITHUB_REPO,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: false,
            },
        )?;

        let (platform, arch) = zed::current_platform();
        let (os_str, ext, file_type) = match platform {
            zed::Os::Mac => ("macos", "tar.gz", zed::DownloadedFileType::GzipTar),
            zed::Os::Linux => ("linux", "tar.gz", zed::DownloadedFileType::GzipTar),
            zed::Os::Windows => ("windows", "zip", zed::DownloadedFileType::Zip),
        };
        let arch_str = match arch {
            zed::Architecture::Aarch64 => "aarch64",
            zed::Architecture::X8664 => "x86_64",
            zed::Architecture::X86 => return Err("unsupported architecture: x86".into()),
        };

        let asset_name = format!("{BINARY_NAME}-{os_str}-{arch_str}.{ext}");
        let asset = release
            .assets
            .iter()
            .find(|a| a.name == asset_name)
            .ok_or_else(|| format!("no release asset found matching '{asset_name}'"))?;

        let version_dir = format!("{BINARY_NAME}-{}", release.version);
        let bin_filename = match platform {
            zed::Os::Windows => format!("{BINARY_NAME}.exe"),
            _ => BINARY_NAME.to_string(),
        };
        let binary_path = format!("{version_dir}/{bin_filename}");

        if !fs::metadata(&binary_path).is_ok_and(|stat| stat.is_file()) {
            zed::set_language_server_installation_status(
                language_server_id,
                &zed::LanguageServerInstallationStatus::Downloading,
            );

            zed::download_file(&asset.download_url, &version_dir, file_type)
                .map_err(|e| format!("failed to download {asset_name}: {e}"))?;

            zed::make_file_executable(&binary_path)?;

            // Clean up older downloaded versions
            if let Ok(entries) = fs::read_dir(".") {
                for entry in entries.flatten() {
                    let name = entry.file_name();
                    if let Some(name_str) = name.to_str() {
                        if name_str.starts_with(&format!("{BINARY_NAME}-"))
                            && name_str != version_dir
                        {
                            let _ = fs::remove_dir_all(entry.path());
                        }
                    }
                }
            }
        }

        self.cached_binary_path = Some(binary_path.clone());
        Ok(binary_path)
    }
}

impl zed::Extension for CrateHelperExtension {
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
    }

    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        let binary_path = self.language_server_binary_path(language_server_id, worktree)?;
        Ok(zed::Command {
            command: binary_path,
            args: Vec::new(),
            env: Vec::new(),
        })
    }
}

zed::register_extension!(CrateHelperExtension);

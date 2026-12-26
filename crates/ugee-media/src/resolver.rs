use crate::MediaResolveError;
use serde::{Deserialize, Serialize};
use std::{
    env, fs,
    path::{Path, PathBuf},
};

/// Classificação lexical do caminho original.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MediaPathKind {
    /// Caminho absoluto reconhecido pelo sistema operacional atual.
    Absolute,
    /// Caminho absoluto Windows (drive, ex.: `D:\Media\a.png`).
    WindowsAbsolute,
    /// Caminho UNC Windows (ex.: `\\server\share\a.png`).
    Unc,
    /// Caminho iniciado por `~/` ou `~\`.
    HomeRelative,
    /// Caminho relativo à pasta-base informada ao resolver.
    Relative,
}

/// Resultado da verificação do destino.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MediaAvailability {
    File,
    Directory,
    Missing,
    Inaccessible,
    Other,
}

/// Uma referência de mídia já resolvida para o sistema de arquivos.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMediaAsset {
    pub original_path: String,
    pub resolved_path: String,
    pub path_kind: MediaPathKind,
    pub availability: MediaAvailability,
}

/// Resolve referências de mídia sem carregar os arquivos.
///
/// Por padrão, caminhos relativos são resolvidos em relação ao diretório
/// informado no construtor. No fluxo de gamelists, use a pasta que contém
/// `gamelist.xml` como base.
///
/// Os caminhos são preservados lexicalmente: não há canonicalização,
/// remoção de `..`, expansão de variáveis do GPBOX ou acesso à rede.
#[derive(Clone, Debug)]
pub struct MediaResolver {
    base_dir: PathBuf,
    home_dir: Option<PathBuf>,
}

impl MediaResolver {
    pub fn new(base_dir: impl Into<PathBuf>) -> Self {
        Self {
            base_dir: base_dir.into(),
            home_dir: discover_home_dir(),
        }
    }

    /// Permite informar explicitamente HOME, útil em testes e instalações
    /// portáteis. Passe `None` para desabilitar a expansão de `~`.
    pub fn with_home_dir(mut self, home_dir: Option<PathBuf>) -> Self {
        self.home_dir = home_dir;
        self
    }

    pub fn base_dir(&self) -> &Path {
        &self.base_dir
    }

    pub fn home_dir(&self) -> Option<&Path> {
        self.home_dir.as_deref()
    }

    pub fn resolve(&self, original_path: &str) -> Result<ResolvedMediaAsset, MediaResolveError> {
        let original_path = original_path.trim();
        if original_path.is_empty() {
            return Err(MediaResolveError::EmptyPath);
        }

        let path_kind = classify_media_path(original_path);
        let resolved = match path_kind {
            MediaPathKind::Absolute | MediaPathKind::WindowsAbsolute | MediaPathKind::Unc => {
                PathBuf::from(original_path)
            }
            MediaPathKind::Relative => self.base_dir.join(original_path),
            MediaPathKind::HomeRelative => {
                let Some(home_dir) = self.home_dir.as_ref() else {
                    return Err(MediaResolveError::HomeDirectoryUnavailable {
                        original_path: original_path.to_owned(),
                    });
                };

                let remainder = original_path
                    .strip_prefix("~/")
                    .or_else(|| original_path.strip_prefix("~\\"))
                    .or_else(|| original_path.strip_prefix('~'))
                    .unwrap_or_default();

                home_dir.join(remainder)
            }
        };

        let availability = inspect_path(&resolved);

        Ok(ResolvedMediaAsset {
            original_path: original_path.to_owned(),
            resolved_path: resolved.to_string_lossy().into_owned(),
            path_kind,
            availability,
        })
    }
}

impl Default for MediaResolver {
    fn default() -> Self {
        Self::new(PathBuf::from("."))
    }
}

/// Classifica o caminho sem depender do sistema operacional hospedeiro.
///
/// Isso permite reconhecer `D:\...` e caminhos UNC também em testes que
/// estejam sendo executados em Linux.
pub fn classify_media_path(value: &str) -> MediaPathKind {
    let value = value.trim();

    if value.starts_with("\\\\") || (cfg!(windows) && value.starts_with("//")) {
        return MediaPathKind::Unc;
    }

    if is_windows_drive_absolute(value) {
        return MediaPathKind::WindowsAbsolute;
    }

    if value.starts_with("~/") || value.starts_with("~\\") || value == "~" {
        return MediaPathKind::HomeRelative;
    }

    // Preserve POSIX-rooted paths even when inspection runs on Windows.
    if value.starts_with('/') || Path::new(value).is_absolute() {
        return MediaPathKind::Absolute;
    }

    MediaPathKind::Relative
}

fn is_windows_drive_absolute(value: &str) -> bool {
    let bytes = value.as_bytes();

    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn discover_home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE")
        .or_else(|| env::var_os("HOME"))
        .map(PathBuf::from)
}

fn inspect_path(path: &Path) -> MediaAvailability {
    match fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => MediaAvailability::File,
        Ok(metadata) if metadata.is_dir() => MediaAvailability::Directory,
        Ok(_) => MediaAvailability::Other,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => MediaAvailability::Missing,
        Err(_) => MediaAvailability::Inaccessible,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temporary_directory(label: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("ugee-media-{label}-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn classifies_relative_home_windows_and_unc_paths() {
        assert_eq!(
            classify_media_path("./images/cover.png"),
            MediaPathKind::Relative
        );
        assert_eq!(
            classify_media_path("~/Media/cover.png"),
            MediaPathKind::HomeRelative
        );
        assert_eq!(
            classify_media_path(r"~\Media\cover.png"),
            MediaPathKind::HomeRelative
        );
        assert_eq!(
            classify_media_path(r"D:\GPBOX\media\cover.png"),
            MediaPathKind::WindowsAbsolute
        );
        assert_eq!(
            classify_media_path("D:/GPBOX/media/cover.png"),
            MediaPathKind::WindowsAbsolute
        );
        assert_eq!(
            classify_media_path(r"\\server\share\cover.png"),
            MediaPathKind::Unc
        );
        assert_eq!(
            classify_media_path("/opt/ugee/cover.png"),
            MediaPathKind::Absolute
        );
    }

    #[test]
    fn slash_style_unc_is_platform_sensitive() {
        if cfg!(windows) {
            assert_eq!(
                classify_media_path("//server/share/file.png"),
                MediaPathKind::Unc
            );
        } else {
            assert_eq!(
                classify_media_path("//server/share/file.png"),
                MediaPathKind::Absolute
            );
        }
    }

    #[test]
    fn resolves_relative_path_against_the_gamelist_directory() {
        let base = temporary_directory("relative");
        let media_dir = base.join("images");
        fs::create_dir_all(&media_dir).unwrap();
        let image_path = media_dir.join("cover.png");
        fs::write(&image_path, b"test").unwrap();

        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let resolved = resolver.resolve("./images/cover.png").unwrap();

        assert_eq!(PathBuf::from(&resolved.resolved_path), image_path);
        assert_eq!(resolved.path_kind, MediaPathKind::Relative);
        assert_eq!(resolved.availability, MediaAvailability::File);

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn expands_home_relative_paths_using_explicit_home_directory() {
        let base = temporary_directory("home-base");
        let home = temporary_directory("home-root");
        let media_dir = home.join("Media");
        fs::create_dir_all(&media_dir).unwrap();
        let image_path = media_dir.join("cover.png");
        fs::write(&image_path, b"test").unwrap();

        let resolver = MediaResolver::new(base.clone()).with_home_dir(Some(home.clone()));
        let resolved = resolver.resolve("~/Media/cover.png").unwrap();

        assert_eq!(PathBuf::from(&resolved.resolved_path), image_path);
        assert_eq!(resolved.path_kind, MediaPathKind::HomeRelative);
        assert_eq!(resolved.availability, MediaAvailability::File);

        fs::remove_dir_all(base).unwrap();
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn reports_missing_files_without_failing_resolution() {
        let base = temporary_directory("missing");
        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let resolved = resolver.resolve("./images/not-found.png").unwrap();

        assert_eq!(resolved.availability, MediaAvailability::Missing);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reports_directories_separately_from_files() {
        let base = temporary_directory("directory");
        fs::create_dir_all(base.join("images")).unwrap();

        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let resolved = resolver.resolve("./images").unwrap();

        assert_eq!(resolved.availability, MediaAvailability::Directory);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn does_not_rewrite_windows_absolute_paths() {
        let base = temporary_directory("windows-path");
        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let original = r"D:\GPBOX\media\saturn\cover.png";
        let resolved = resolver.resolve(original).unwrap();

        assert_eq!(resolved.original_path, original);
        assert_eq!(resolved.resolved_path, original);
        assert_eq!(resolved.path_kind, MediaPathKind::WindowsAbsolute);
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn errors_when_home_path_cannot_be_expanded() {
        let base = temporary_directory("no-home");
        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let error = resolver.resolve("~/Media/cover.png").unwrap_err();

        assert!(matches!(
            error,
            MediaResolveError::HomeDirectoryUnavailable { .. }
        ));
        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn rejects_empty_references() {
        let base = temporary_directory("empty");
        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let error = resolver.resolve("   ").unwrap_err();

        assert_eq!(error, MediaResolveError::EmptyPath);
        fs::remove_dir_all(base).unwrap();
    }
}

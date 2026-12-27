//! Descoberta e preparação do RetroArch + Stella para ROMs Atari 2600.
//!
//! Este módulo não contém ainda um núcleo MOS 6507/TIA/RIOT nativo. Ele prepara
//! uma chamada direta ao RetroArch, sem shell, preservando a ROM como um único
//! argumento para suportar caminhos com espaços.

use std::{
    env,
    path::{Path, PathBuf},
};
use ugee_core::PreparedLaunch;

/// Resolve o executável e os argumentos do Atari 2600.
///
/// Preserva a configuração GPBOX quando ela é válida. Para RetroArch + Stella,
/// aplica também as opções de tela cheia e áudio específicas do Atari 2600.
pub(crate) fn resolve_launch(
    mut prepared: PreparedLaunch,
    installation_root: Option<&Path>,
) -> Result<PreparedLaunch, String> {
    if !is_atari_stella_launch(&prepared) {
        return Ok(prepared);
    }

    // Se o catálogo já aponta para um RetroArch válido, mantém o executável e
    // seus argumentos, mas aplica o perfil de tela cheia/áudio do Atari.
    if executable_is_available(&prepared.program) {
        if is_retroarch_executable(&prepared.program) {
            let config = find_atari_runtime_config(installation_root)?;
            apply_atari_runtime_options(&mut prepared.args, &config);
        }
        return Ok(prepared);
    }

    let core_id = prepared
        .core_id
        .as_deref()
        .expect("uma seleção Stella válida sempre informa o core");

    let retroarch = find_retroarch_executable(installation_root).ok_or_else(|| {
        format!(
            "Atari 2600: o executável configurado ({}) não foi encontrado e o RetroArch não foi localizado. Verifique RetroArch\\retroarch.exe na raiz do UGEE.",
            prepared.program
        )
    })?;

    let core = find_stella_core(&retroarch, installation_root, core_id).ok_or_else(|| {
        let expected = stella_core_filename(core_id).unwrap_or("stella_libretro.dll");
        format!(
            "Atari 2600: RetroArch localizado em {}, mas o núcleo {} não foi encontrado. Esperado em emuladores\\atari2600\\{} ou na pasta cores do RetroArch.",
            retroarch.display(),
            core_id,
            expected
        )
    })?;

    let config = find_atari_runtime_config(installation_root)?;
    prepared.program = retroarch.to_string_lossy().into_owned();
    prepared.args = vec![
        "-f".to_owned(),
        format!("--appendconfig={}", config.to_string_lossy()),
        "-L".to_owned(),
        core.to_string_lossy().into_owned(),
        prepared.game_path.clone(),
    ];

    Ok(prepared)
}

fn is_retroarch_executable(program: &str) -> bool {
    Path::new(program)
        .file_stem()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("retroarch"))
}

fn find_atari_runtime_config(installation_root: Option<&Path>) -> Result<PathBuf, String> {
    let path = installation_root
        .map(|root| {
            root.join("emuladores")
                .join("atari2600")
                .join("retroarch-atari2600.cfg")
        })
        .filter(|candidate| candidate.is_file())
        .ok_or_else(|| {
            "Atari 2600: perfil de vídeo/áudio não encontrado em emuladores\\atari2600\\retroarch-atari2600.cfg. Extraia o pacote de configuração atualizado do UGEE.".to_owned()
        })?;
    Ok(path)
}

fn apply_atari_runtime_options(args: &mut Vec<String>, config: &Path) {
    // Evita duplicar as opções caso o catálogo já tenha argumentos RetroArch.
    if !args.iter().any(|arg| arg == "-f" || arg == "--fullscreen") {
        args.insert(0, "-f".to_owned());
    }
    let append_config = format!("--appendconfig={}", config.to_string_lossy());
    if !args.iter().any(|arg| arg.starts_with("--appendconfig")) {
        let insert_at = if args
            .first()
            .is_some_and(|arg| arg == "-f" || arg == "--fullscreen")
        {
            1
        } else {
            0
        };
        args.insert(insert_at, append_config);
    }
}

fn is_atari_stella_launch(prepared: &PreparedLaunch) -> bool {
    let platform_id = prepared
        .platform_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect::<String>();
    let emulator_id = prepared.emulator_id.trim();
    let core_id = prepared.core_id.as_deref().unwrap_or_default().trim();

    platform_id == "atari2600"
        && emulator_id.eq_ignore_ascii_case("libretro")
        && (core_id.eq_ignore_ascii_case("stella") || core_id.eq_ignore_ascii_case("stella2014"))
}

fn stella_core_filename(core_id: &str) -> Option<&'static str> {
    if core_id.eq_ignore_ascii_case("stella") {
        Some("stella_libretro.dll")
    } else if core_id.eq_ignore_ascii_case("stella2014") {
        Some("stella2014_libretro.dll")
    } else {
        None
    }
}

fn executable_is_available(program: &str) -> bool {
    let path = Path::new(program);
    if path.is_file() {
        return true;
    }

    if path.is_absolute() || path.components().count() > 1 {
        return executable_candidates(path)
            .iter()
            .any(|candidate| candidate.is_file());
    }

    find_program_on_path(program).is_some()
}

fn executable_candidates(path: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![path.to_path_buf()];
    if path.extension().is_none() {
        let extensions = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
        for extension in extensions
            .split(';')
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            candidates.push(PathBuf::from(format!(
                "{}{}",
                path.to_string_lossy(),
                extension
            )));
        }
    }
    candidates
}

fn find_program_on_path(program: &str) -> Option<PathBuf> {
    let path_value = env::var_os("PATH")?;
    for directory in env::split_paths(&path_value) {
        for candidate in executable_candidates(&directory.join(program)) {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_retroarch_executable(installation_root: Option<&Path>) -> Option<PathBuf> {
    if let Some(configured) = env::var_os("UGEE_RETROARCH_EXE") {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Some(path);
        }
    }

    let mut candidates = Vec::new();
    if let Some(root) = installation_root {
        candidates.extend([
            root.join("emuladores")
                .join("RetroArch")
                .join("retroarch.exe"),
            root.join("emuladores")
                .join("RetroArch-Win64")
                .join("retroarch.exe"),
            root.join("emuladores")
                .join("retroarch")
                .join("retroarch.exe"),
            root.join("RetroArch").join("retroarch.exe"),
            root.join("RetroArch-Win64").join("retroarch.exe"),
        ]);
    }

    if let Some(path) = candidates.iter().find(|candidate| candidate.is_file()) {
        return Some(path.clone());
    }

    if let Some(path) =
        find_program_on_path("retroarch.exe").or_else(|| find_program_on_path("retroarch"))
    {
        return Some(path);
    }

    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(directory) = env::var_os(variable) {
            let base = PathBuf::from(directory);
            candidates.push(base.join("RetroArch").join("retroarch.exe"));
            candidates.push(base.join("RetroArch-Win64").join("retroarch.exe"));
        }
    }

    if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        candidates.push(
            PathBuf::from(local_app_data)
                .join("Programs")
                .join("RetroArch")
                .join("retroarch.exe"),
        );
    }
    if let Some(app_data) = env::var_os("APPDATA") {
        candidates.push(
            PathBuf::from(app_data)
                .join("RetroArch")
                .join("retroarch.exe"),
        );
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}

fn find_stella_core(
    retroarch_executable: &Path,
    installation_root: Option<&Path>,
    core_id: &str,
) -> Option<PathBuf> {
    let filename = stella_core_filename(core_id)?;

    if let Some(configured) = env::var_os("UGEE_STELLA_CORE") {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Some(path);
        }
    }

    let mut candidates = Vec::new();

    // Estrutura padrão do UGEE: cada plataforma mantém seu próprio núcleo.
    // A cópia local da plataforma tem prioridade sobre cores globais do RetroArch.
    if let Some(root) = installation_root {
        candidates.push(root.join("emuladores").join("atari2600").join(filename));
    }

    if let Some(configured_directory) = env::var_os("UGEE_RETROARCH_CORES_DIR") {
        candidates.push(PathBuf::from(configured_directory).join(filename));
    }
    if let Some(directory) = retroarch_executable.parent() {
        candidates.push(directory.join("cores").join(filename));
    }
    if let Some(root) = installation_root {
        candidates.extend([
            root.join("emuladores")
                .join("RetroArch")
                .join("cores")
                .join(filename),
            root.join("emuladores")
                .join("RetroArch-Win64")
                .join("cores")
                .join(filename),
            root.join("emuladores")
                .join("retroarch")
                .join("cores")
                .join(filename),
            root.join("RetroArch").join("cores").join(filename),
            root.join("RetroArch-Win64").join("cores").join(filename),
            root.join("cores").join(filename),
        ]);
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn temporary_root(label: &str) -> PathBuf {
        let unique = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("relógio válido")
            .as_nanos();
        let path = env::temp_dir().join(format!("ugee-atari-{label}-{unique}"));
        fs::create_dir_all(&path).expect("criar diretório temporário");
        path
    }

    fn prepared(platform_id: &str, program: String) -> PreparedLaunch {
        PreparedLaunch {
            platform_id: platform_id.to_owned(),
            game_path: r"D:\Github\UGEE\roms\atari2600\Enduro.a26".to_owned(),
            emulator_id: "libretro".to_owned(),
            core_id: Some("stella".to_owned()),
            program,
            args: vec!["argumento-configurado".to_owned()],
        }
    }

    #[test]
    fn finds_root_retroarch_and_platform_local_stella_core() {
        let root = temporary_root("fallback");
        // Reproduz a organização solicitada: RetroArch na raiz e Stella
        // dentro da pasta específica do Atari 2600.
        let retroarch_dir = root.join("RetroArch");
        let atari_dir = root.join("emuladores").join("atari2600");
        fs::create_dir_all(&retroarch_dir).expect("criar pasta RetroArch na raiz");
        fs::create_dir_all(&atari_dir).expect("criar pasta específica Atari 2600");

        let retroarch = retroarch_dir.join("retroarch.exe");
        let stella = atari_dir.join("stella_libretro.dll");
        let config = atari_dir.join("retroarch-atari2600.cfg");
        fs::write(&retroarch, b"fake executable").expect("criar executável de teste");
        fs::write(&stella, b"fake core").expect("criar core de teste");
        fs::write(
            &config,
            "video_fullscreen = \"true\"\naudio_enable = \"true\"\n",
        )
        .expect("criar perfil de vídeo/áudio");

        let input = prepared(
            "atari2600",
            root.join("emulador-ausente.exe")
                .to_string_lossy()
                .into_owned(),
        );
        let resolved = resolve_launch(input, Some(&root)).expect("resolver fallback");

        assert_eq!(PathBuf::from(&resolved.program), retroarch);
        assert_eq!(
            resolved.args,
            vec![
                "-f".to_owned(),
                format!("--appendconfig={}", config.to_string_lossy()),
                "-L".to_owned(),
                stella.to_string_lossy().into_owned(),
                r"D:\Github\UGEE\roms\atari2600\Enduro.a26".to_owned(),
            ]
        );

        fs::remove_dir_all(root).expect("limpar diretório temporário");
    }

    #[test]
    fn applies_fullscreen_and_audio_profile_to_configured_retroarch() {
        let root = temporary_root("configured-retroarch");
        let retroarch_dir = root.join("RetroArch");
        let atari_dir = root.join("emuladores").join("atari2600");
        fs::create_dir_all(&retroarch_dir).expect("criar pasta RetroArch");
        fs::create_dir_all(&atari_dir).expect("criar pasta Atari");
        let retroarch = retroarch_dir.join("retroarch.exe");
        let config = atari_dir.join("retroarch-atari2600.cfg");
        fs::write(&retroarch, b"fake executable").expect("criar RetroArch de teste");
        fs::write(
            &config,
            "video_fullscreen = \"true\"\naudio_enable = \"true\"\n",
        )
        .expect("criar perfil");

        let mut input = prepared("atari2600", retroarch.to_string_lossy().into_owned());
        input.args = vec![
            "-L".to_owned(),
            "stella_libretro.dll".to_owned(),
            "Enduro.a26".to_owned(),
        ];

        let resolved = resolve_launch(input, Some(&root)).expect("aplicar perfil RetroArch");
        assert_eq!(
            resolved.args,
            vec![
                "-f".to_owned(),
                format!("--appendconfig={}", config.to_string_lossy()),
                "-L".to_owned(),
                "stella_libretro.dll".to_owned(),
                "Enduro.a26".to_owned(),
            ]
        );
        fs::remove_dir_all(root).expect("limpar diretório temporário");
    }

    #[test]
    fn preserves_a_valid_configured_emulator_and_its_arguments() {
        let root = temporary_root("configured");
        let configured = root.join("emulador-configurado.exe");
        fs::write(&configured, b"fake executable").expect("criar executável de teste");

        let mut input = prepared("atari2600", configured.to_string_lossy().into_owned());
        input.args = vec!["--custom".to_owned(), "argumento".to_owned()];

        let resolved = resolve_launch(input.clone(), Some(&root)).expect("preservar configuração");
        assert_eq!(resolved, input);

        fs::remove_dir_all(root).expect("limpar diretório temporário");
    }

    #[test]
    fn does_not_change_other_platforms() {
        let root = temporary_root("other-platform");
        let input = prepared(
            "psx",
            root.join("emulador-ausente.exe")
                .to_string_lossy()
                .into_owned(),
        );

        let resolved = resolve_launch(input.clone(), Some(&root))
            .expect("não aplicar o fallback a outra plataforma");
        assert_eq!(resolved, input);

        fs::remove_dir_all(root).expect("limpar diretório temporário");
    }

    #[test]
    fn resolves_the_supported_stella_core_filenames() {
        assert_eq!(stella_core_filename("stella"), Some("stella_libretro.dll"));
        assert_eq!(
            stella_core_filename("stella2014"),
            Some("stella2014_libretro.dll")
        );
        assert_eq!(stella_core_filename("outro"), None);
    }
}

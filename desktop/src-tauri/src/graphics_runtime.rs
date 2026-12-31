//! UGEE live graphics: renderer-side processing in RetroArch, not offline asset jobs.
use std::{
    fs::{self, OpenOptions},
    hash::{Hash, Hasher},
    io::{Read, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Profile {
    Original,
    Hd,
    Crt,
    Evolution,
    EvolutionCpu,
}

impl Profile {
    fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "original" => Ok(Self::Original),
            "aprimorado_hd" | "aprimorado_hd_gl" => Ok(Self::Hd),
            "crt_classic" | "crt_classic_gl" => Ok(Self::Crt),
            "evolution" => Ok(Self::Evolution),
            "evolution_cpu" => Ok(Self::EvolutionCpu),
            _ => Err(format!("Perfil gráfico inválido: {value}")),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::Hd => "aprimorado_hd",
            Self::Crt => "crt_classic",
            Self::Evolution => "evolution",
            Self::EvolutionCpu => "evolution-cpu",
        }
    }

    fn preset(self) -> &'static str {
        match self {
            Self::Original | Self::EvolutionCpu => "",
            Self::Hd => "hd",
            Self::Crt => "crt",
            Self::Evolution => "evolution",
        }
    }
}

fn path_text(path: &Path) -> Result<String, String> {
    let path = path.to_str().ok_or("Caminho não representável em UTF-8.")?;
    if path.contains(['"', '\n', '\r', '|']) {
        return Err("Caminho incompatível com a configuração do RetroArch.".into());
    }
    Ok(path.replace('\\', "/"))
}

fn config_value(text: &str, name: &str) -> Option<String> {
    text.lines()
        .filter_map(|line| {
            let (key, value) = line.trim().split_once('=')?;
            if key.trim() != name {
                return None;
            }
            let value = value.trim();
            let value = if let Some(value) = value.strip_prefix('"') {
                value.split('"').next().unwrap_or_default()
            } else {
                value.split('#').next().unwrap_or_default().trim()
            };
            Some(value.to_ascii_lowercase())
        })
        .next()
}

fn shader_format(driver: &str) -> Result<&'static str, String> {
    match driver {
        "gl" => Ok("glsl"),
        "glcore" | "vulkan" | "d3d10" | "d3d11" | "d3d12" | "metal" => Ok("slang"),
        _ => Err(format!(
            "O driver gráfico '{driver}' não suporta os shaders UGEE. No RetroArch, escolha gl, glcore, vulkan ou d3d11 em Configurações > Drivers > Vídeo, reinicie-o, ou use Original."
        )),
    }
}

fn option(args: &mut Vec<String>, name: &str) -> Result<Option<String>, String> {
    let mut previous = None;
    let prefix = format!("{name}=");
    let mut index = 0;
    while index < args.len() {
        if let Some(value) = args[index].strip_prefix(&prefix) {
            previous = Some(value.to_owned());
            args.remove(index);
        } else if args[index] == name {
            if index + 1 >= args.len() {
                return Err(format!("Argumento {name} sem valor."));
            }
            args.remove(index);
            previous = Some(args.remove(index));
        } else {
            index += 1;
        }
    }
    Ok(previous)
}

fn config_driver(path: &Path) -> Result<Option<String>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let text = fs::read_to_string(path)
        .map_err(|e| format!("Não foi possível ler {}: {e}", path.display()))?;
    Ok(config_value(&text, "video_driver"))
}

/// CPU softfilters can only receive software-rendered frames. Keep the list
/// conservative; a hardware-rendered core must not be forced through this path.
pub(super) fn cpu_supported(args: &[String]) -> bool {
    let core = args.windows(2).find(|a| a[0] == "-L")
        .map(|a| a[1].replace('\\', "/").to_ascii_lowercase()).unwrap_or_default();
    let name = core.rsplit('/').next().unwrap_or_default();
    let stem = name.strip_suffix(".dll").or_else(|| name.strip_suffix(".so")).unwrap_or(name);
    matches!(stem, "stella_libretro" | "stella2014_libretro" | "nestopia_libretro" |
        "fceumm_libretro" | "quicknes_libretro" | "snes9x_libretro" | "snes9x2005_libretro" |
        "genesis_plus_gx_libretro" | "picodrive_libretro" | "gambatte_libretro" |
        "mgba_libretro" | "vba_next_libretro" | "mednafen_pce_fast_libretro" |
        "synthetic_libretro")
}
fn stella_core(args: &[String]) -> bool {
    args.windows(2).any(|a| a[0] == "-L" && {
        let path = a[1].replace('\\', "/").to_ascii_lowercase();
        matches!(path.rsplit('/').next(), Some("stella_libretro.dll" | "stella2014_libretro.dll"))
    })
}
pub(super) fn cpu_filter_path(root: &Path, program: &str) -> Result<String, String> {
    let folder = root.join("emuladores/age/cpu");
    let ext = if program.to_ascii_lowercase().ends_with(".exe") { "dll" } else { "so" };
    let library = folder.join(format!("ugee_age_cpu.{ext}"));
    let preset = folder.join("ugee-age-cpu.filt");
    if !library.is_file() || !preset.is_file() {
        return Err("Filtro AGE CPU ausente. Extraia a atualização completa.".into());
    }
    path_text(&preset)
}
fn slug(text: &str) -> String {
    let value: String = text
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(56)
        .collect();
    if value.trim_matches('-').is_empty() {
        "game".to_owned()
    } else {
        value
    }
}

fn write_config(path: &Path, content: &str) -> Result<(), String> {
    if fs::read_to_string(path).is_ok_and(|existing| existing == content) { return Ok(()); }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| e.to_string())?
        .as_nanos();
    let temp = path.with_extension(format!("{}.{}.tmp", std::process::id(), nonce));
    let result = (|| -> std::io::Result<()> {
        let mut file = OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(&temp)?;
        file.write_all(content.as_bytes())?;
        file.sync_all()?;
        drop(file);
        if cfg!(windows) && path.exists() {
            fs::remove_file(path)?;
        }
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result.map_err(|e| format!("Não foi possível gravar {}: {e}", path.display()))
}

/// Prepare only presentation options; do not touch ROM/core/controls/audio/aspect.
/// RetroArch's explicit --set-shader takes priority over its auto shader presets.
/// The separate appendconfig prevents global settings from being rewritten.
pub(super) fn configure(
    program: &str,
    args: &mut Vec<String>,
    root: Option<&Path>,
    platform: &str,
    game: &str,
    requested_profile: &str,
) -> Result<(), String> {
    let profile = Profile::parse(requested_profile)?;
    let force_gl = matches!(requested_profile.trim().to_ascii_lowercase().as_str(), "aprimorado_hd_gl" | "crt_classic_gl");
    if force_gl && !cpu_supported(args) {
        return Err("Fallback OpenGL restrito a cores de renderização por software.".into());
    }
    let executable = Path::new(program);
    if !executable
        .file_stem()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.eq_ignore_ascii_case("retroarch"))
    {
        if profile == Profile::Original {
            return Ok(());
        }
        return Err("Os perfis UGEE requerem RetroArch.".into());
    }
    let root =
        std::path::absolute(root.ok_or("Raiz UGEE não localizada.")?).map_err(|e| e.to_string())?;
    let program_dir = executable
        .parent()
        .ok_or("Pasta do RetroArch não localizada.")?;
    let mut new_args = args.clone();
    // Force fullscreen even if a global or core configuration asks for a window.
    if !new_args.iter().any(|arg| arg == "-f" || arg == "--fullscreen") {
        new_args.insert(0, "--fullscreen".to_owned());
    }
    let previous_config = option(&mut new_args, "--appendconfig")?;
    let _ = option(&mut new_args, "--set-shader")?;
    let _ = option(&mut new_args, "--log-file")?;

    let mut driver_override = None;
    let shader = if matches!(profile, Profile::Original | Profile::EvolutionCpu) {
        String::new()
    } else {
        // Use the same primary config as RetroArch, including explicit CLI -c.
        let primary = new_args.iter().enumerate().filter_map(|(i,arg)| {
            if arg == "-c" || arg == "--config" { new_args.get(i+1).map(String::as_str) }
            else { arg.strip_prefix("--config=") }
        }).last().map(PathBuf::from).unwrap_or_else(|| PathBuf::from("retroarch.cfg"));
        let primary = if primary.is_absolute() { primary } else { program_dir.join(primary) };
        let mut driver = config_driver(&primary)?;
        // Existing appended platform options can select a context too.
        if let Some(configs) = &previous_config {
            for file in configs.split('|').filter(|v| !v.is_empty()) {
                let file = PathBuf::from(file);
                let file = if file.is_absolute() {
                    file
                } else {
                    program_dir.join(file)
                };
                if let Some(value) = config_driver(&file)? {
                    driver = Some(value);
                }
            }
        }
        let driver = match driver.as_deref() {
            Some(value) if !value.is_empty() && value != "auto" => value,
            _ => {
                // A fresh portable RetroArch without an explicit video backend.
                // Do not change the user's configured backend for existing installs.
                driver_override = Some("gl");
                "gl"
            }
        };
        // Observed black-screen regression: Windows RetroArch 1.19.1 / D3D11 / Intel HD 630
        // initialized the old shader but presented a black image with Stella.
        // For HD/CRT use the simpler GL route on known software-rendered cores.
        // Keep hardware-rendered cores on their original backend.
        let driver = if force_gl || (driver == "d3d11" && (stella_core(&new_args) ||
            (matches!(profile, Profile::Hd | Profile::Crt) && cpu_supported(&new_args)))) {
            driver_override = Some("gl");
            "gl"
        } else { driver };
        let ext = shader_format(driver)?;
        let folder = root.join("emuladores/age/shaders");
        let source = folder.join(format!("{}.{ext}", if profile == Profile::Evolution { "ugee-age-safe".to_owned() } else { format!("ugee-{}-safe", profile.preset()) }));
        let preset = folder.join(format!("ugee-{}.{ext}p", profile.preset()));
        for file in [&preset, &source] {
            if !file.is_file() {
                return Err(format!(
                    "Arquivo gráfico UGEE ausente: {}. Extraia todo o ZIP na raiz UGEE.",
                    file.display()
                ));
            }
        }
        path_text(&preset)?
    };
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    (platform, game).hash(&mut hasher);
    let identity = hasher.finish();
    let dir = root
        .join("teste/userdata/graphics-profiles")
        .join(slug(platform));
    fs::create_dir_all(&dir).map_err(|e| format!("Não foi possível criar perfil gráfico: {e}"))?;
    let stem = Path::new(game)
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("game");
    let id = format!("{}-{identity:016x}-{}{}", slug(stem), profile.id(), if force_gl { "-gl-retry" } else { "" });
    let path = dir.join(format!("{id}.cfg"));
    let log_path = dir.join(format!("{id}.log"));
    let path_arg = path_text(&path)?;
    let log_arg = path_text(&log_path)?;
    let enable = if matches!(profile, Profile::Original | Profile::EvolutionCpu) {
        "false"
    } else {
        "true"
    };
    let mut content = format!(
        "# UGEE - perfil {}\nvideo_shader_enable = \"{enable}\"\nvideo_shader = \"{shader}\"\nauto_shaders_enable = \"false\"\nvideo_smooth = \"false\"\nvideo_fullscreen = \"true\"\nvideo_windowed_fullscreen = \"true\"\nconfig_save_on_exit = \"false\"\n",
        profile.id()
    );
    // Retain native integer scale for Original on Atari as in prior versions.
    if profile != Profile::Original {
        content.push_str("video_scale_integer = \"false\"\n");
    } else if platform.to_ascii_lowercase().replace(['-', '_', ' '], "") == "atari2600" {
        content.push_str("video_scale_integer = \"true\"\n");
    }
    // Never stack a CPU filter underneath the AGE GPU shader.
    if matches!(profile, Profile::Evolution | Profile::Hd | Profile::Crt) {
        content.push_str("video_filter = \"\"\ninput_shader_toggle = \"f10\"\n");
    } else if profile == Profile::EvolutionCpu {
        if !cpu_supported(&new_args) {
            return Err("O core não possui caminho CPU AGE validado.".into());
        }
        let filter = cpu_filter_path(&root, program)?;
        content.push_str(&format!("video_filter = \"{filter}\"\n"));
    } else if profile == Profile::Original {
        content.push_str("video_filter = \"\"\n");
    }
    if let Some(driver) = driver_override {
        content.push_str(&format!("video_driver = \"{driver}\"\n"));
        content.push_str("video_context_driver = \"\"\n");
    }
    write_config(&path, &content)?;
    // Preserve the existing Atari fullscreen/audio config; this config goes last.
    let joined = match previous_config.filter(|s| !s.is_empty()) {
        Some(previous) => format!("{previous}|{path_arg}"),
        None => path_arg,
    };
    let index = new_args.iter().position(|arg| arg == "-L").unwrap_or(0);
    new_args.splice(
        index..index,
        [
            format!("--appendconfig={joined}"),
            format!("--set-shader={shader}"),
            "--verbose".into(),
            format!("--log-file={log_arg}"),
        ],
    );
    *args = new_args;
    Ok(())
}

/// The selected adapter, not an enumeration of every available adapter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct StartupLog {
    pub ready: bool,
    pub shader_loaded: bool,
    pub filter_loaded: bool,
    pub compiling: bool,
    pub failed: bool,
    pub software_gpu: bool,
}
pub(super) fn inspect_log(path: &Path) -> StartupLog {
    let Ok(file) = fs::File::open(path) else { return StartupLog::default(); };
    let mut bytes = Vec::new();
    if file.take(512 * 1024).read_to_end(&mut bytes).is_err() { return StartupLog::default(); }
    let log = String::from_utf8_lossy(&bytes).to_ascii_lowercase();
    let shader_failed = log.lines().any(|line| {
        (line.contains("[error]") || line.contains("failed to") || line.contains("stock glsl") || line.contains("loading stock shader"))
            && (line.contains("shader") || line.contains("slang") || line.contains("glsl"))
    });
    let filter_failed = log.lines().any(|line| {
        (line.contains("[error]") || line.contains("failed to") || line.contains("could not find"))
            && (line.contains("softfilter") || line.contains("softfitler") || line.contains("video filter"))
    });
    let driver_failed = log.lines().any(|line| {
        (line.contains("[error]") || line.contains("failed to")) && line.contains("video driver")
    });
    let filter_loaded = !filter_failed && log.lines().any(|line| {
        line.contains("[softfilter]") && line.contains("found plug:") && line.contains("ugee_age_cpu")
    }) && log.contains("threads for softfilter");
    let safe_slang = ["ugee-age-safe.slang", "ugee-hd-safe.slang", "ugee-crt-safe.slang"].iter().any(|name| log.contains(name));
    let failed = driver_failed || filter_failed || (!filter_loaded && shader_failed);
    let is_software = |line: &str| {
        ["gdi generic", "llvmpipe", "swiftshader", "microsoft basic render", "softpipe"]
            .iter().any(|name| line.contains(name))
    };
    let selected_index = log.lines().filter_map(|line| {
        line.split_once("using gpu index ").and_then(|(_, tail)| {
            tail.split(|c: char| !c.is_ascii_digit()).next()?.parse::<usize>().ok()
        })
    }).last();
    let software_gpu = log.lines().any(|line| {
        ((line.contains("renderer:") || line.contains("using gpu:") || line.contains("selected gpu:"))
            && is_software(line)) ||
        selected_index.is_some_and(|index| line.contains(&format!("found gpu at index {index}:")) && is_software(line))
    });
    StartupLog {
        ready: log.contains("[display]: found display driver"),
        shader_loaded: !shader_failed && !driver_failed && ((log.contains("using glsl version 120") && log.contains("loaded 1 program(s)"))
            || (safe_slang && log.contains("building pass #0"))),
        filter_loaded: !driver_failed && filter_loaded,
        compiling: safe_slang || log.contains("using glsl version 120") || log.contains("ugee_age_cpu"),
        failed,
        software_gpu,
    }
}
pub(super) fn age_shader_loaded(path: &Path) -> bool {
    let log = inspect_log(path);
    log.shader_loaded || log.filter_loaded
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum StartupDecision { Wait, Continue, Retry }
/// Retry only before a confirmed display, or on an explicitly software GPU.
/// Never interpret a black game scene or a clean user exit as a crash.
pub(super) fn startup_decision(log: StartupLog, running: bool, clean_exit: bool,
    cpu: bool, elapsed_ms: u64, allow_software_gpu: bool) -> StartupDecision {
    if !running {
        return if !clean_exit && !log.ready { StartupDecision::Retry } else { StartupDecision::Continue };
    }
    if !cpu && !allow_software_gpu && log.software_gpu && elapsed_ms <= 10_000 {
        return StartupDecision::Retry;
    }
    if log.failed && (!log.ready || (!cpu && !allow_software_gpu) || (cpu && !log.filter_loaded)) { return StartupDecision::Retry; }
    if log.ready && (log.failed || if cpu { log.filter_loaded } else { log.shader_loaded }) {
        return StartupDecision::Continue;
    }
    if elapsed_ms >= 10_000 {
        return if log.compiling && !log.ready { StartupDecision::Retry } else { StartupDecision::Continue };
    }
    StartupDecision::Wait
}

/// HD/CRT may work with a software OpenGL adapter. Retry only on explicit
/// graphics errors or failed initialization, never based on pixels or color.
pub(super) fn presentation_startup_decision(log: StartupLog, running: bool,
    clean_exit: bool, elapsed_ms: u64) -> StartupDecision {
    if !running {
        return if !clean_exit && (!log.ready || log.failed) { StartupDecision::Retry }
            else { StartupDecision::Continue };
    }
    if log.failed { return StartupDecision::Retry; }
    if log.ready && log.shader_loaded { return StartupDecision::Continue; }
    if elapsed_ms >= 10_000 {
        return if log.compiling && !log.ready { StartupDecision::Retry }
            else { StartupDecision::Continue };
    }
    StartupDecision::Wait
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Self {
            let n = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let root = std::env::temp_dir().join(format!("ugee age {} {n}", std::process::id()));
            fs::create_dir_all(root.join("RetroArch")).unwrap();
            let shaders = root.join("emuladores/age/shaders");
            fs::create_dir_all(&shaders).unwrap();
            for ext in ["glsl", "slang"] {
                for name in ["ugee-hd-safe", "ugee-crt-safe"] { fs::write(shaders.join(format!("{name}.{ext}")), b"test").unwrap(); }
                fs::write(shaders.join(format!("ugee-age-safe.{ext}")), b"test").unwrap();
                for mode in ["hd", "crt", "evolution"] {
                    fs::write(shaders.join(format!("ugee-{mode}.{ext}p")), b"test").unwrap();
                }
            }
            Self(root)
        }
        fn run(&self, platform: &str, driver: &str, profile: &str) -> Result<Vec<String>, String> {
            fs::write(
                self.0.join("RetroArch/retroarch.cfg"),
                format!("video_driver = \"{driver}\"\n"),
            )
            .unwrap();
            let mut args = vec![
                "-f".into(),
                "-L".into(),
                "C:/core path/core.dll".into(),
                "C:/ROM path/game.rom".into(),
            ];
            configure(
                self.0.join("RetroArch/retroarch.exe").to_str().unwrap(),
                &mut args,
                Some(&self.0),
                platform,
                "some game.rom",
                profile,
            )?;
            Ok(args)
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn config(args: &[String]) -> String {
        let path = args
            .iter()
            .find_map(|a| a.strip_prefix("--appendconfig="))
            .unwrap()
            .rsplit('|')
            .next()
            .unwrap();
        fs::read_to_string(path).unwrap()
    }
    #[test]
    fn evolution_all_platforms_uses_real_cli_preset() {
        let f = Fixture::new();
        for p in ["atari2600", "nes", "snes", "megadrive", "psx", "gba"] {
            for (driver, ext) in [
                ("gl", "glslp"),
                ("d3d11", "slangp"),
                ("vulkan", "slangp"),
                ("glcore", "slangp"),
            ] {
                let a = f.run(p, driver, "evolution").unwrap();
                assert!(a.iter().any(|x| x.starts_with("--set-shader=")
                    && x.ends_with(&format!("ugee-evolution.{ext}"))));
                assert!(config(&a).contains("video_shader_enable = \"true\""));
                assert!(config(&a).contains("config_save_on_exit = \"false\""));
                assert_eq!(
                    &a[a.len() - 3..],
                    &["-L", "C:/core path/core.dll", "C:/ROM path/game.rom"]
                );
            }
        }
    }
    #[test]
    fn fullscreen_for_all_platforms_and_profiles() {
        let f = Fixture::new();
        for platform in ["atari2600", "snes", "nes", "megadrive", "psx", "gba", "n64"] {
            for profile in ["original", "aprimorado_hd", "crt_classic", "evolution"] {
                let args = f.run(platform, "gl", profile).unwrap();
                assert_eq!(args.iter().filter(|arg| *arg == "-f" || *arg == "--fullscreen").count(),1);
                let cfg = config(&args);
                assert!(cfg.contains("video_fullscreen = \"true\""));
                assert!(cfg.contains("video_windowed_fullscreen = \"true\""));
                assert!(!cfg.contains("video_aspect_ratio"));
            }
        }
    }
    #[test]
    fn four_profiles_are_isolated() {
        let f = Fixture::new();
        for (profile, preset) in [
            ("original", ""),
            ("aprimorado_hd", "ugee-hd.slangp"),
            ("crt_classic", "ugee-crt.slangp"),
            ("evolution", "ugee-evolution.slangp"),
        ] {
            let a = f.run("atari2600", "d3d11", profile).unwrap();
            let c = config(&a);
            assert!(c.contains(if profile == "original" {
                "video_shader_enable = \"false\""
            } else {
                "video_shader_enable = \"true\""
            }));
            let a = a.iter().find(|a| a.starts_with("--set-shader=")).unwrap();
            if preset.is_empty() {
                assert_eq!(a, "--set-shader=");
            } else {
                assert!(a.ends_with(preset));
            }
        }
    }
    #[test]
    fn existing_appendconfig_and_controls_preserved() {
        let f = Fixture::new();
        let base = f.0.join("platform.cfg");
        fs::write(
            &base,
            "audio_enable = \"true\"\ninput_player1_a = \"z\"\nvideo_driver = \"vulkan\"\n",
        )
        .unwrap();
        let mut a = vec![
            format!("--appendconfig={}", base.display()),
            "-L".into(),
            "core".into(),
            "rom".into(),
        ];
        configure(
            f.0.join("RetroArch/retroarch.exe").to_str().unwrap(),
            &mut a,
            Some(&f.0),
            "atari2600",
            "game",
            "evolution",
        )
        .unwrap();
        assert!(
            a.iter()
                .any(|x| x.starts_with(&format!("--appendconfig={}|", base.display())))
        );
        assert!(a.iter().any(|x| x.ends_with("ugee-evolution.slangp")));
        assert!(!config(&a).contains("audio_"));
        assert!(!config(&a).contains("input_player1"));
        assert!(
            fs::read_to_string(base)
                .unwrap()
                .contains("input_player1_a")
        );
    }
    #[test]
    fn missing_shader_and_unsupported_driver_report_errors() {
        let f = Fixture::new();
        assert!(
            f.run("nes", "gdi", "evolution")
                .unwrap_err()
                .contains("driver gráfico")
        );
        assert!(f.run("nes", "gdi", "original").is_ok());
        fs::remove_file(f.0.join("emuladores/age/shaders/ugee-age-safe.glsl")).unwrap();
        assert!(
            f.run("nes", "gl", "evolution")
                .unwrap_err()
                .contains("ausente")
        );
    }
    #[test]
    fn shader_confirmation_requires_real_log_and_rejects_fallback() {
        let f = Fixture::new();
        let p = f.0.join("log.txt");
        assert!(!age_shader_loaded(&p));
        fs::write(
            &p,
            "[INFO] [GLSL]: Using GLSL version 120.\n[INFO] [GL]: Loaded 1 program(s).",
        )
        .unwrap();
        assert!(age_shader_loaded(&p));
        fs::write(&p, "[INFO] [slang]: Compiling shader: ugee-age-safe.slang\n[INFO] [slang]: Building pass #0 (N/A)").unwrap();
        assert!(age_shader_loaded(&p));
        fs::write(&p, "[INFO] [GLSL]: Using GLSL version 120.\n[INFO] [GL]: Loaded 1 program(s).\n[WARN] [GL]: Stock GLSL shaders will be used.").unwrap();
        assert!(!age_shader_loaded(&p));
        fs::write(&p, "[ERROR] Failed to compile shader").unwrap();
        assert!(!age_shader_loaded(&p));
    }
    #[test]
    fn stella_windows_d3d11_uses_gl_and_cpu_keeps_original_driver() {
        let f=Fixture::new();
        fs::write(f.0.join("RetroArch/retroarch.cfg"), "video_driver = \"d3d11\"\n").unwrap();
        let folder=f.0.join("emuladores/age/cpu"); fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("ugee_age_cpu.dll"), b"test").unwrap();
        fs::write(folder.join("ugee-age-cpu.filt"), b"test").unwrap();
        let program=f.0.join("RetroArch/retroarch.exe");
        let args=vec!["-L".into(),"C:/cores/stella_libretro.dll".into(),"C:/roms/a.a26".into()];
        let mut gpu=args.clone();
        configure(program.to_str().unwrap(),&mut gpu,Some(&f.0),"atari2600","a.a26","evolution").unwrap();
        assert!(config(&gpu).contains("video_driver = \"gl\""));
        assert!(gpu.iter().any(|a| a.ends_with("ugee-evolution.glslp")));
        assert!(config(&gpu).contains("input_shader_toggle = \"f10\""));
        let mut cpu=args;
        configure(program.to_str().unwrap(),&mut cpu,Some(&f.0),"atari2600","a.a26","evolution_cpu").unwrap();
        assert!(config(&cpu).contains("ugee-age-cpu.filt"));
        assert!(!config(&cpu).contains("video_driver ="));
        assert!(cpu.iter().any(|a| a == "--set-shader="));
    }
    #[test]
    fn startup_policy_retries_only_initial_graphics_failure_or_software_gpu() {
        assert_eq!(startup_decision(StartupLog{failed:true,..Default::default()},true,false,false,100,false),StartupDecision::Retry);
        assert_eq!(startup_decision(StartupLog{compiling:true,..Default::default()},true,false,false,10_000,false),StartupDecision::Retry);
        assert_eq!(startup_decision(StartupLog{ready:true,shader_loaded:true,..Default::default()},true,false,false,100,false),StartupDecision::Continue);
        assert_eq!(startup_decision(StartupLog{ready:true,software_gpu:true,..Default::default()},true,false,false,100,false),StartupDecision::Retry);
        assert_eq!(startup_decision(StartupLog::default(),false,true,false,100,false),StartupDecision::Continue);
        assert_eq!(startup_decision(StartupLog::default(),true,false,false,10_000,false),StartupDecision::Continue);
        assert_eq!(startup_decision(StartupLog{ready:true,failed:true,..Default::default()},true,false,false,100,true),StartupDecision::Continue);
    }
    #[test]
    fn cpu_stock_shader_and_selected_gpu_are_independent() {
        let f = Fixture::new();
        let p = f.0.join("log.txt");
        fs::write(&p, "[INFO] [SoftFilter]: Found plug: UGEE AGE CPU (ugee_age_cpu).\nUsing 1 threads for softfilter.\n[WARN] [GL]: Stock GLSL shaders will be used.\n[INFO] [Display]: Found display driver: gl.").unwrap();
        let log = inspect_log(&p);
        assert!(log.filter_loaded && log.ready && !log.failed);
        for (index, software) in [(0,false),(1,true)] {
            fs::write(&p, format!("[INFO] [D3D11]: Found GPU at index 0: Intel HD Graphics 630.\n[INFO] [D3D11]: Found GPU at index 1: Microsoft Basic Render Driver.\n[INFO] [D3D11]: Using GPU index {index}.")).unwrap();
            assert_eq!(inspect_log(&p).software_gpu, software);
        }
    }
    #[test]
    fn defaults_only_when_video_driver_unspecified() {
        let f = Fixture::new();
        let a = f.run("nes", "auto", "evolution").unwrap();
        assert!(config(&a).contains("video_driver = \"gl\""));
        let a = f.run("nes", "vulkan", "evolution").unwrap();
        assert!(!config(&a).contains("video_driver"));
    }
    #[test]
    fn hd_crt_stella_d3d11_use_direct_gl_and_clear_filters() {
        let f = Fixture::new();
        let program = f.0.join("RetroArch/retroarch.exe");
        fs::write(f.0.join("RetroArch/retroarch.cfg"), "video_driver = \"d3d11\"\nvideo_filter = \"old.filt\"\n").unwrap();
        for (profile,preset) in [("aprimorado_hd", "ugee-hd.glslp"), ("crt_classic", "ugee-crt.glslp")] {
            let mut args = vec!["-L".into(), "C:/cores/stella_libretro.dll".into(), "C:/roms/a.a26".into()];
            configure(program.to_str().unwrap(), &mut args, Some(&f.0), "atari2600", "a.a26", profile).unwrap();
            let cfg = config(&args);
            assert!(cfg.contains("video_driver = \"gl\""));
            assert!(cfg.contains("video_context_driver = \"\""));
            assert!(cfg.contains("video_filter = \"\""));
            assert!(cfg.contains("input_shader_toggle = \"f10\""));
            assert!(args.iter().any(|arg| arg.ends_with(preset)));
            assert!(!fs::read_to_string(f.0.join("RetroArch/retroarch.cfg")).unwrap().contains("video_driver = \"gl\""));
        }
    }
    #[test]
    fn hd_crt_log_and_recovery() {
        let f = Fixture::new();
        let path = f.0.join("log.txt");
        for name in ["hd", "crt"] {
            fs::write(&path, format!("[INFO] [slang]: Compiling shader: ugee-{name}-safe.slang\n[INFO] [slang]: Building pass #0 (N/A)\n[INFO] [Display]: Found display driver: glcore.")).unwrap();
            let log = inspect_log(&path);
            assert!(log.shader_loaded && log.ready);
            assert_eq!(presentation_startup_decision(log,true,false,100),StartupDecision::Continue);
        }
        fs::write(&path, "[INFO] [GLCore]: Loading stock shader.\n[INFO] [Display]: Found display driver: glcore.").unwrap();
        assert!(inspect_log(&path).failed);
        let failed = StartupLog {failed:true,ready:true,..Default::default()};
        assert_eq!(presentation_startup_decision(failed,true,false,100),StartupDecision::Retry);
        assert_eq!(presentation_startup_decision(failed,false,true,100),StartupDecision::Continue);
        let software = StartupLog {software_gpu:true,ready:true,shader_loaded:true,..Default::default()};
        assert_eq!(presentation_startup_decision(software,true,false,100),StartupDecision::Continue);
    }

    #[test]
    fn hd_crt_use_explicit_primary_config_and_preserve_hardware_core_driver() {
        let f=Fixture::new();
        let program=f.0.join("RetroArch/retroarch.exe");
        fs::write(f.0.join("RetroArch/retroarch.cfg"), "video_driver = \"gl\"\n").unwrap();
        let custom=f.0.join("custom.cfg");
        fs::write(&custom, "video_driver = \"d3d11\"\n").unwrap();
        for profile in ["aprimorado_hd","crt_classic"] {
            for (core,expected) in [("snes9x_libretro.dll","glslp"),("mupen64plus_next_libretro.dll","slangp")] {
                let mut args=vec!["-c".into(),custom.to_string_lossy().into_owned(),"-L".into(),core.into(),"game".into()];
                configure(program.to_str().unwrap(), &mut args, Some(&f.0), "platform", "game", profile).unwrap();
                assert!(args.iter().any(|a| a.starts_with("--set-shader=") && a.ends_with(expected)));
                assert_eq!(config(&args).contains("video_driver = \"gl\""),expected=="glslp");
            }
        }
    }

    #[test]
    fn explicit_gl_retry_keeps_effect_and_does_not_override_hardware_core() {
        let f=Fixture::new();
        let program=f.0.join("RetroArch/retroarch.exe");
        fs::write(f.0.join("RetroArch/retroarch.cfg"), "video_driver = \"vulkan\"\n").unwrap();
        for (id,mode) in [("aprimorado_hd_gl","hd"),("crt_classic_gl","crt")] {
            let mut args=vec!["-L".into(),"snes9x_libretro.dll".into(),"game".into()];
            configure(program.to_str().unwrap(),&mut args,Some(&f.0),"snes","game",id).unwrap();
            assert!(args.iter().any(|a| a.ends_with(&format!("ugee-{mode}.glslp"))));
            assert!(args.iter().any(|a| a.ends_with("-gl-retry.log")));
            assert!(config(&args).contains("video_driver = \"gl\""));
            let mut args=vec!["-L".into(),"mupen64plus_next_libretro.dll".into(),"game".into()];
            assert!(configure(program.to_str().unwrap(),&mut args,Some(&f.0),"n64","game",id).is_err());
        }
    }

}

use serde::{Deserialize, Serialize};

/// Origem do valor associado a um placeholder.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum BindingKind {
    PlatformId,
    EmulatorId,
    CoreId,
    RomPath,
    RomBasename,
    Runtime,
}

/// Valor conhecido ou pendente para um placeholder do comando.
///
/// Valores de runtime, como `%HOME%` e `%CONTROLLERSCONFIG%`, não são
/// expandidos nesta etapa. Eles permanecem explicitamente pendentes.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TemplateBinding {
    pub placeholder: String,
    pub value: Option<String>,
    pub kind: BindingKind,
}

/// Extrai placeholders no formato `%NOME%`, preservando a ordem e repetições.
///
/// Não tenta interpretar aspas, escapes ou regras de linha de comando do
/// Windows. Essa responsabilidade pertence ao módulo de construção segura
/// de argumentos, posterior a esta etapa.
pub(crate) fn extract_placeholders(template: &str) -> Vec<String> {
    let mut result = Vec::new();
    let mut cursor = 0;

    while cursor < template.len() {
        let Some(start_relative) = template[cursor..].find('%') else {
            break;
        };
        let start = cursor + start_relative;
        let after_start = start + 1;

        let Some(end_relative) = template[after_start..].find('%') else {
            break;
        };
        let end = after_start + end_relative;
        let candidate = &template[after_start..end];

        let valid = !candidate.is_empty()
            && candidate
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');

        if valid {
            result.push(candidate.to_ascii_uppercase());
            cursor = end + 1;
        } else {
            cursor = after_start;
        }
    }

    result
}

pub(crate) fn rom_basename_without_extension(path: &str) -> String {
    let filename = path.rsplit(['/', '\\']).next().unwrap_or(path);
    match filename.rfind('.') {
        Some(index) if index > 0 => filename[..index].to_owned(),
        _ => filename.to_owned(),
    }
}

pub(crate) fn rom_extension(path: &str) -> Option<String> {
    let filename = path.rsplit(['/', '\\']).next().unwrap_or(path);
    let index = filename.rfind('.')?;
    if index == 0 || index + 1 >= filename.len() {
        return None;
    }
    Some(filename[index..].to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_placeholders_in_order_and_keeps_repetitions() {
        let tokens = extract_placeholders(
            r#"%HOME%\launcher.exe %SYSTEM% "%ROM%" %ROM% %CONTROLLERSCONFIG%"#,
        );
        assert_eq!(
            tokens,
            vec!["HOME", "SYSTEM", "ROM", "ROM", "CONTROLLERSCONFIG"]
        );
    }

    #[test]
    fn ignores_percent_sequences_that_are_not_valid_placeholders() {
        assert!(extract_placeholders("taxa 50% concluído").is_empty());
        assert!(extract_placeholders("%%").is_empty());
        assert!(extract_placeholders("%INVALID TOKEN%").is_empty());
    }

    #[test]
    fn extracts_windows_and_posix_rom_basenames() {
        assert_eq!(
            rom_basename_without_extension(r"D:\ROMs\Panzer Dragoon Saga.cue"),
            "Panzer Dragoon Saga"
        );
        assert_eq!(
            rom_basename_without_extension("./roms/sonic.bin"),
            "sonic"
        );
        assert_eq!(rom_basename_without_extension(".hidden"), ".hidden");
    }

    #[test]
    fn reads_extension_without_relying_on_host_path_rules() {
        assert_eq!(
            rom_extension(r"D:\ROMs\game.CUE").as_deref(),
            Some(".CUE")
        );
        assert_eq!(rom_extension("./roms/game").as_deref(), None);
        assert_eq!(rom_extension("./roms/.hidden").as_deref(), None);
    }
}

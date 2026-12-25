use crate::RuntimeError;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    ffi::OsString,
    io,
    path::PathBuf,
    process::{Child, Command},
};
use ugee_launch::LaunchPlan;

/// Valores adicionais necessários para completar placeholders de runtime.
///
/// As chaves podem ser informadas como `HOME` ou `%HOME%`. Elas são
/// normalizadas para maiúsculas. Nenhuma variável do sistema é expandida
/// automaticamente: a aplicação chamadora fornece os valores explicitamente.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeBindings {
    values: BTreeMap<String, String>,
}

impl RuntimeBindings {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(
        &mut self,
        placeholder: impl AsRef<str>,
        value: impl Into<String>,
    ) -> Option<String> {
        self.values
            .insert(normalize_placeholder(placeholder.as_ref()), value.into())
    }

    pub fn get(&self, placeholder: &str) -> Option<&str> {
        self.values
            .get(&normalize_placeholder(placeholder))
            .map(String::as_str)
    }

    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Comando preparado. `program` e cada item de `args` são separados.
///
/// Este modelo pode ser serializado para auditoria ou consumido por uma
/// camada de interface. Ele não representa uma linha de comando de shell.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PreparedLaunch {
    pub platform_id: String,
    pub game_path: String,
    pub emulator_id: String,
    pub core_id: Option<String>,
    pub program: String,
    pub args: Vec<String>,
}

/// Opções explícitas para iniciar o processo.
///
/// Por padrão, o processo herda o ambiente do UGEE e o diretório atual.
/// O chamador pode definir um diretório, limpar o ambiente herdado e/ou
/// fornecer variáveis adicionais.
#[derive(Clone, Debug, Default)]
pub struct ExecutionOptions {
    pub working_directory: Option<PathBuf>,
    pub clear_environment: bool,
    pub environment: BTreeMap<OsString, OsString>,
}

/// Prepara comandos e inicia processos sem passar por shell.
///
/// A preparação primeiro separa o template em executável e argumentos,
/// seguindo as regras de aspas e barras invertidas usadas em command lines
/// Windows. Em seguida, substitui placeholders dentro de cada argumento.
/// Assim, um caminho de ROM que contenha espaços continua sendo um único
/// argumento e não pode injetar novos argumentos por meio de espaços/aspas.
///
/// `spawn` usa `std::process::Command::new(...).args(...)`: não chama
/// `cmd.exe`, PowerShell, `sh` nem outro interpretador de shell.
pub struct LaunchRuntime;

impl LaunchRuntime {
    pub fn prepare(
        plan: &LaunchPlan,
        runtime_bindings: &RuntimeBindings,
    ) -> Result<PreparedLaunch, RuntimeError> {
        if plan.command_template.trim().is_empty() {
            return Err(RuntimeError::EmptyCommandTemplate);
        }

        let mut values = BTreeMap::<String, String>::new();

        for binding in &plan.bindings {
            let key = normalize_placeholder(&binding.placeholder);
            let value = binding
                .value
                .as_ref()
                .or_else(|| runtime_bindings.values.get(&key));

            if let Some(value) = value {
                if let Some(existing) = values.get(&key) {
                    if existing != value {
                        return Err(RuntimeError::ConflictingBinding {
                            placeholder: format!("%{key}%"),
                        });
                    }
                } else {
                    values.insert(key, value.clone());
                }
            }
        }

        // Permite fornecer placeholders que estejam no template, mas não
        // tenham sido classificados pelo módulo de planejamento.
        for (key, value) in &runtime_bindings.values {
            if let Some(existing) = values.get(key) {
                if existing != value {
                    return Err(RuntimeError::RuntimeBindingOverride {
                        placeholder: format!("%{key}%"),
                    });
                }
            } else {
                values.insert(key.clone(), value.clone());
            }
        }

        let mut tokens = tokenize_command_template(&plan.command_template)?;
        if tokens.is_empty() {
            return Err(RuntimeError::EmptyCommandTemplate);
        }

        for token in &mut tokens {
            *token = substitute_placeholders(token, &values)?;
        }

        let program = tokens.remove(0);
        if program.trim().is_empty() {
            return Err(RuntimeError::EmptyProgram);
        }

        Ok(PreparedLaunch {
            platform_id: plan.platform_id.clone(),
            game_path: plan.game_path.clone(),
            emulator_id: plan.emulator_id.clone(),
            core_id: plan.core_id.clone(),
            program,
            args: tokens,
        })
    }

    /// Inicia o processo preparado sem shell.
    ///
    /// A chamada só acontece quando a aplicação consumidora invoca `spawn`.
    /// A preparação do comando, por si só, nunca inicia um emulador.
    pub fn spawn(
        launch: &PreparedLaunch,
        options: &ExecutionOptions,
    ) -> io::Result<Child> {
        let mut command = Command::new(&launch.program);
        command.args(&launch.args);

        if let Some(directory) = options.working_directory.as_ref() {
            command.current_dir(directory);
        }

        if options.clear_environment {
            command.env_clear();
        }

        command.envs(options.environment.iter());
        command.spawn()
    }
}

/// Divide um template em executável e argumentos.
///
/// Regras implementadas:
/// - espaços e tabulações separam argumentos fora de aspas;
/// - aspas duplas delimitam um argumento e não são incluídas no resultado;
/// - barras invertidas imediatamente antes de aspas seguem a regra 2n/2n+1
///   usada pelas command lines do runtime C do Windows;
/// - aspas não fechadas produzem erro em vez de executar um comando ambíguo.
pub fn tokenize_command_template(template: &str) -> Result<Vec<String>, RuntimeError> {
    let chars: Vec<char> = template.chars().collect();
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut token_started = false;
    let mut index = 0;

    while index < chars.len() {
        let character = chars[index];

        if character == '\\' {
            let start = index;
            while index < chars.len() && chars[index] == '\\' {
                index += 1;
            }
            let slash_count = index - start;

            if index < chars.len() && chars[index] == '"' {
                current.extend(std::iter::repeat_n('\\', slash_count / 2));
                token_started = true;

                if slash_count % 2 == 1 {
                    current.push('"');
                } else {
                    in_quotes = !in_quotes;
                }
                index += 1;
            } else {
                current.extend(std::iter::repeat_n('\\', slash_count));
                token_started = true;
            }
            continue;
        }

        if character == '"' {
            in_quotes = !in_quotes;
            token_started = true;
            index += 1;
            continue;
        }

        if character.is_whitespace() && !in_quotes {
            if token_started {
                tokens.push(std::mem::take(&mut current));
                token_started = false;
            }
            index += 1;
            continue;
        }

        current.push(character);
        token_started = true;
        index += 1;
    }

    if in_quotes {
        return Err(RuntimeError::UnclosedQuote);
    }

    if token_started {
        tokens.push(current);
    }

    Ok(tokens)
}

fn substitute_placeholders(
    input: &str,
    values: &BTreeMap<String, String>,
) -> Result<String, RuntimeError> {
    let mut output = String::with_capacity(input.len());
    let mut cursor = 0;

    while cursor < input.len() {
        let Some(start_relative) = input[cursor..].find('%') else {
            break;
        };
        let start = cursor + start_relative;
        let after_start = start + 1;

        let Some(end_relative) = input[after_start..].find('%') else {
            break;
        };
        let end = after_start + end_relative;
        let candidate = &input[after_start..end];

        let valid = !candidate.is_empty()
            && candidate
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');

        if valid {
            output.push_str(&input[cursor..start]);
            let key = candidate.to_ascii_uppercase();
            let value = values
                .get(&key)
                .ok_or_else(|| RuntimeError::UnresolvedPlaceholder {
                    placeholder: format!("%{key}%"),
                })?;
            output.push_str(value);
            cursor = end + 1;
        } else {
            output.push_str(&input[cursor..after_start]);
            cursor = after_start;
        }
    }

    output.push_str(&input[cursor..]);
    Ok(output)
}

fn normalize_placeholder(value: &str) -> String {
    let trimmed = value.trim();
    let without_prefix = trimmed.strip_prefix('%').unwrap_or(trimmed);
    let without_suffix = without_prefix.strip_suffix('%').unwrap_or(without_prefix);
    without_suffix.to_ascii_uppercase()
}

#[cfg(test)]
mod tests {
    use super::*;
    use ugee_launch::{
        BindingKind, CommandTemplateSource, LaunchPlanReadiness, LaunchWarning, TemplateBinding,
    };

    fn sample_plan(template: &str) -> LaunchPlan {
        LaunchPlan {
            platform_id: "saturn".to_owned(),
            platform_key: "saturn#1".to_owned(),
            game_path: r"D:\ROMs\Panzer Dragoon Saga.cue".to_owned(),
            game_name: Some("Panzer Dragoon Saga".to_owned()),
            emulator_id: "libretro".to_owned(),
            core_id: Some("mednafen_saturn".to_owned()),
            command_template: template.to_owned(),
            command_template_source: CommandTemplateSource::Platform,
            bindings: vec![
                TemplateBinding {
                    placeholder: "%SYSTEM%".to_owned(),
                    value: Some("saturn".to_owned()),
                    kind: BindingKind::PlatformId,
                },
                TemplateBinding {
                    placeholder: "%EMULATOR%".to_owned(),
                    value: Some("libretro".to_owned()),
                    kind: BindingKind::EmulatorId,
                },
                TemplateBinding {
                    placeholder: "%CORE%".to_owned(),
                    value: Some("mednafen_saturn".to_owned()),
                    kind: BindingKind::CoreId,
                },
                TemplateBinding {
                    placeholder: "%ROM%".to_owned(),
                    value: Some(r"D:\ROMs\Panzer Dragoon Saga.cue".to_owned()),
                    kind: BindingKind::RomPath,
                },
                TemplateBinding {
                    placeholder: "%HOME%".to_owned(),
                    value: None,
                    kind: BindingKind::Runtime,
                },
            ],
            readiness: LaunchPlanReadiness::RequiresRuntimeBindings,
            warnings: vec![LaunchWarning::RuntimePlaceholderRequired {
                placeholder: "%HOME%".to_owned(),
            }],
        }
    }

    #[test]
    fn tokenizes_quoted_executable_and_arguments() {
        let tokens = tokenize_command_template(
            r#""C:\Emulators\Saturn Core\retroarch.exe" -L "%CORE%" "%ROM%""#,
        )
        .unwrap();

        assert_eq!(
            tokens,
            vec![
                r"C:\Emulators\Saturn Core\retroarch.exe",
                "-L",
                "%CORE%",
                "%ROM%"
            ]
        );
    }

    #[test]
    fn quoted_rom_with_spaces_remains_a_single_argument_after_binding() {
        let plan = sample_plan(r#""C:\Emulators\retroarch.exe" "%ROM%""#);
        let prepared = LaunchRuntime::prepare(&plan, &RuntimeBindings::new()).unwrap();

        assert_eq!(prepared.program, r"C:\Emulators\retroarch.exe");
        assert_eq!(
            prepared.args,
            vec![r"D:\ROMs\Panzer Dragoon Saga.cue".to_owned()]
        );
        assert_eq!(prepared.args.len(), 1);
    }

    #[test]
    fn unquoted_rom_placeholder_with_spaces_remains_one_argument() {
        let plan = sample_plan(r#""C:\Emulators\retroarch.exe" %ROM%"#);
        let prepared = LaunchRuntime::prepare(&plan, &RuntimeBindings::new()).unwrap();

        assert_eq!(prepared.args.len(), 1);
        assert_eq!(
            prepared.args[0],
            r"D:\ROMs\Panzer Dragoon Saga.cue"
        );
    }

    #[test]
    fn fills_runtime_placeholders_explicitly() {
        let plan = sample_plan(r#""%HOME%\retroarch.exe" "%ROM%""#);
        let mut runtime = RuntimeBindings::new();
        runtime.insert("HOME", r"C:\GPBOX");

        let prepared = LaunchRuntime::prepare(&plan, &runtime).unwrap();

        assert_eq!(prepared.program, r"C:\GPBOX\retroarch.exe");
        assert_eq!(prepared.args.len(), 1);
    }

    #[test]
    fn reports_runtime_placeholder_that_was_not_supplied() {
        let plan = sample_plan(r#""%HOME%\retroarch.exe" "%ROM%""#);
        let error = LaunchRuntime::prepare(&plan, &RuntimeBindings::new()).unwrap_err();

        assert_eq!(
            error,
            RuntimeError::UnresolvedPlaceholder {
                placeholder: "%HOME%".to_owned()
            }
        );
    }

    #[test]
    fn normalizes_runtime_binding_names() {
        let mut runtime = RuntimeBindings::new();
        runtime.insert("%home%", r"C:\GPBOX");

        assert_eq!(runtime.get("HOME"), Some(r"C:\GPBOX"));
        assert_eq!(runtime.get("%HOME%"), Some(r"C:\GPBOX"));
    }

    #[test]
    fn does_not_allow_runtime_to_override_a_plan_binding() {
        let plan = sample_plan(r#""C:\Emulators\retroarch.exe" "%ROM%""#);
        let mut runtime = RuntimeBindings::new();
        runtime.insert("ROM", r"D:\Other\rom.cue");

        let error = LaunchRuntime::prepare(&plan, &runtime).unwrap_err();
        assert_eq!(
            error,
            RuntimeError::RuntimeBindingOverride {
                placeholder: "%ROM%".to_owned()
            }
        );
    }

    #[test]
    fn inserted_values_are_not_recursively_interpreted_as_placeholders() {
        let plan = sample_plan(r#""%HOME%\retroarch.exe" "%ROM%""#);
        let mut runtime = RuntimeBindings::new();
        runtime.insert("HOME", "%OTHER%");
        runtime.insert("OTHER", r"C:\should-not-be-used");

        let prepared = LaunchRuntime::prepare(&plan, &runtime).unwrap();
        assert_eq!(prepared.program, "%OTHER%\\retroarch.exe");
    }

    #[test]
    fn honors_escaped_quotes_and_backslashes() {
        let tokens = tokenize_command_template(r#"app.exe "value \"inside\"""#).unwrap();
        assert_eq!(tokens, vec!["app.exe", "value \"inside\""]);
    }

    #[test]
    fn preserves_explicit_empty_arguments() {
        let tokens = tokenize_command_template(r#"app.exe "" next"#).unwrap();
        assert_eq!(tokens, vec!["app.exe", "", "next"]);
    }

    #[test]
    fn rejects_unclosed_quotes() {
        assert_eq!(
            tokenize_command_template(r#"app.exe "unfinished"#).unwrap_err(),
            RuntimeError::UnclosedQuote
        );
    }

    #[test]
    fn rejects_empty_templates() {
        let plan = sample_plan("   ");
        assert_eq!(
            LaunchRuntime::prepare(&plan, &RuntimeBindings::new()).unwrap_err(),
            RuntimeError::EmptyCommandTemplate
        );
    }

    #[test]
    fn rejects_template_without_program() {
        let plan = sample_plan(r#""""#);
        assert_eq!(
            LaunchRuntime::prepare(&plan, &RuntimeBindings::new()).unwrap_err(),
            RuntimeError::EmptyProgram
        );
    }

    #[test]
    fn rejects_unregistered_placeholders_in_the_command() {
        let plan = sample_plan(r#""C:\\Emulators\\retroarch.exe" %UNKNOWN% "%ROM%""#);
        assert_eq!(
            LaunchRuntime::prepare(&plan, &RuntimeBindings::new()).unwrap_err(),
            RuntimeError::UnresolvedPlaceholder {
                placeholder: "%UNKNOWN%".to_owned()
            }
        );
    }
}

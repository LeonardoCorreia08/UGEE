use serde::{Deserialize, Serialize};

/// Definição de uma plataforma ou sistema de emulação.
///
/// `id` é o identificador lógico vindo da configuração de origem.
/// Ele não é necessariamente único: o arquivo GPBOX estudado contém três
/// registros distintos com o ID `msx2+`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Platform {
    pub id: String,
    pub full_name: String,
    pub manufacturer: Option<String>,
    pub release: Option<String>,
    pub hardware: Option<String>,
    /// Caminho original, ainda com marcadores do EmulationStation/GPBOX.
    pub rom_path_template: String,
    /// Extensões como fornecidas pela configuração original.
    pub accepted_extensions: Vec<String>,
    /// Template original. Não é executado nem expandido pelo domínio.
    pub launch_command_template: String,
    pub emulators: Vec<EmulatorBinding>,
    /// Um sistema pode declarar mais de um alias de plataforma.
    pub platform_aliases: Vec<String>,
    pub theme_id: String,
    pub group: Option<String>,
}

impl Platform {
    /// Chave determinística nesta versão inicial.
    ///
    /// Não substitui uma identidade persistente definitiva. Serve para
    /// distinguir registros de mesmo ID com diretórios de ROM diferentes.
    pub fn stable_key(&self) -> String {
        format!("{}::{}", self.id, self.rom_path_template)
    }

    /// Retorna true quando a extensão estiver cadastrada, sem diferenciar
    /// maiúsculas e minúsculas.
    pub fn accepts_extension(&self, extension: &str) -> bool {
        self.accepted_extensions
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(extension))
    }
}

/// Uma opção de emulador associada a uma plataforma.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorBinding {
    pub id: String,
    /// Alguns sistemas possuem comando próprio para uma opção de emulador.
    pub command_template: Option<String>,
    pub cores: Vec<CoreBinding>,
}

/// Núcleo (core) que pode ser utilizado por uma opção de emulador.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CoreBinding {
    pub id: String,
}

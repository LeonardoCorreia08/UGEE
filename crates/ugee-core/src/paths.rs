use std::path::PathBuf;

/// Arquivos necessários para abrir a configuração principal do UGEE.
///
/// Os caminhos são fornecidos pela aplicação chamadora. O núcleo não presume
/// diretórios fixos do GPBOX nem procura arquivos automaticamente.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CorePaths {
    pub systems_file: PathBuf,
    pub settings_file: PathBuf,
}

impl CorePaths {
    pub fn new(
        systems_file: impl Into<PathBuf>,
        settings_file: impl Into<PathBuf>,
    ) -> Self {
        Self {
            systems_file: systems_file.into(),
            settings_file: settings_file.into(),
        }
    }
}

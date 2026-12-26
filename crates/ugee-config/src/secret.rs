/// Detecta nomes de configurações que normalmente carregam credenciais.
///
/// O valor dessas entradas é descartado durante a importação. O catálogo
/// registra somente se havia um valor configurado.
pub(crate) fn is_sensitive_setting(name: &str) -> bool {
    let normalized = name
        .to_ascii_lowercase()
        .replace('_', "")
        .replace('-', "")
        .replace('.', "");

    normalized.contains("password")
        || normalized.contains("pass")
        || normalized.contains("token")
        || normalized.contains("secret")
        || normalized.contains("apikey")
        || normalized.contains("credential")
        || normalized.contains("screenscraperuser")
}

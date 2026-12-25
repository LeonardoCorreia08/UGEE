use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use ugee_domain::GameCatalog;
use ugee_library::parse_gamelist_from_str;
use ugee_sync::{serialize_gamelist_xml, GamelistDraft};

use crate::{ApplyError, ApplyOptions, ApplyReport};

/// Instala o XML de uma proposta validada, criando um backup antes da troca.
///
/// A função exige o snapshot semântico da origem que foi incluído no JSON da
/// proposta. Se a gamelist tiver sido modificada desde a criação da proposta,
/// a operação é cancelada. A substituição usa arquivos temporários no mesmo
/// diretório e mantém um caminho de rollback até a instalação terminar.
pub fn apply_gamelist_draft(
    target: impl AsRef<Path>,
    proposal_xml: &[u8],
    draft: &GamelistDraft,
    options: &ApplyOptions,
) -> Result<ApplyReport, ApplyError> {
    let target = target.as_ref();

    let metadata = fs::symlink_metadata(target)?;
    if metadata.file_type().is_symlink() {
        return Err(ApplyError::TargetIsSymlink);
    }
    if !metadata.file_type().is_file() {
        return Err(ApplyError::TargetIsNotRegularFile);
    }

    let source_snapshot = draft
        .source_snapshot
        .as_ref()
        .ok_or(ApplyError::MissingSourceSnapshot)?;

    if source_snapshot.platform_id != draft.catalog.platform_id {
        return Err(ApplyError::PlatformMismatch);
    }

    let original_bytes = fs::read(target)?;
    validate_current_source(&original_bytes, source_snapshot)?;

    let proposal_text = std::str::from_utf8(proposal_xml)
        .map_err(|error| ApplyError::InvalidProposal(error.to_string()))?;
    let parsed_proposal = parse_gamelist_from_str(
        proposal_text,
        draft.catalog.platform_id.clone(),
    )?;

    if parsed_proposal.platform_id != draft.catalog.platform_id
        || parsed_proposal.entries != draft.catalog.entries
    {
        return Err(ApplyError::InvalidProposal(
            "as entradas do XML não correspondem ao catálogo contido no JSON".to_owned(),
        ));
    }

    // Também verifica se o serializador do núcleo consegue representar o
    // catálogo do resumo sem perder entradas reconhecidas.
    let canonical_xml = serialize_gamelist_xml(&draft.catalog);
    let canonical_catalog = parse_gamelist_from_str(
        &canonical_xml,
        draft.catalog.platform_id.clone(),
    )?;
    if canonical_catalog.entries != draft.catalog.entries {
        return Err(ApplyError::InvalidProposal(
            "o catálogo contém campos que não podem ser representados no XML".to_owned(),
        ));
    }

    let backup_path = options
        .backup_path
        .clone()
        .unwrap_or_else(|| default_backup_path(target));

    if paths_refer_to_same_location(target, &backup_path) {
        return Err(ApplyError::BackupPathIsTarget);
    }

    let temp_path = unique_sibling_path(target, "ugee-tmp");
    let rollback_path = unique_sibling_path(target, "ugee-rollback");

    write_new_synced_file(&temp_path, proposal_xml)?;

    // Releitura imediatamente antes do backup/troca para detectar alterações
    // ocorridas durante a validação e a preparação do arquivo temporário.
    let latest_bytes = match fs::read(target) {
        Ok(bytes) => bytes,
        Err(error) => {
            let _ = fs::remove_file(&temp_path);
            return Err(ApplyError::Io(error));
        }
    };
    if latest_bytes != original_bytes {
        let _ = fs::remove_file(&temp_path);
        return Err(ApplyError::SourceChanged);
    }

    if let Err(error) = write_new_synced_file(&backup_path, &original_bytes) {
        let _ = fs::remove_file(&temp_path);
        return Err(error);
    }

    // Em Windows, rename não substitui um destino já existente. Primeiro
    // movemos o original para um caminho de rollback no mesmo volume; se a
    // instalação falhar, tentamos restaurar imediatamente o original.
    if let Err(error) = fs::rename(target, &rollback_path) {
        let _ = fs::remove_file(&temp_path);
        let _ = fs::remove_file(&backup_path);
        return Err(ApplyError::Io(error));
    }

    if let Err(replacement_error) = fs::rename(&temp_path, target) {
        match fs::rename(&rollback_path, target) {
            Ok(()) => {
                let _ = fs::remove_file(&temp_path);
                return Err(ApplyError::Io(replacement_error));
            }
            Err(rollback_error) => {
                let _ = fs::remove_file(&temp_path);
                return Err(ApplyError::ReplacementFailed {
                    replacement_error: replacement_error.to_string(),
                    rollback_error: rollback_error.to_string(),
                    recovery_path: rollback_path.to_string_lossy().into_owned(),
                });
            }
        }
    }

    let recovery_path = if fs::remove_file(&rollback_path).is_err() {
        Some(rollback_path.to_string_lossy().into_owned())
    } else {
        None
    };

    Ok(ApplyReport {
        target_path: target.to_string_lossy().into_owned(),
        backup_path: backup_path.to_string_lossy().into_owned(),
        bytes_written: proposal_xml.len() as u64,
        games: draft.catalog.games().count(),
        entries: draft.catalog.entries.len(),
        recovery_path,
    })
}

fn validate_current_source(
    original_xml: &[u8],
    snapshot: &GameCatalog,
) -> Result<(), ApplyError> {
    let original_text = std::str::from_utf8(original_xml)
        .map_err(|error| ApplyError::InvalidProposal(format!(
            "a gamelist original não está em UTF-8: {error}"
        )))?;
    let current = parse_gamelist_from_str(original_text, snapshot.platform_id.clone())?;

    if current.platform_id != snapshot.platform_id || current.entries != snapshot.entries {
        return Err(ApplyError::SourceChanged);
    }

    Ok(())
}

fn write_new_synced_file(path: &Path, bytes: &[u8]) -> Result<(), ApplyError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;

    if let Err(error) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(ApplyError::Io(error));
    }

    Ok(())
}

fn default_backup_path(target: &Path) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();
    append_suffix(
        target,
        &format!(".bak.{}.{}", std::process::id(), nanos),
    )
}

fn unique_sibling_path(target: &Path, label: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or_default();

    for attempt in 0..100u32 {
        let candidate = append_suffix(
            target,
            &format!(".{label}.{}.{}.{}", std::process::id(), nanos, attempt),
        );
        if !candidate.exists() {
            return candidate;
        }
    }

    // O create_new/rename ainda fará a última verificação contra colisões.
    append_suffix(target, &format!(".{label}.{}.fallback", std::process::id()))
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

fn paths_refer_to_same_location(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }

    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        env,
        sync::atomic::{AtomicU64, Ordering},
    };
    use ugee_sync::{DraftStats, GamelistDraft};

    static COUNTER: AtomicU64 = AtomicU64::new(0);

    fn temp_dir() -> PathBuf {
        let id = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "ugee-apply-test-{}-{id}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn make_draft(original_xml: &str, proposed_xml: &str) -> GamelistDraft {
        let snapshot = parse_gamelist_from_str(original_xml, "saturn").unwrap();
        let catalog = parse_gamelist_from_str(proposed_xml, "saturn").unwrap();
        GamelistDraft {
            catalog,
            stats: DraftStats::default(),
            source_snapshot: Some(snapshot),
        }
    }

    const ORIGINAL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gameList>
  <game><path>./old.cue</path><name>Old</name></game>
</gameList>
"#;

    const PROPOSAL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<gameList>
  <game><path>./old.cue</path><name>Old</name></game>
  <game><path>./new.cue</path><name>New</name></game>
</gameList>
"#;

    #[test]
    fn applies_proposal_and_keeps_exact_backup_of_original() {
        let root = temp_dir();
        let target = root.join("gamelist.xml");
        let backup = root.join("gamelist.xml.backup");
        fs::write(&target, ORIGINAL).unwrap();
        let draft = make_draft(ORIGINAL, PROPOSAL);

        let report = apply_gamelist_draft(
            &target,
            PROPOSAL.as_bytes(),
            &draft,
            &ApplyOptions {
                backup_path: Some(backup.clone()),
            },
        )
        .unwrap();

        assert_eq!(fs::read(&target).unwrap(), PROPOSAL.as_bytes());
        assert_eq!(fs::read(&backup).unwrap(), ORIGINAL.as_bytes());
        assert_eq!(report.games, 2);
        assert_eq!(report.entries, 2);
        assert_eq!(report.backup_path, backup.to_string_lossy().into_owned());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn blocks_application_when_original_changed_after_draft() {
        let root = temp_dir();
        let target = root.join("gamelist.xml");
        let backup = root.join("backup.xml");
        fs::write(&target, ORIGINAL.replace("Old", "Changed")).unwrap();
        let draft = make_draft(ORIGINAL, PROPOSAL);

        let error = apply_gamelist_draft(
            &target,
            PROPOSAL.as_bytes(),
            &draft,
            &ApplyOptions {
                backup_path: Some(backup.clone()),
            },
        )
        .unwrap_err();

        assert!(matches!(error, ApplyError::SourceChanged));
        assert!(!backup.exists());
        assert!(fs::read_to_string(&target).unwrap().contains("Changed"));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn blocks_when_proposal_xml_and_json_summary_do_not_match() {
        let root = temp_dir();
        let target = root.join("gamelist.xml");
        fs::write(&target, ORIGINAL).unwrap();
        let draft = make_draft(ORIGINAL, PROPOSAL);
        let tampered = PROPOSAL.replace("New", "Tampered");

        let error = apply_gamelist_draft(
            &target,
            tampered.as_bytes(),
            &draft,
            &ApplyOptions::default(),
        )
        .unwrap_err();

        assert!(matches!(error, ApplyError::InvalidProposal(_)));
        assert_eq!(fs::read(&target).unwrap(), ORIGINAL.as_bytes());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn refuses_to_overwrite_an_existing_backup() {
        let root = temp_dir();
        let target = root.join("gamelist.xml");
        let backup = root.join("backup.xml");
        fs::write(&target, ORIGINAL).unwrap();
        fs::write(&backup, b"keep me").unwrap();
        let draft = make_draft(ORIGINAL, PROPOSAL);

        let error = apply_gamelist_draft(
            &target,
            PROPOSAL.as_bytes(),
            &draft,
            &ApplyOptions {
                backup_path: Some(backup.clone()),
            },
        )
        .unwrap_err();

        assert!(matches!(error, ApplyError::Io(_)));
        assert_eq!(fs::read(&target).unwrap(), ORIGINAL.as_bytes());
        assert_eq!(fs::read(&backup).unwrap(), b"keep me");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn rejects_draft_without_source_snapshot() {
        let root = temp_dir();
        let target = root.join("gamelist.xml");
        fs::write(&target, ORIGINAL).unwrap();
        let mut draft = make_draft(ORIGINAL, PROPOSAL);
        draft.source_snapshot = None;

        let error = apply_gamelist_draft(
            &target,
            PROPOSAL.as_bytes(),
            &draft,
            &ApplyOptions::default(),
        )
        .unwrap_err();

        assert!(matches!(error, ApplyError::MissingSourceSnapshot));
        assert_eq!(fs::read(&target).unwrap(), ORIGINAL.as_bytes());
        let _ = fs::remove_dir_all(root);
    }
}

use std::collections::{BTreeSet, HashMap};

use ugee_domain::{GameCatalog, GameEntry, GameEntryKind};

/// Estatísticas do índice derivado, úteis para diagnóstico e telemetria.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IndexStats {
    pub entries_indexed: usize,
    pub distinct_trigrams: usize,
    pub postings: usize,
}

/// Índice invertido em memória para acelerar buscas textuais por substring.
///
/// Cada trigram é associado aos índices originais das entradas da gamelist.
/// O índice é derivado e descartável: deve ser reconstruído quando a gamelist
/// mudar. Não é persistido em disco.
#[derive(Clone, Debug)]
pub struct GameLibraryIndex {
    platform_id: String,
    entry_count: usize,
    catalog_fingerprint: u64,
    postings: HashMap<String, Vec<usize>>,
    stats: IndexStats,
}

impl GameLibraryIndex {
    pub fn build(catalog: &GameCatalog) -> Self {
        let mut postings = HashMap::<String, Vec<usize>>::new();

        for (entry_index, entry) in catalog.entries.iter().enumerate() {
            let mut entry_trigrams = BTreeSet::<String>::new();

            for field in searchable_fields(entry) {
                for trigram in trigrams(&field.to_lowercase()) {
                    entry_trigrams.insert(trigram);
                }
            }

            for trigram in entry_trigrams {
                postings.entry(trigram).or_default().push(entry_index);
            }
        }

        let stats = IndexStats {
            entries_indexed: catalog.entries.len(),
            distinct_trigrams: postings.len(),
            postings: postings.values().map(Vec::len).sum(),
        };

        Self {
            platform_id: catalog.platform_id.clone(),
            entry_count: catalog.entries.len(),
            catalog_fingerprint: fingerprint(catalog),
            postings,
            stats,
        }
    }

    pub fn platform_id(&self) -> &str {
        &self.platform_id
    }

    pub fn stats(&self) -> &IndexStats {
        &self.stats
    }

    /// Confere plataforma, quantidade e conteúdo pesquisável antes de
    /// reutilizar o índice. Evita resultados silenciosamente obsoletos.
    pub fn is_compatible(&self, catalog: &GameCatalog) -> bool {
        self.platform_id == catalog.platform_id
            && self.entry_count == catalog.entries.len()
            && self.catalog_fingerprint == fingerprint(catalog)
    }

    /// Retorna candidatos que contêm todos os trigrams da busca.
    ///
    /// Para termos menores que três caracteres retorna `None`, indicando que
    /// o chamador deve fazer uma varredura completa. Para termos maiores, os
    /// candidatos são apenas uma pré-seleção: a busca exata deve ser aplicada
    /// em seguida, pois trigrams podem aparecer em campos diferentes.
    pub fn candidate_indices(&self, text: &str) -> Option<Vec<usize>> {
        let normalized = text.trim().to_lowercase();
        let grams = trigrams(&normalized);

        if grams.is_empty() {
            return None;
        }

        let unique_grams = grams.into_iter().collect::<BTreeSet<_>>();
        let mut lists = Vec::<&Vec<usize>>::with_capacity(unique_grams.len());

        for gram in &unique_grams {
            let Some(indices) = self.postings.get(gram) else {
                return Some(Vec::new());
            };
            lists.push(indices);
        }

        lists.sort_by_key(|indices| indices.len());

        let Some(shortest) = lists.first() else {
            return None;
        };

        let candidates = shortest
            .iter()
            .copied()
            .filter(|candidate| {
                lists
                    .iter()
                    .skip(1)
                    .all(|indices| indices.binary_search(candidate).is_ok())
            })
            .collect();

        Some(candidates)
    }
}

fn searchable_fields(entry: &GameEntry) -> Vec<String> {
    vec![
        entry.name.clone().unwrap_or_default(),
        entry.path.clone(),
        entry.description.clone().unwrap_or_default(),
        entry.developer.clone().unwrap_or_default(),
        entry.publisher.clone().unwrap_or_default(),
        entry.genre.clone().unwrap_or_default(),
    ]
}

fn trigrams(value: &str) -> Vec<String> {
    let chars = value.chars().collect::<Vec<_>>();
    if chars.len() < 3 {
        return Vec::new();
    }

    chars
        .windows(3)
        .map(|window| window.iter().collect::<String>())
        .collect()
}

fn fingerprint(catalog: &GameCatalog) -> u64 {
    // FNV-1a é usado somente como assinatura em memória, não como hash
    // criptográfico nem como formato persistente.
    let mut hash = 0xcbf29ce484222325u64;
    hash_bytes(&mut hash, catalog.platform_id.as_bytes());
    hash_bytes(&mut hash, &(catalog.entries.len() as u64).to_le_bytes());

    for entry in &catalog.entries {
        let kind = match &entry.kind {
            GameEntryKind::Game => b"game".as_slice(),
            GameEntryKind::Folder => b"folder".as_slice(),
        };
        hash_bytes(&mut hash, kind);
        hash_bytes(&mut hash, entry.path.as_bytes());
        hash_optional(&mut hash, entry.name.as_deref());
        hash_optional(&mut hash, entry.description.as_deref());
        hash_optional(&mut hash, entry.developer.as_deref());
        hash_optional(&mut hash, entry.publisher.as_deref());
        hash_optional(&mut hash, entry.genre.as_deref());
    }

    hash
}

fn hash_optional(hash: &mut u64, value: Option<&str>) {
    match value {
        Some(value) => {
            hash_bytes(hash, &[1]);
            hash_bytes(hash, value.as_bytes());
        }
        None => hash_bytes(hash, &[0]),
    }
}

fn hash_bytes(hash: &mut u64, bytes: &[u8]) {
    for byte in bytes {
        *hash ^= u64::from(*byte);
        *hash = hash.wrapping_mul(0x100000001b3);
    }
    // Separador para diferenciar concatenações de campos distintos.
    *hash ^= 0xff;
    *hash = hash.wrapping_mul(0x100000001b3);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use ugee_domain::{GameCatalog, GameEntry, GameMedia};

    fn game(path: &str, name: &str, description: Option<&str>) -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: path.to_owned(),
            name: Some(name.to_owned()),
            description: description.map(str::to_owned),
            rating: None,
            release_date: None,
            developer: Some("Studio Test".to_owned()),
            publisher: Some("Publisher".to_owned()),
            genre: Some("RPG".to_owned()),
            players: None,
            favorite: None,
            play_count: None,
            last_played: None,
            hidden: None,
            kid_game: None,
            hash: None,
            media: GameMedia::default(),
            extra_metadata: BTreeMap::new(),
        }
    }

    fn catalog() -> GameCatalog {
        GameCatalog::new(
            "saturn",
            vec![
                game(
                    "./Panzer Dragoon Saga.cue",
                    "Panzer Dragoon Saga",
                    Some("A legendary journey"),
                ),
                game("./Sonic R.cue", "Sonic R", None),
                game("./Burning Rangers.cue", "Burning Rangers", None),
                game("./Short.cue", "AB", None),
            ],
        )
    }

    #[test]
    fn builds_trigram_postings_and_reports_stats() {
        let catalog = catalog();
        let index = GameLibraryIndex::build(&catalog);

        assert_eq!(index.platform_id(), "saturn");
        assert_eq!(index.stats().entries_indexed, 4);
        assert!(index.stats().distinct_trigrams > 0);
        assert!(index.stats().postings >= index.stats().distinct_trigrams);
    }

    #[test]
    fn returns_candidate_for_substring_search() {
        let index = GameLibraryIndex::build(&catalog());
        let candidates = index.candidate_indices("DRAGOON").unwrap();

        assert_eq!(candidates, vec![0]);
    }

    #[test]
    fn returns_empty_candidates_when_trigram_is_absent() {
        let index = GameLibraryIndex::build(&catalog());
        assert_eq!(index.candidate_indices("zzzzunknown"), Some(Vec::new()));
    }

    #[test]
    fn falls_back_for_terms_shorter_than_three_characters() {
        let index = GameLibraryIndex::build(&catalog());
        assert_eq!(index.candidate_indices("ab"), None);
        assert_eq!(index.candidate_indices(""), None);
    }

    #[test]
    fn candidate_union_can_have_false_positives_but_never_drops_a_real_match() {
        let catalog = GameCatalog::new(
            "saturn",
            vec![
                game("./first.cue", "abc title", None),
                game("./second.cue", "xyz title", None),
                game("./third.cue", "unrelated", None),
            ],
        );
        let index = GameLibraryIndex::build(&catalog);
        let candidates = index.candidate_indices("abc xyz").unwrap();

        // Cada trigram existe no índice, mas em entradas diferentes. A
        // interseção pode ser vazia, o que é seguro para busca de frase exata:
        // nenhum campo contém "abc xyz" integralmente.
        assert!(candidates.is_empty());
    }

    #[test]
    fn rejects_catalogs_changed_after_index_creation() {
        let original = catalog();
        let index = GameLibraryIndex::build(&original);
        assert!(index.is_compatible(&original));

        let mut changed = original.clone();
        changed.entries[0].name = Some("Renamed Game".to_owned());
        assert!(!index.is_compatible(&changed));
    }

    #[test]
    fn rejects_different_platform_and_entry_count() {
        let original = catalog();
        let index = GameLibraryIndex::build(&original);

        let other_platform = GameCatalog::new("ps2", original.entries.clone());
        let fewer_entries = GameCatalog::new("saturn", original.entries[..3].to_vec());

        assert!(!index.is_compatible(&other_platform));
        assert!(!index.is_compatible(&fewer_entries));
    }

    #[test]
    fn keeps_duplicate_paths_as_distinct_indices() {
        let catalog = GameCatalog::new(
            "saturn",
            vec![
                game("./same.cue", "First Game", None),
                game("./same.cue", "Second Game", None),
            ],
        );
        let index = GameLibraryIndex::build(&catalog);
        let candidates = index.candidate_indices("same").unwrap();

        assert_eq!(candidates, vec![0, 1]);
    }

    #[test]
    fn indexes_unicode_substrings_by_characters_not_bytes() {
        let catalog = GameCatalog::new(
            "saturn",
            vec![game("./ação.cue", "Ação Total", None)],
        );
        let index = GameLibraryIndex::build(&catalog);

        assert_eq!(index.candidate_indices("ção"), Some(vec![0]));
    }
}

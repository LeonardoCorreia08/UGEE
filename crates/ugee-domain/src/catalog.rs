use crate::Platform;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Catálogo ordenado. A ordem do arquivo de origem é preservada.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformCatalog {
    pub platforms: Vec<Platform>,
}

impl PlatformCatalog {
    pub fn new(platforms: Vec<Platform>) -> Self {
        Self { platforms }
    }

    pub fn len(&self) -> usize {
        self.platforms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.platforms.is_empty()
    }

    /// Retorna todas as ocorrências do ID. Não descarta duplicatas.
    pub fn find_all_by_id<'a>(&'a self, id: &'a str) -> impl Iterator<Item = &'a Platform> {
        self.platforms
            .iter()
            .filter(move |platform| platform.id == id)
    }

    pub fn find_by_stable_key(&self, stable_key: &str) -> Option<&Platform> {
        self.platforms
            .iter()
            .find(|platform| platform.stable_key() == stable_key)
    }

    pub fn stats(&self) -> CatalogStats {
        let mut id_counts = BTreeMap::<String, usize>::new();
        let mut emulator_ids = HashSet::<String>::new();
        let mut core_ids = HashSet::<String>::new();

        let mut emulator_bindings = 0usize;
        let mut core_bindings = 0usize;
        let mut platforms_without_emulators = 0usize;

        for platform in &self.platforms {
            *id_counts.entry(platform.id.clone()).or_default() += 1;

            if platform.emulators.is_empty() {
                platforms_without_emulators += 1;
            }

            emulator_bindings += platform.emulators.len();

            for emulator in &platform.emulators {
                emulator_ids.insert(emulator.id.clone());
                core_bindings += emulator.cores.len();

                for core in &emulator.cores {
                    core_ids.insert(core.id.clone());
                }
            }
        }

        let duplicate_ids = id_counts
            .into_iter()
            .filter(|(_, occurrences)| *occurrences > 1)
            .map(|(id, occurrences)| DuplicatePlatformId { id, occurrences })
            .collect::<Vec<_>>();

        CatalogStats {
            platform_count: self.platforms.len(),
            unique_platform_ids: self
                .platforms
                .iter()
                .map(|platform| platform.id.as_str())
                .collect::<HashSet<_>>()
                .len(),
            emulator_bindings,
            distinct_emulators: emulator_ids.len(),
            core_bindings,
            distinct_cores: core_ids.len(),
            platforms_without_emulators,
            duplicate_ids,
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DuplicatePlatformId {
    pub id: String,
    pub occurrences: usize,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CatalogStats {
    pub platform_count: usize,
    pub unique_platform_ids: usize,
    pub emulator_bindings: usize,
    pub distinct_emulators: usize,
    pub core_bindings: usize,
    pub distinct_cores: usize,
    pub platforms_without_emulators: usize,
    pub duplicate_ids: Vec<DuplicatePlatformId>,
}

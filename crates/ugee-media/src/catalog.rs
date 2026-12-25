use crate::{MediaAvailability, MediaResolveError, MediaResolver, ResolvedMediaAsset};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ugee_domain::GameCatalog;


#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMediaReference {
    pub media_type: String,
    #[serde(flatten)]
    pub resolved: ResolvedMediaAsset,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedGameMedia {
    pub game_path: String,
    pub game_name: Option<String>,
    pub assets: Vec<ResolvedMediaReference>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedMediaCatalog {
    pub platform_id: String,
    pub source_file: Option<String>,
    pub entries: Vec<ResolvedGameMedia>,
}

impl ResolvedMediaCatalog {
    pub fn stats(&self) -> MediaCatalogStats {
        let mut by_type = BTreeMap::<String, usize>::new();
        let mut files = 0;
        let mut directories = 0;
        let mut missing = 0;
        let mut inaccessible = 0;
        let mut other = 0;
        let mut total_assets = 0;

        for entry in &self.entries {
            for asset in &entry.assets {
                total_assets += 1;
                *by_type.entry(asset.media_type.clone()).or_default() += 1;

                match asset.resolved.availability {
                    MediaAvailability::File => files += 1,
                    MediaAvailability::Directory => directories += 1,
                    MediaAvailability::Missing => missing += 1,
                    MediaAvailability::Inaccessible => inaccessible += 1,
                    MediaAvailability::Other => other += 1,
                }
            }
        }

        MediaCatalogStats {
            entries_with_media: self.entries.len(),
            total_assets,
            files,
            directories,
            missing,
            inaccessible,
            other,
            by_type,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MediaCatalogStats {
    pub entries_with_media: usize,
    pub total_assets: usize,
    pub files: usize,
    pub directories: usize,
    pub missing: usize,
    pub inaccessible: usize,
    pub other: usize,
    pub by_type: BTreeMap<String, usize>,
}

impl MediaResolver {
    /// Resolve as referências de mídia de todas as entradas que possuem mídia.
    ///
    /// As pastas de navegação também podem carregar imagens; por isso elas
    /// são preservadas quando têm referências de mídia.
    pub fn resolve_catalog(
        &self,
        catalog: &GameCatalog,
    ) -> Result<ResolvedMediaCatalog, MediaResolveError> {
        let mut entries = Vec::new();

        for entry in &catalog.entries {
            if entry.media.references.is_empty() {
                continue;
            }

            let mut assets = Vec::with_capacity(entry.media.references.len());

            for (media_type, original_path) in &entry.media.references {
                let resolved = self.resolve(original_path)?;
                assets.push(ResolvedMediaReference {
                    media_type: media_type.clone(),
                    resolved,
                });
            }

            entries.push(ResolvedGameMedia {
                game_path: entry.path.clone(),
                game_name: entry.name.clone(),
                assets,
            });
        }

        Ok(ResolvedMediaCatalog {
            platform_id: catalog.platform_id.clone(),
            source_file: catalog.source_file.clone(),
            entries,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, path::PathBuf};
    use ugee_library::parse_gamelist_from_str;

    #[test]
    fn resolves_media_references_for_a_game_catalog() {
        let base = env::temp_dir().join(format!(
            "ugee-media-catalog-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("images")).unwrap();
        fs::write(base.join("images/cover.png"), b"test").unwrap();

        let xml = r#"
            <gameList>
              <game>
                <path>./game.cue</path>
                <name>Jogo de teste</name>
                <image>./images/cover.png</image>
                <video>./videos/missing.mp4</video>
              </game>
              <game>
                <path>./no-media.cue</path>
                <name>Sem mídia</name>
              </game>
            </gameList>
        "#;

        let games = parse_gamelist_from_str(xml, "saturn").unwrap();
        let resolver = MediaResolver::new(base.clone()).with_home_dir(None);
        let media = resolver.resolve_catalog(&games).unwrap();
        let stats = media.stats();

        assert_eq!(media.entries.len(), 1);
        assert_eq!(media.entries[0].game_name.as_deref(), Some("Jogo de teste"));
        assert_eq!(stats.entries_with_media, 1);
        assert_eq!(stats.total_assets, 2);
        assert_eq!(stats.files, 1);
        assert_eq!(stats.missing, 1);
        assert_eq!(stats.by_type.get("image"), Some(&1));
        assert_eq!(stats.by_type.get("video"), Some(&1));

        assert_eq!(
            PathBuf::from(media.entries[0].assets[0].resolved.resolved_path.as_str()),
            base.join("images/cover.png")
        );

        fs::remove_dir_all(base).unwrap();
    }
}

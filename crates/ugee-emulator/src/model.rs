use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

use crate::EmulatorProfileError;
use ugee_domain::Platform;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorProfileCatalog {
    pub schema_version: u32,
    pub profiles: Vec<EmulatorProfile>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EmulatorProfile {
    pub id: String,
    pub display_name: String,
    /// Template opcional que substitui o template da associação no plano.
    pub command_template: Option<String>,
    /// Lista vazia significa que o perfil não restringe plataformas.
    pub supported_platforms: Vec<String>,
    /// Lista vazia significa que o perfil não adiciona restrição de núcleos.
    pub supported_cores: Vec<String>,
}

impl EmulatorProfileCatalog {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;

    pub fn new(profiles: Vec<EmulatorProfile>) -> Self {
        Self {
            schema_version: Self::CURRENT_SCHEMA_VERSION,
            profiles,
        }
    }

    pub fn profiles(&self) -> &[EmulatorProfile] {
        &self.profiles
    }

    pub fn find(&self, id: &str) -> Option<&EmulatorProfile> {
        self.profiles
            .iter()
            .find(|profile| profile.id.eq_ignore_ascii_case(id))
    }

    pub fn load_json(path: impl AsRef<Path>) -> Result<Self, EmulatorProfileError> {
        let bytes = std::fs::read(path.as_ref())
            .map_err(|error| EmulatorProfileError::Io(error.to_string()))?;
        let catalog: Self = serde_json::from_slice(&bytes)
            .map_err(|error| EmulatorProfileError::Json(error.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), EmulatorProfileError> {
        if self.schema_version != Self::CURRENT_SCHEMA_VERSION {
            return Err(EmulatorProfileError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: Self::CURRENT_SCHEMA_VERSION,
            });
        }

        let mut ids = HashSet::new();
        for (index, profile) in self.profiles.iter().enumerate() {
            let id = profile.id.trim();
            if id.is_empty() {
                return Err(EmulatorProfileError::EmptyProfileId { index });
            }
            if !ids.insert(id.to_ascii_lowercase()) {
                return Err(EmulatorProfileError::DuplicateProfileId {
                    id: profile.id.clone(),
                });
            }
            if profile.display_name.trim().is_empty() {
                return Err(EmulatorProfileError::EmptyDisplayName {
                    id: profile.id.clone(),
                });
            }
            if profile
                .command_template
                .as_deref()
                .is_some_and(|value| value.trim().is_empty())
            {
                return Err(EmulatorProfileError::EmptyCommandTemplate {
                    id: profile.id.clone(),
                });
            }
            validate_unique_values(&profile.supported_platforms, &profile.id)?;
            validate_unique_values(&profile.supported_cores, &profile.id)?;
        }
        Ok(())
    }

    pub fn resolve_for_platform<'a>(
        &'a self,
        platform: &Platform,
        emulator_id: &str,
        core_id: Option<&str>,
    ) -> Result<&'a EmulatorProfile, EmulatorProfileError> {
        self.validate()?;

        let binding = platform
            .emulators
            .iter()
            .find(|item| item.id.eq_ignore_ascii_case(emulator_id))
            .ok_or_else(|| EmulatorProfileError::EmulatorNotBoundToPlatform {
                platform_id: platform.id.clone(),
                emulator_id: emulator_id.to_owned(),
            })?;

        match (binding.cores.is_empty(), core_id) {
            (true, Some(core)) => {
                return Err(EmulatorProfileError::CoreUnexpected {
                    emulator_id: emulator_id.to_owned(),
                    core_id: core.to_owned(),
                });
            }
            (false, None) => {
                return Err(EmulatorProfileError::CoreRequired {
                    emulator_id: emulator_id.to_owned(),
                });
            }
            (false, Some(core))
                if !binding
                    .cores
                    .iter()
                    .any(|item| item.id.eq_ignore_ascii_case(core)) =>
            {
                return Err(EmulatorProfileError::CoreNotBoundToEmulator {
                    emulator_id: emulator_id.to_owned(),
                    core_id: core.to_owned(),
                });
            }
            _ => {}
        }

        let profile =
            self.find(emulator_id)
                .ok_or_else(|| EmulatorProfileError::ProfileNotFound {
                    id: emulator_id.to_owned(),
                })?;

        if !profile.supported_platforms.is_empty()
            && !profile
                .supported_platforms
                .iter()
                .any(|id| id.eq_ignore_ascii_case(&platform.id))
        {
            return Err(EmulatorProfileError::PlatformNotSupported {
                profile_id: profile.id.clone(),
                platform_id: platform.id.clone(),
            });
        }

        if !profile.supported_cores.is_empty() {
            let Some(core) = core_id else {
                return Err(EmulatorProfileError::CoreNotSupported {
                    profile_id: profile.id.clone(),
                    core_id: String::new(),
                });
            };
            if !profile
                .supported_cores
                .iter()
                .any(|id| id.eq_ignore_ascii_case(core))
            {
                return Err(EmulatorProfileError::CoreNotSupported {
                    profile_id: profile.id.clone(),
                    core_id: core.to_owned(),
                });
            }
        }

        Ok(profile)
    }
}

fn validate_unique_values(values: &[String], profile_id: &str) -> Result<(), EmulatorProfileError> {
    let mut seen = HashSet::new();
    for value in values {
        if value.trim().is_empty() {
            return Err(EmulatorProfileError::EmptyRestrictionValue {
                profile_id: profile_id.to_owned(),
            });
        }
        if !seen.insert(value.to_ascii_lowercase()) {
            return Err(EmulatorProfileError::DuplicateRestrictionValue {
                profile_id: profile_id.to_owned(),
                value: value.clone(),
            });
        }
    }
    Ok(())
}

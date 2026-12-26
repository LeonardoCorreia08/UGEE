use crate::InputProfileError;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::Path;

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InputProfileCatalog {
    pub schema_version: u32,
    pub profiles: Vec<InputProfile>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InputProfile {
    pub id: String,
    pub display_name: String,
    /// Lista vazia significa que o perfil pode ser usado em qualquer plataforma.
    pub platform_ids: Vec<String>,
    pub device_match: Option<DeviceMatch>,
    /// Percentual de zona morta, limitado a 50%.
    pub deadzone_percent: u8,
    pub bindings: Vec<ControlBinding>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeviceMatch {
    pub name_contains: Option<String>,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub struct ControlBinding {
    pub control: LogicalControl,
    pub source: InputSource,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum LogicalControl {
    Up,
    Down,
    Left,
    Right,
    A,
    B,
    X,
    Y,
    Start,
    Select,
    L1,
    R1,
    L2,
    R2,
    L3,
    R3,
    Hotkey,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum AxisDirection {
    Negative,
    Positive,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum HatDirection {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InputSource {
    Button {
        index: u16,
    },
    Axis {
        index: u16,
        direction: AxisDirection,
    },
    Hat {
        index: u16,
        direction: HatDirection,
    },
}

impl InputProfileCatalog {
    pub const CURRENT_SCHEMA_VERSION: u32 = 1;

    pub fn new(profiles: Vec<InputProfile>) -> Self {
        Self {
            schema_version: Self::CURRENT_SCHEMA_VERSION,
            profiles,
        }
    }

    pub fn profiles(&self) -> &[InputProfile] {
        &self.profiles
    }

    pub fn load_json(path: impl AsRef<Path>) -> Result<Self, InputProfileError> {
        let bytes = std::fs::read(path.as_ref())
            .map_err(|error| InputProfileError::Io(error.to_string()))?;
        let catalog: Self = serde_json::from_slice(&bytes)
            .map_err(|error| InputProfileError::Json(error.to_string()))?;
        catalog.validate()?;
        Ok(catalog)
    }

    pub fn validate(&self) -> Result<(), InputProfileError> {
        if self.schema_version != Self::CURRENT_SCHEMA_VERSION {
            return Err(InputProfileError::UnsupportedSchemaVersion {
                found: self.schema_version,
                supported: Self::CURRENT_SCHEMA_VERSION,
            });
        }

        let mut profile_ids = HashSet::new();
        for (profile_index, profile) in self.profiles.iter().enumerate() {
            let id = profile.id.trim();
            if id.is_empty() {
                return Err(InputProfileError::EmptyProfileId {
                    index: profile_index,
                });
            }
            if !profile_ids.insert(id.to_ascii_lowercase()) {
                return Err(InputProfileError::DuplicateProfileId {
                    id: profile.id.clone(),
                });
            }
            if profile.display_name.trim().is_empty() {
                return Err(InputProfileError::EmptyDisplayName {
                    id: profile.id.clone(),
                });
            }
            if profile.deadzone_percent > 50 {
                return Err(InputProfileError::DeadzoneOutOfRange {
                    id: profile.id.clone(),
                    value: profile.deadzone_percent,
                });
            }
            if profile.bindings.is_empty() {
                return Err(InputProfileError::NoBindings {
                    id: profile.id.clone(),
                });
            }

            let mut platforms = HashSet::new();
            for platform_id in &profile.platform_ids {
                if platform_id.trim().is_empty()
                    || !platforms.insert(platform_id.to_ascii_lowercase())
                {
                    return Err(InputProfileError::InvalidPlatformRestriction {
                        profile_id: profile.id.clone(),
                        platform_id: platform_id.clone(),
                    });
                }
            }

            if let Some(device) = &profile.device_match {
                let has_name = device
                    .name_contains
                    .as_deref()
                    .is_some_and(|value| !value.trim().is_empty());
                if !has_name && device.vendor_id.is_none() && device.product_id.is_none() {
                    return Err(InputProfileError::EmptyDeviceMatcher {
                        id: profile.id.clone(),
                    });
                }
            }

            let mut logical_controls = HashSet::new();
            let mut physical_sources = HashSet::new();
            for binding in &profile.bindings {
                if !logical_controls.insert(binding.control) {
                    return Err(InputProfileError::DuplicateLogicalControl {
                        id: profile.id.clone(),
                        control: format!("{:?}", binding.control),
                    });
                }
                if !physical_sources.insert(binding.source.clone()) {
                    return Err(InputProfileError::DuplicatePhysicalSource {
                        id: profile.id.clone(),
                        source: format!("{:?}", binding.source),
                    });
                }
            }
        }
        Ok(())
    }

    pub fn profiles_for_platform<'a>(
        &'a self,
        platform_id: &str,
    ) -> impl Iterator<Item = &'a InputProfile> + 'a {
        let platform_id = platform_id.to_ascii_lowercase();
        self.profiles.iter().filter(move |profile| {
            profile.platform_ids.is_empty()
                || profile
                    .platform_ids
                    .iter()
                    .any(|id| id.eq_ignore_ascii_case(&platform_id))
        })
    }
}

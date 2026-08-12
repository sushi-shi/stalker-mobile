use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StableIdError {
    value: String,
}

impl fmt::Display for StableIdError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "invalid stable ID {:?}; use lowercase ASCII letters, digits, '.', '-', '_' or '/'",
            self.value
        )
    }
}

impl std::error::Error for StableIdError {}

fn valid(value: &str) -> bool {
    let mut bytes = value.bytes();
    matches!(bytes.next(), Some(b'a'..=b'z'))
        && bytes.all(|byte| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-' | b'_' | b'/'))
}

macro_rules! stable_id {
    ($name:ident) => {
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(String);

        impl $name {
            pub fn new(value: impl Into<String>) -> Result<Self, StableIdError> {
                let value = value.into();
                if valid(&value) {
                    Ok(Self(value))
                } else {
                    Err(StableIdError { value })
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str(&self.0)
            }
        }

        impl AsRef<str> for $name {
            fn as_ref(&self) -> &str {
                self.as_str()
            }
        }

        impl FromStr for $name {
            type Err = StableIdError;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = StableIdError;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }
    };
}

stable_id!(DialogueId);
stable_id!(EntityId);
stable_id!(ExhibitId);
stable_id!(ItemId);
stable_id!(LevelId);
stable_id!(TextKey);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stable_ids_are_portable_and_path_safe() {
        assert!(LevelId::new("levels/l0").is_ok());
        assert!(TextKey::new("dialogue.rusty-line-1").is_ok());
        assert!(LevelId::new("../L0").is_err());
        assert!(LevelId::new("").is_err());
    }
}

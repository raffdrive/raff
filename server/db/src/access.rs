//! What somebody may do with a file or folder, from least to most.

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    /// Open and download.
    View,
    /// Also add, change and delete.
    Edit,
    /// Also decide who else may open it.
    Manage,
    Owner,
}

/// The numbers leave room for levels in between. Of one that only a newer Raff knows, the lower
/// one counts.
impl From<i16> for Level {
    fn from(number: i16) -> Self {
        match number {
            40.. => Self::Owner,
            30.. => Self::Manage,
            20.. => Self::Edit,
            _ => Self::View,
        }
    }
}

//! Board read adapter over an exported JSON file (#1049): an array of cards. Read-only by
//! construction; a missing or unreadable file is an unavailable board, never an empty one.
use portfolio_app::planning_preview::{BoardCard, BoardRead, BoardUnavailable};
use std::path::PathBuf;

pub struct FileBoard(pub PathBuf);

impl BoardRead for FileBoard {
    fn cards(&self, project: &str) -> Result<Vec<BoardCard>, BoardUnavailable> {
        let bytes = std::fs::read(&self.0).map_err(|e| BoardUnavailable(format!("read: {e}")))?;
        let all: Vec<BoardCard> =
            serde_json::from_slice(&bytes).map_err(|e| BoardUnavailable(format!("parse: {e}")))?;
        Ok(all.into_iter().filter(|c| c.project == project).collect())
    }
}

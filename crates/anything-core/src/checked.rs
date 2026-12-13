//! When each indexed folder was last gone through.
//!
//! A folder is *gone through* when a scan of it has come to its end: every
//! folder in it was listed, what is new was taken in and what is gone was
//! taken out. The index is as the disk was at that moment, and whatever is
//! followed since.
//!
//! Normally nobody needs to know when that was: every start goes through
//! every folder again. Where the settings leave that to be asked for
//! ([`Config::rescan_automatically`](crate::config::Config)), two things
//! depend on it. A folder that was never gone through to the end — it was
//! just added, or the program was closed in the middle — has an index that
//! is not one yet, and is gone through without being asked. And the person
//! who decides when to look again can be told when that was last done.
//!
//! The record is a file in the index folder (`checked.json`), written
//! right after the file table is: a time in it is never newer than what
//! the table on disk holds. It goes when the index goes.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::place::{along, Style};

/// The format of the file.
const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Stored {
    format: u32,
    /// Folder, and when the last scan of it ended (seconds since 1970).
    folders: BTreeMap<String, i64>,
}

/// The record.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Checked {
    folders: BTreeMap<String, i64>,
}

impl Checked {
    /// Read the record. A file that is not there, or that cannot be
    /// understood, is an empty record: every folder is gone through once
    /// more, and the record is written anew.
    pub fn load(file: &Path) -> Checked {
        let text = match std::fs::read_to_string(file) {
            Ok(text) => text,
            Err(e) => {
                if e.kind() != io::ErrorKind::NotFound {
                    log::warn!("cannot read {}: {e}", file.display());
                }
                return Checked::default();
            }
        };
        match serde_json::from_str::<Stored>(&text) {
            Ok(stored) if stored.format == FORMAT => Checked {
                folders: stored.folders,
            },
            Ok(_) | Err(_) => {
                log::warn!("{} cannot be understood; starting anew", file.display());
                Checked::default()
            }
        }
    }

    /// Write the record, in one piece.
    pub fn save(&self, file: &Path) -> io::Result<()> {
        if let Some(parent) = file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let stored = Stored {
            format: FORMAT,
            folders: self.folders.clone(),
        };
        let json = serde_json::to_string_pretty(&stored).map_err(io::Error::other)?;
        let tmp = file.with_extension("json.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, file)
    }

    /// When `folder` was last gone through, if it ever was.
    pub fn at(&self, folder: &str) -> Option<i64> {
        self.folders.get(folder).copied()
    }

    /// `folder` was gone through at `now`.
    pub fn set(&mut self, folder: &str, now: i64) {
        self.folders.insert(folder.to_string(), now);
    }

    /// Forget the folders that `keep` does not want. Returns whether there
    /// were any.
    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) -> bool {
        let before = self.folders.len();
        self.folders.retain(|folder, _| keep(folder));
        self.folders.len() != before
    }

    /// Since when all of `folders` have been gone through: the earliest of
    /// their times. `None` when one of them never was, or there are none.
    pub fn all_since<'a>(&self, folders: impl IntoIterator<Item = &'a str>) -> Option<i64> {
        let mut earliest: Option<i64> = None;
        for folder in folders {
            let at = self.at(folder)?;
            earliest = Some(earliest.map_or(at, |so_far| so_far.min(at)));
        }
        earliest
    }

    /// Folders have moved (see [`crate::place`]): each is on record under
    /// what it is now. Returns whether anything changed.
    pub fn follow(&mut self, followed: &[(String, String)]) -> bool {
        let mut changed = false;
        for folder in self.folders.keys().cloned().collect::<Vec<_>>() {
            let Some(now) = along(followed, &folder, Style::HERE) else {
                continue;
            };
            if let Some(at) = self.folders.remove(&folder) {
                self.folders.entry(now).or_insert(at);
                changed = true;
            }
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::MAIN_SEPARATOR_STR;

    fn sep(s: &str) -> String {
        s.replace('/', MAIN_SEPARATOR_STR)
    }

    #[test]
    fn the_record_survives_being_saved() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("index").join("checked.json");
        assert_eq!(Checked::load(&file), Checked::default());
        let mut checked = Checked::default();
        checked.set("/a", 100);
        checked.set("/b", 200);
        checked.set("/a", 300);
        checked.save(&file).unwrap();
        let loaded = Checked::load(&file);
        assert_eq!(loaded, checked);
        assert_eq!(loaded.at("/a"), Some(300));
        assert_eq!(loaded.at("/c"), None);
    }

    #[test]
    fn a_file_that_cannot_be_understood_is_an_empty_record() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("checked.json");
        std::fs::write(&file, "{\"format\":1,\"folders\":[").unwrap();
        assert_eq!(Checked::load(&file), Checked::default());
        std::fs::write(&file, "{\"format\":99,\"folders\":{\"/a\":1}}").unwrap();
        assert_eq!(Checked::load(&file), Checked::default());
    }

    #[test]
    fn all_are_checked_since_the_one_that_was_checked_first() {
        let mut checked = Checked::default();
        checked.set("/a", 300);
        checked.set("/b", 200);
        assert_eq!(checked.all_since(["/a", "/b"]), Some(200));
        assert_eq!(checked.all_since(["/a"]), Some(300));
        assert_eq!(checked.all_since(["/a", "/c"]), None);
        assert_eq!(checked.all_since([]), None);
    }

    #[test]
    fn folders_that_are_gone_are_forgotten() {
        let mut checked = Checked::default();
        checked.set("/a", 1);
        checked.set("/b", 2);
        assert!(!checked.retain(|_| true));
        assert!(checked.retain(|folder| folder == "/b"));
        assert_eq!(checked.at("/a"), None);
        assert_eq!(checked.at("/b"), Some(2));
    }

    #[test]
    fn a_folder_that_moved_keeps_its_time() {
        let mut checked = Checked::default();
        checked.set(&sep("/old/photos"), 5);
        checked.set(&sep("/other"), 7);
        let followed = vec![(sep("/old/photos"), sep("/new/photos"))];
        assert!(checked.follow(&followed));
        assert_eq!(checked.at(&sep("/old/photos")), None);
        assert_eq!(checked.at(&sep("/new/photos")), Some(5));
        assert_eq!(checked.at(&sep("/other")), Some(7));
        assert!(!checked.follow(&followed));
    }
}

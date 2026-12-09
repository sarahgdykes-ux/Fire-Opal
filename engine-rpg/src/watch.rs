//! Noticing when files change, by looking at them now and then (no operating
//! system hooks, so it works the same everywhere). Used to reload maps and
//! data while a game runs.

use std::path::PathBuf;
use std::time::SystemTime;

/// What a file looked like when last checked: when it was changed and how
/// long it was. `None` means the file wasn't there.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(path: &PathBuf) -> Stamp {
    let meta = std::fs::metadata(path).ok()?;
    Some((meta.modified().ok()?, meta.len()))
}

/// A set of files to watch, each with a name to report it by.
pub struct FileWatcher {
    files: Vec<(String, PathBuf, Stamp)>,
}

impl FileWatcher {
    /// Starts watching `files` (name, path), taking their present state as the
    /// starting point: only changes after this are reported.
    pub fn new(files: impl IntoIterator<Item = (String, PathBuf)>) -> Self {
        Self { files: files.into_iter().map(|(name, path)| { let s = stamp(&path); (name, path, s) }).collect() }
    }

    /// The names of the files that changed, appeared or vanished since the
    /// last call (or since `new`).
    pub fn poll(&mut self) -> Vec<String> {
        let mut changed = Vec::new();
        for (name, path, last) in &mut self.files {
            let now = stamp(path);
            if now != *last {
                *last = now;
                changed.push(name.clone());
            }
        }
        changed
    }

    pub fn len(&self) -> usize {
        self.files.len()
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fire_opal_watch_{tag}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Writes `text`, making sure the modified time moves on even on a coarse clock.
    fn write(path: &PathBuf, text: &str, seconds_later: u64) {
        std::fs::write(path, text).unwrap();
        let file = std::fs::File::options().write(true).open(path).unwrap();
        file.set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000 + seconds_later)).unwrap();
    }

    #[test]
    fn nothing_is_reported_until_something_changes() {
        let dir = temp_dir("quiet");
        let (a, b) = (dir.join("a.json"), dir.join("b.json"));
        write(&a, "one", 0);
        write(&b, "two", 0);
        let mut watcher = FileWatcher::new([("a".to_string(), a.clone()), ("b".to_string(), b.clone())]);
        assert_eq!(watcher.len(), 2);
        assert!(watcher.poll().is_empty());
        write(&a, "one!", 5);
        assert_eq!(watcher.poll(), ["a"]);
        assert!(watcher.poll().is_empty(), "a change is reported once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_change_that_keeps_the_length_is_seen_by_the_time() {
        let dir = temp_dir("time");
        let a = dir.join("a.json");
        write(&a, "abc", 0);
        let mut watcher = FileWatcher::new([("a".to_string(), a.clone())]);
        write(&a, "xyz", 7);
        assert_eq!(watcher.poll(), ["a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn files_that_vanish_and_come_back_are_reported_both_times() {
        let dir = temp_dir("gone");
        let a = dir.join("a.json");
        write(&a, "x", 0);
        let mut watcher = FileWatcher::new([("a".to_string(), a.clone())]);
        std::fs::remove_file(&a).unwrap();
        assert_eq!(watcher.poll(), ["a"]);
        assert!(watcher.poll().is_empty());
        write(&a, "x", 0);
        assert_eq!(watcher.poll(), ["a"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_missing_from_the_start_is_reported_when_it_appears() {
        let dir = temp_dir("late");
        let a = dir.join("a.json");
        let mut watcher = FileWatcher::new([("a".to_string(), a.clone())]);
        assert!(watcher.poll().is_empty());
        write(&a, "x", 0);
        assert_eq!(watcher.poll(), ["a"]);
        assert!(FileWatcher::new([]).is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

use std::fmt;
use std::path::Path;

/// First line of a save file; the number is the format version.
const HEADER: &str = "fire-opal-save 1";
const MAX_BYTES: usize = 4 * 1024 * 1024;
const MAX_ENTRIES: usize = 100_000;

/// A save file couldn't be written, read or understood.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveError(pub String);

impl fmt::Display for SaveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "save error: {}", self.0)
    }
}

impl std::error::Error for SaveError {}

fn err<T>(message: impl Into<String>) -> Result<T, SaveError> {
    Err(SaveError(message.into()))
}

/// Keys are letters, digits and `_ . : / -`, so a key never needs escaping.
fn valid_key(key: &str) -> bool {
    !key.is_empty()
        && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':' | '/' | '-'))
}

/// Game state as named values, saved as readable text: a version line, then
/// one `key=value` line per entry, in the order they were first set.
///
/// ```text
/// fire-opal-save 1
/// map=village
/// pos.x=272.5
/// inv.0=apple:3
/// ```
///
/// Values may hold any text (`\`, newlines and carriage returns are escaped).
/// Reading is strict: a bad header, a malformed or duplicate line is an error
/// naming the line, so a damaged file is refused instead of half-loaded.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SaveData {
    entries: Vec<(String, String)>,
}

impl SaveData {
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets `key` (replacing an earlier value). The key must be non-empty and
    /// made of letters, digits and `_ . : / -`.
    pub fn set(&mut self, key: &str, value: impl ToString) -> Result<(), SaveError> {
        if !valid_key(key) {
            return err(format!("'{key}' is not a valid save key"));
        }
        let value = value.to_string();
        match self.entries.iter_mut().find(|(k, _)| k == key) {
            Some(entry) => entry.1 = value,
            None => self.entries.push((key.to_string(), value)),
        }
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Like [`get`](Self::get) but a missing key is an error.
    pub fn require(&self, key: &str) -> Result<&str, SaveError> {
        self.get(key).ok_or_else(|| SaveError(format!("the save has no '{key}'")))
    }

    fn parse<T: std::str::FromStr>(&self, key: &str, what: &str) -> Result<T, SaveError> {
        self.require(key)?
            .parse()
            .map_err(|_| SaveError(format!("'{key}' should be {what}, got '{}'", self.get(key).unwrap_or(""))))
    }

    pub fn require_u32(&self, key: &str) -> Result<u32, SaveError> {
        self.parse(key, "a whole number")
    }

    /// A finite number.
    pub fn require_f32(&self, key: &str) -> Result<f32, SaveError> {
        let v: f32 = self.parse(key, "a number")?;
        if v.is_finite() { Ok(v) } else { err(format!("'{key}' should be a finite number")) }
    }

    pub fn require_bool(&self, key: &str) -> Result<bool, SaveError> {
        self.parse(key, "true or false")
    }

    /// Keys starting with `prefix`, in the order they were set.
    pub fn keys_with_prefix<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a str> + 'a {
        self.entries.iter().map(|(k, _)| k.as_str()).filter(move |k| k.starts_with(prefix))
    }

    /// The save as text, ready to write to a file.
    pub fn to_text(&self) -> String {
        let mut out = String::from(HEADER);
        out.push('\n');
        for (key, value) in &self.entries {
            out.push_str(key);
            out.push('=');
            for c in value.chars() {
                match c {
                    '\\' => out.push_str("\\\\"),
                    '\n' => out.push_str("\\n"),
                    '\r' => out.push_str("\\r"),
                    c => out.push(c),
                }
            }
            out.push('\n');
        }
        out
    }

    /// Reads text produced by [`to_text`](Self::to_text).
    pub fn from_text(text: &str) -> Result<SaveData, SaveError> {
        if text.len() > MAX_BYTES {
            return err("the save file is too large");
        }
        let mut lines = text.lines();
        match lines.next() {
            Some(HEADER) => {}
            Some(h) if h.starts_with("fire-opal-save") => {
                return err(format!("unsupported save version ('{h}'); this game reads '{HEADER}'"))
            }
            _ => return err("this is not a Fire Opal save file"),
        }
        let mut data = SaveData::new();
        for (i, line) in lines.enumerate() {
            let number = i + 2;
            if line.is_empty() {
                continue;
            }
            let Some((key, raw)) = line.split_once('=') else {
                return err(format!("line {number}: expected key=value"));
            };
            if !valid_key(key) {
                return err(format!("line {number}: '{key}' is not a valid key"));
            }
            if data.get(key).is_some() {
                return err(format!("line {number}: '{key}' appears twice"));
            }
            if data.len() >= MAX_ENTRIES {
                return err("the save has too many entries");
            }
            let mut value = String::with_capacity(raw.len());
            let mut chars = raw.chars();
            while let Some(c) = chars.next() {
                if c != '\\' {
                    value.push(c);
                    continue;
                }
                match chars.next() {
                    Some('\\') => value.push('\\'),
                    Some('n') => value.push('\n'),
                    Some('r') => value.push('\r'),
                    _ => return err(format!("line {number}: bad escape in the value of '{key}'")),
                }
            }
            data.entries.push((key.to_string(), value));
        }
        Ok(data)
    }

    /// Writes the save to `path`. It is written to a temporary file next to it
    /// and then moved into place, so a crash mid-save can't destroy the
    /// previous save.
    pub fn save_to_file(&self, path: impl AsRef<Path>) -> Result<(), SaveError> {
        let path = path.as_ref();
        let mut temp = path.as_os_str().to_owned();
        temp.push(".tmp");
        let io = |what: &str, e: std::io::Error| SaveError(format!("{what} '{}': {e}", path.display()));
        std::fs::write(&temp, self.to_text()).map_err(|e| io("couldn't write", e))?;
        std::fs::rename(&temp, path).map_err(|e| {
            let _ = std::fs::remove_file(&temp);
            io("couldn't replace", e)
        })
    }

    pub fn load_from_file(path: impl AsRef<Path>) -> Result<SaveData, SaveError> {
        let path = path.as_ref();
        let meta = std::fs::metadata(path).map_err(|e| SaveError(format!("couldn't read '{}': {e}", path.display())))?;
        if meta.len() > MAX_BYTES as u64 {
            return err("the save file is too large");
        }
        let text = std::fs::read_to_string(path)
            .map_err(|e| SaveError(format!("couldn't read '{}': {e}", path.display())))?;
        Self::from_text(&text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SaveData {
        let mut d = SaveData::new();
        d.set("map", "village").unwrap();
        d.set("pos.x", 272.5f32).unwrap();
        d.set("tips", 3u32).unwrap();
        d.set("music", true).unwrap();
        d.set("note", "line one\nline two \\ back\r\nslash").unwrap();
        d
    }

    #[test]
    fn text_round_trips_including_awkward_values() {
        let d = sample();
        let back = SaveData::from_text(&d.to_text()).unwrap();
        assert_eq!(back, d);
        assert_eq!(back.get("note"), Some("line one\nline two \\ back\r\nslash"));
    }

    #[test]
    fn the_text_is_readable() {
        let mut d = SaveData::new();
        d.set("map", "village").unwrap();
        d.set("hp", 7u32).unwrap();
        assert_eq!(d.to_text(), "fire-opal-save 1\nmap=village\nhp=7\n");
    }

    #[test]
    fn set_replaces_and_keeps_order() {
        let mut d = SaveData::new();
        d.set("a", 1).unwrap();
        d.set("b", 2).unwrap();
        d.set("a", 3).unwrap();
        assert_eq!(d.to_text(), "fire-opal-save 1\na=3\nb=2\n");
        assert_eq!(d.len(), 2);
    }

    #[test]
    fn typed_getters_report_which_key_is_wrong() {
        let mut d = sample();
        assert_eq!(d.require_f32("pos.x").unwrap(), 272.5);
        assert_eq!(d.require_u32("tips").unwrap(), 3);
        assert!(d.require_bool("music").unwrap());
        assert!(d.require("missing").unwrap_err().0.contains("'missing'"));
        assert!(d.require_u32("map").unwrap_err().0.contains("'map'"));
        d.set("neg", -1).unwrap();
        assert!(d.require_u32("neg").is_err());
        d.set("nan", "NaN").unwrap();
        d.set("inf", "inf").unwrap();
        assert!(d.require_f32("nan").is_err());
        assert!(d.require_f32("inf").is_err());
    }

    #[test]
    fn floats_survive_exactly() {
        for v in [0.1f32, -1234.5678, 1e-7, 3.4e38, 272.5] {
            let mut d = SaveData::new();
            d.set("v", v).unwrap();
            let back = SaveData::from_text(&d.to_text()).unwrap();
            assert_eq!(back.require_f32("v").unwrap(), v);
        }
    }

    #[test]
    fn bad_keys_are_refused() {
        let mut d = SaveData::new();
        for key in ["", "has space", "a=b", "new\nline", "ünï"] {
            assert!(d.set(key, 1).is_err(), "{key:?}");
        }
        assert!(d.set("ok_key.1:a/b-c", 1).is_ok());
    }

    #[test]
    fn prefix_lookup_keeps_order() {
        let mut d = SaveData::new();
        for k in ["picked.b", "x", "picked.a", "picked"] {
            d.set(k, 1).unwrap();
        }
        assert_eq!(d.keys_with_prefix("picked.").collect::<Vec<_>>(), ["picked.b", "picked.a"]);
    }

    #[test]
    fn damaged_files_are_refused_with_the_line_number() {
        let bad = |text: &str| SaveData::from_text(text).unwrap_err().0;
        assert!(bad("").contains("not a Fire Opal save"));
        assert!(bad("hello\n").contains("not a Fire Opal save"));
        assert!(bad("fire-opal-save 2\n").contains("unsupported save version"));
        assert!(bad("fire-opal-save 1\nnoequals\n").contains("line 2"));
        assert!(bad("fire-opal-save 1\na=1\nb c=2\n").contains("line 3"));
        assert!(bad("fire-opal-save 1\na=1\na=2\n").contains("appears twice"));
        assert!(bad("fire-opal-save 1\na=\\q\n").contains("bad escape"));
        assert!(bad("fire-opal-save 1\na=trailing\\").contains("bad escape"));
    }

    #[test]
    fn blank_lines_windows_line_endings_and_empty_values_are_fine() {
        let d = SaveData::from_text("fire-opal-save 1\r\n\r\na=\r\nb=2\r\n").unwrap();
        assert_eq!(d.get("a"), Some(""));
        assert_eq!(d.get("b"), Some("2"));
        assert!(SaveData::from_text("fire-opal-save 1\n").unwrap().is_empty());
    }

    #[test]
    fn files_round_trip_and_replace_the_old_save() {
        let dir = std::env::temp_dir().join(format!("fire_opal_save_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("slot1.txt");

        let mut first = SaveData::new();
        first.set("n", 1).unwrap();
        first.save_to_file(&path).unwrap();
        assert_eq!(SaveData::load_from_file(&path).unwrap(), first);

        let second = sample();
        second.save_to_file(&path).unwrap();
        assert_eq!(SaveData::load_from_file(&path).unwrap(), second);
        assert!(!dir.join("slot1.txt.tmp").exists(), "no temporary file is left behind");

        assert!(SaveData::load_from_file(dir.join("missing.txt")).is_err());
        std::fs::write(&path, "garbage").unwrap();
        assert!(SaveData::load_from_file(&path).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn saving_into_a_missing_folder_fails_cleanly() {
        let path = std::env::temp_dir().join("fire_opal_no_such_dir_xyz").join("s.txt");
        assert!(sample().save_to_file(path).is_err());
    }
}

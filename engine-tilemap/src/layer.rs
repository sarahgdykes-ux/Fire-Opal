use crate::error::TileMapError;
use crate::tileset::{TileId, EMPTY};

/// Largest layer accepted (tiles). Keeps allocations sane for bad input.
pub const MAX_TILES: usize = 16 * 1024 * 1024;

/// A rectangular grid of tile ids. `(0, 0)` is the top-left tile.
#[derive(Debug, Clone)]
pub struct TileLayer {
    pub name: String,
    /// Hidden layers are skipped when rendering (they still count for collision).
    pub visible: bool,
    width: u32,
    height: u32,
    tiles: Vec<TileId>,
}

impl TileLayer {
    /// A `width` x `height` layer filled with empty tiles.
    pub fn new(name: impl Into<String>, width: u32, height: u32) -> Result<Self, TileMapError> {
        let len = checked_len(width, height)?;
        Ok(Self {
            name: name.into(),
            visible: true,
            width,
            height,
            tiles: vec![EMPTY; len],
        })
    }

    /// Builds a layer from row-major tile ids.
    pub fn from_vec(
        name: impl Into<String>,
        width: u32,
        height: u32,
        tiles: Vec<TileId>,
    ) -> Result<Self, TileMapError> {
        let len = checked_len(width, height)?;
        if tiles.len() != len {
            return Err(TileMapError::new(format!(
                "expected {} tiles for a {}x{} layer, got {}",
                len,
                width,
                height,
                tiles.len()
            )));
        }
        Ok(Self {
            name: name.into(),
            visible: true,
            width,
            height,
            tiles,
        })
    }

    /// Parses comma-separated tile ids, one map row per line (the format
    /// Tiled exports as "CSV"). Blank lines and trailing commas are ignored;
    /// all rows must have the same length.
    pub fn from_csv(name: impl Into<String>, csv: &str) -> Result<Self, TileMapError> {
        let mut rows: Vec<(usize, Vec<TileId>)> = Vec::new();

        for (index, line) in csv.lines().enumerate() {
            let line_no = index + 1;
            let line = line.trim();
            if line.is_empty() {
                continue;
            }
            let mut row = Vec::new();
            for (col, cell) in line.split(',').enumerate() {
                let cell = cell.trim();
                if cell.is_empty() {
                    continue; // trailing comma
                }
                let id: TileId = cell.parse().map_err(|_| {
                    TileMapError::new(format!(
                        "line {}, column {}: {:?} is not a tile id (0-65535)",
                        line_no,
                        col + 1,
                        cell
                    ))
                })?;
                row.push(id);
            }
            if !row.is_empty() {
                rows.push((line_no, row));
            }
        }

        Self::from_rows(name, rows)
    }

    /// Builds a layer from text rows, mapping each character to a tile id
    /// with `legend` (e.g. `'#'` -> 1, `'.'` -> 0). All rows must have the
    /// same number of characters.
    pub fn from_ascii(
        name: impl Into<String>,
        rows: &[&str],
        legend: impl Fn(char) -> TileId,
    ) -> Result<Self, TileMapError> {
        let rows = rows
            .iter()
            .enumerate()
            .map(|(i, row)| (i + 1, row.chars().map(&legend).collect::<Vec<_>>()))
            .collect();
        Self::from_rows(name, rows)
    }

    fn from_rows(
        name: impl Into<String>,
        rows: Vec<(usize, Vec<TileId>)>,
    ) -> Result<Self, TileMapError> {
        let Some((_, first)) = rows.first() else {
            return Err(TileMapError::new("no tiles found"));
        };
        let width = first.len();
        if width == 0 {
            return Err(TileMapError::new("rows are empty"));
        }

        let mut tiles = Vec::with_capacity(width * rows.len());
        for (line_no, row) in &rows {
            if row.len() != width {
                return Err(TileMapError::new(format!(
                    "line {}: row has {} tiles but the first row has {}",
                    line_no,
                    row.len(),
                    width
                )));
            }
            tiles.extend_from_slice(row);
        }

        let height = rows.len();
        if width > u32::MAX as usize || height > u32::MAX as usize {
            return Err(TileMapError::new("layer is too large"));
        }
        Self::from_vec(name, width as u32, height as u32, tiles)
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return None;
        }
        Some(y as usize * self.width as usize + x as usize)
    }

    /// The tile at (`x`, `y`); empty (`0`) outside the layer.
    pub fn get(&self, x: i32, y: i32) -> TileId {
        self.index(x, y).map_or(EMPTY, |i| self.tiles[i])
    }

    /// Sets a tile. Returns `false` (and changes nothing) if outside the layer.
    pub fn set(&mut self, x: i32, y: i32, id: TileId) -> bool {
        match self.index(x, y) {
            Some(i) => {
                self.tiles[i] = id;
                true
            }
            None => false,
        }
    }

    /// Sets every tile to `id`.
    pub fn fill(&mut self, id: TileId) {
        self.tiles.fill(id);
    }

    /// Row-major view of all tiles.
    pub fn tiles(&self) -> &[TileId] {
        &self.tiles
    }
}

fn checked_len(width: u32, height: u32) -> Result<usize, TileMapError> {
    let len = (width as usize)
        .checked_mul(height as usize)
        .filter(|&n| n <= MAX_TILES)
        .ok_or_else(|| {
            TileMapError::new(format!(
                "a {}x{} layer exceeds the {} tile limit",
                width, height, MAX_TILES
            ))
        })?;
    if len == 0 {
        return Err(TileMapError::new("layer must be at least 1x1"));
    }
    Ok(len)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_new_get_set() {
        let mut l = TileLayer::new("ground", 3, 2).unwrap();
        assert_eq!((l.width(), l.height()), (3, 2));
        assert_eq!(l.get(1, 1), EMPTY);
        assert!(l.set(1, 1, 7));
        assert_eq!(l.get(1, 1), 7);
        assert_eq!(l.tiles(), &[0, 0, 0, 0, 7, 0]);
        l.fill(2);
        assert!(l.tiles().iter().all(|&t| t == 2));
    }

    #[test]
    fn test_out_of_bounds_is_safe() {
        let mut l = TileLayer::new("l", 2, 2).unwrap();
        for (x, y) in [(-1, 0), (0, -1), (2, 0), (0, 2), (i32::MIN, i32::MAX), (i32::MAX, i32::MIN)] {
            assert_eq!(l.get(x, y), EMPTY);
            assert!(!l.set(x, y, 5));
        }
        assert!(l.tiles().iter().all(|&t| t == EMPTY));
    }

    #[test]
    fn test_invalid_sizes_are_errors() {
        assert!(TileLayer::new("l", 0, 5).is_err());
        assert!(TileLayer::new("l", 5, 0).is_err());
        assert!(TileLayer::new("l", u32::MAX, u32::MAX).is_err());
        assert!(TileLayer::from_vec("l", 2, 2, vec![0; 3]).is_err());
    }

    #[test]
    fn test_from_csv() {
        let csv = "1,2,3,\n4,5,6,\n\n7,8,9\n";
        let l = TileLayer::from_csv("csv", csv).unwrap();
        assert_eq!((l.width(), l.height()), (3, 3));
        assert_eq!(l.get(0, 0), 1);
        assert_eq!(l.get(2, 1), 6);
        assert_eq!(l.get(2, 2), 9);

        let spaced = TileLayer::from_csv("csv", " 1 , 0 \r\n 0 , 2 \r\n").unwrap();
        assert_eq!(spaced.tiles(), &[1, 0, 0, 2]);
    }

    #[test]
    fn test_from_csv_errors_name_the_line() {
        let err = TileLayer::from_csv("c", "1,2,3\n4,x,6").unwrap_err();
        assert!(err.0.contains("line 2") && err.0.contains("column 2"), "{}", err);

        let err = TileLayer::from_csv("c", "1,2,3\n4,5").unwrap_err();
        assert!(err.0.contains("line 2"), "{}", err);

        assert!(TileLayer::from_csv("c", "70000").is_err()); // > u16
        assert!(TileLayer::from_csv("c", "-1").is_err());
        assert!(TileLayer::from_csv("c", "").is_err());
        assert!(TileLayer::from_csv("c", "\n\n,,\n").is_err());
    }

    #[test]
    fn test_from_ascii() {
        let l = TileLayer::from_ascii("a", &["#.#", ".#."], |c| if c == '#' { 1 } else { 0 }).unwrap();
        assert_eq!((l.width(), l.height()), (3, 2));
        assert_eq!(l.tiles(), &[1, 0, 1, 0, 1, 0]);

        assert!(TileLayer::from_ascii("a", &["##", "#"], |_| 1).is_err());
        assert!(TileLayer::from_ascii("a", &[], |_| 1).is_err());
        assert!(TileLayer::from_ascii("a", &[""], |_| 1).is_err());
    }
}

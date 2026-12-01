use crate::error::TiledError;
use crate::json::{self, Value};
use crate::properties::Properties;

/// Largest map accepted, in tiles per side, and in total.
pub const MAX_SIDE: u32 = 4096;
pub const MAX_TILES: usize = 16 * 1024 * 1024;

/// Flip/rotate flag bits Tiled stores in the top of a tile id.
const FLAG_MASK: u32 = 0xF000_0000;

/// A tile layer, with ids already converted to the engine's numbering:
/// `0` is empty and `1..` index the tileset left-to-right, top-to-bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct TileLayerData {
    pub name: String,
    pub visible: bool,
    /// Row-major, `map.width * map.height` ids.
    pub tiles: Vec<u16>,
    pub properties: Properties,
}

/// One shape placed in an object layer: a point, a rectangle or a tile object.
/// Coordinates are in map pixels (not tiles), with +y down.
#[derive(Debug, Clone, PartialEq)]
pub struct MapObject {
    pub id: u32,
    pub name: String,
    /// The object's "Class" (older Tiled versions call it "Type"). Empty if unset.
    pub kind: String,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// A point object has no size.
    pub point: bool,
    /// Set for tile objects (an image placed as an object). Their `y` is the bottom edge.
    pub gid: Option<u32>,
    pub visible: bool,
    pub properties: Properties,
}

impl MapObject {
    /// The object's box as `[left, top, width, height]` in pixels.
    pub fn rect(&self) -> [f64; 4] {
        let top = if self.gid.is_some() { self.y - self.height } else { self.y };
        [self.x, top, self.width, self.height]
    }

    /// Where the object "stands": the point itself for points, otherwise the
    /// middle of the bottom edge. Good for spawns and anything with feet.
    pub fn anchor(&self) -> (f64, f64) {
        if self.point {
            (self.x, self.y)
        } else {
            let [left, top, w, h] = self.rect();
            (left + w / 2.0, top + h)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjectLayer {
    pub name: String,
    pub visible: bool,
    pub objects: Vec<MapObject>,
    pub properties: Properties,
}

/// The embedded tileset of a map.
#[derive(Debug, Clone, PartialEq)]
pub struct TilesetInfo {
    pub first_gid: u32,
    pub name: String,
    /// Image path as written in the file, relative to the map file.
    pub image: Option<String>,
    pub tile_width: u32,
    pub tile_height: u32,
    pub columns: u32,
    pub tile_count: u32,
    /// Engine tile ids of tiles marked with a boolean property `solid = true`.
    pub solid_ids: Vec<u16>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TiledMap {
    /// Size in tiles.
    pub width: u32,
    pub height: u32,
    /// Size of one tile in pixels.
    pub tile_width: u32,
    pub tile_height: u32,
    pub tile_layers: Vec<TileLayerData>,
    pub object_layers: Vec<ObjectLayer>,
    pub tileset: Option<TilesetInfo>,
    pub properties: Properties,
}

fn invalid(msg: impl Into<String>) -> TiledError {
    TiledError::Invalid(msg.into())
}

fn field_u32(v: &Value, key: &str, owner: &str) -> Result<u32, TiledError> {
    v.get(key)
        .ok_or_else(|| invalid(format!("{owner} is missing '{key}'")))?
        .as_u32()
        .ok_or_else(|| invalid(format!("{owner} '{key}' must be a whole, non-negative number")))
}

fn field_str(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn field_f64(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn field_visible(v: &Value) -> bool {
    v.get("visible").and_then(Value::as_bool).unwrap_or(true)
}

impl TiledMap {
    /// Reads a map from the text of a Tiled JSON file.
    pub fn from_json_str(text: &str) -> Result<TiledMap, TiledError> {
        let root = json::parse(text)?;
        if root.get("infinite").and_then(Value::as_bool) == Some(true) {
            return Err(TiledError::Unsupported("infinite maps (turn off 'Infinite' in the map properties)".into()));
        }
        if let Some(o) = root.get("orientation").and_then(Value::as_str) {
            if o != "orthogonal" {
                return Err(TiledError::Unsupported(format!("'{o}' maps (only orthogonal)")));
            }
        }

        let width = field_u32(&root, "width", "map")?;
        let height = field_u32(&root, "height", "map")?;
        let tile_width = field_u32(&root, "tilewidth", "map")?;
        let tile_height = field_u32(&root, "tileheight", "map")?;
        if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
            return Err(invalid(format!("map size {width}x{height} must be 1..={MAX_SIDE} tiles per side")));
        }
        if width as usize * height as usize > MAX_TILES {
            return Err(invalid("map has too many tiles"));
        }
        if tile_width == 0 || tile_height == 0 {
            return Err(invalid("tile size must be positive"));
        }

        let tileset = match root.get("tilesets").and_then(Value::as_array) {
            None | Some([]) => None,
            Some([one]) => Some(parse_tileset(one)?),
            Some(_) => return Err(TiledError::Unsupported("more than one tileset".into())),
        };

        let mut tile_layers = Vec::new();
        let mut object_layers = Vec::new();
        let layers = root
            .get("layers")
            .and_then(Value::as_array)
            .ok_or_else(|| invalid("map is missing 'layers'"))?;
        for layer in layers {
            match layer.get("type").and_then(Value::as_str) {
                Some("tilelayer") => {
                    tile_layers.push(parse_tile_layer(layer, width, height, tileset.as_ref())?)
                }
                Some("objectgroup") => object_layers.push(parse_object_layer(layer)?),
                // Image and group layers carry nothing this reader uses.
                Some(_) => {}
                None => return Err(invalid("a layer has no 'type'")),
            }
        }

        Ok(TiledMap {
            width,
            height,
            tile_width,
            tile_height,
            tile_layers,
            object_layers,
            tileset,
            properties: Properties::from_json(&root)?,
        })
    }

    /// Every object in every object layer, in file order.
    pub fn objects(&self) -> impl Iterator<Item = &MapObject> {
        self.object_layers.iter().flat_map(|l| l.objects.iter())
    }

    /// Engine ids of the tiles marked `solid` in the map's tileset (empty if
    /// there is no tileset). Pass to `Tileset::with_solid`.
    pub fn solid_tile_ids(&self) -> Vec<u16> {
        self.tileset.as_ref().map(|t| t.solid_ids.clone()).unwrap_or_default()
    }

    /// The tile layer called `name`, if any.
    pub fn tile_layer(&self, name: &str) -> Option<&TileLayerData> {
        self.tile_layers.iter().find(|l| l.name == name)
    }
}

fn parse_tileset(ts: &Value) -> Result<TilesetInfo, TiledError> {
    if ts.get("source").is_some() {
        return Err(TiledError::Unsupported(
            "external tilesets (.tsx); embed the tileset in the map in Tiled".into(),
        ));
    }
    let first_gid = field_u32(ts, "firstgid", "tileset")?;
    if first_gid == 0 {
        return Err(invalid("tileset 'firstgid' must be at least 1"));
    }
    let tile_count = ts.get("tilecount").and_then(Value::as_u32).unwrap_or(0);

    let mut solid_ids = Vec::new();
    if let Some(tiles) = ts.get("tiles").and_then(Value::as_array) {
        for tile in tiles {
            let local = field_u32(tile, "id", "tile")?;
            if Properties::from_json(tile)?.get_bool("solid") == Some(true) {
                let id = local
                    .checked_add(1)
                    .and_then(|n| u16::try_from(n).ok())
                    .ok_or_else(|| invalid(format!("tile id {local} is too large")))?;
                solid_ids.push(id);
            }
        }
    }

    Ok(TilesetInfo {
        first_gid,
        name: field_str(ts, "name"),
        image: ts.get("image").and_then(Value::as_str).map(str::to_string),
        tile_width: ts.get("tilewidth").and_then(Value::as_u32).unwrap_or(0),
        tile_height: ts.get("tileheight").and_then(Value::as_u32).unwrap_or(0),
        columns: ts.get("columns").and_then(Value::as_u32).unwrap_or(0),
        tile_count,
        solid_ids,
    })
}

fn parse_tile_layer(
    layer: &Value,
    map_w: u32,
    map_h: u32,
    tileset: Option<&TilesetInfo>,
) -> Result<TileLayerData, TiledError> {
    let name = field_str(layer, "name");
    if layer.get("chunks").is_some() {
        return Err(TiledError::Unsupported("infinite (chunked) layers".into()));
    }
    let data = match layer.get("data") {
        Some(Value::Array(a)) => a,
        Some(Value::String(_)) => {
            return Err(TiledError::Unsupported(format!(
                "layer '{name}' uses base64/compressed data; set 'Tile Layer Format' to CSV"
            )))
        }
        _ => return Err(invalid(format!("tile layer '{name}' has no 'data' array"))),
    };
    // Layers are always full-size in finite maps; check rather than trust.
    let (w, h) = (
        layer.get("width").and_then(Value::as_u32).unwrap_or(map_w),
        layer.get("height").and_then(Value::as_u32).unwrap_or(map_h),
    );
    if (w, h) != (map_w, map_h) || data.len() != map_w as usize * map_h as usize {
        return Err(invalid(format!(
            "tile layer '{name}' has {} tiles but the map is {map_w}x{map_h}",
            data.len()
        )));
    }

    let mut tiles = Vec::with_capacity(data.len());
    for (i, cell) in data.iter().enumerate() {
        let raw = cell
            .as_u32()
            .ok_or_else(|| invalid(format!("tile layer '{name}': entry {i} is not a tile id")))?;
        let gid = raw & !FLAG_MASK;
        if gid == 0 {
            tiles.push(0);
            continue;
        }
        let ts = tileset
            .ok_or_else(|| invalid(format!("tile layer '{name}' uses tiles but the map has no tileset")))?;
        let id = gid
            .checked_sub(ts.first_gid)
            .map(|n| n + 1)
            .filter(|&id| ts.tile_count == 0 || id <= ts.tile_count)
            .and_then(|id| u16::try_from(id).ok())
            .ok_or_else(|| {
                invalid(format!("tile layer '{name}': tile id {gid} is not in the map's tileset"))
            })?;
        tiles.push(id);
    }

    Ok(TileLayerData {
        name,
        visible: field_visible(layer),
        tiles,
        properties: Properties::from_json(layer)?,
    })
}

fn parse_object_layer(layer: &Value) -> Result<ObjectLayer, TiledError> {
    let name = field_str(layer, "name");
    let mut objects = Vec::new();
    for obj in layer.get("objects").and_then(Value::as_array).unwrap_or(&[]) {
        let class = field_str(obj, "class");
        let kind = if class.is_empty() { field_str(obj, "type") } else { class };
        objects.push(MapObject {
            id: obj.get("id").and_then(Value::as_u32).unwrap_or(0),
            name: field_str(obj, "name"),
            kind,
            x: field_f64(obj, "x"),
            y: field_f64(obj, "y"),
            width: field_f64(obj, "width"),
            height: field_f64(obj, "height"),
            point: obj.get("point").and_then(Value::as_bool).unwrap_or(false),
            gid: obj.get("gid").and_then(Value::as_u32).map(|g| g & !FLAG_MASK),
            visible: field_visible(obj),
            properties: Properties::from_json(obj)?,
        });
    }
    Ok(ObjectLayer { name, visible: field_visible(layer), objects, properties: Properties::from_json(layer)? })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3x2 map with a ground layer and an object layer.
    const MAP: &str = r#"{
      "type":"map","orientation":"orthogonal","infinite":false,
      "width":3,"height":2,"tilewidth":16,"tileheight":16,
      "properties":[{"name":"title","type":"string","value":"Test"}],
      "tilesets":[{"firstgid":1,"name":"terrain","image":"tiles.png","tilewidth":16,"tileheight":16,
        "columns":4,"tilecount":4,
        "tiles":[{"id":2,"properties":[{"name":"solid","type":"bool","value":true}]},
                 {"id":3,"properties":[{"name":"solid","type":"bool","value":false}]}]}],
      "layers":[
        {"type":"tilelayer","name":"ground","width":3,"height":2,"data":[1,2,0, 3,4,2147483649]},
        {"type":"imagelayer","name":"sky"},
        {"type":"objectgroup","name":"objects","visible":false,"objects":[
          {"id":1,"name":"start","type":"spawn","x":24,"y":40,"point":true},
          {"id":2,"name":"door","class":"warp","x":16,"y":0,"width":16,"height":16,
           "properties":[{"name":"map","type":"string","value":"cabin"},{"name":"n","type":"int","value":3}]},
          {"id":3,"gid":2,"x":32,"y":32,"width":16,"height":32}
        ]}
      ]}"#;

    #[test]
    fn reads_map_size_layers_and_properties() {
        let m = TiledMap::from_json_str(MAP).unwrap();
        assert_eq!((m.width, m.height, m.tile_width, m.tile_height), (3, 2, 16, 16));
        assert_eq!(m.properties.get_str("title"), Some("Test"));
        assert_eq!(m.tile_layers.len(), 1, "the image layer is skipped");
        assert_eq!(m.object_layers.len(), 1);
        assert!(!m.object_layers[0].visible);
    }

    #[test]
    fn tile_ids_are_engine_ids_and_flip_flags_are_stripped() {
        let m = TiledMap::from_json_str(MAP).unwrap();
        // 2147483649 = 0x80000001: gid 1 with the horizontal-flip flag.
        assert_eq!(m.tile_layer("ground").unwrap().tiles, vec![1, 2, 0, 3, 4, 1]);
    }

    #[test]
    fn firstgid_other_than_one_is_translated() {
        let text = MAP.replace(r#""firstgid":1"#, r#""firstgid":5"#)
            .replace("[1,2,0, 3,4,2147483649]", "[5,6,0, 7,8,5]");
        let m = TiledMap::from_json_str(&text).unwrap();
        assert_eq!(m.tile_layer("ground").unwrap().tiles, vec![1, 2, 0, 3, 4, 1]);
    }

    #[test]
    fn solid_tiles_come_from_the_solid_property() {
        let m = TiledMap::from_json_str(MAP).unwrap();
        let ts = m.tileset.clone().unwrap();
        assert_eq!(m.solid_tile_ids(), vec![3]);
        assert_eq!(ts.solid_ids, vec![3], "local id 2 is engine id 3; id 3 is marked not solid");
        assert_eq!(ts.image.as_deref(), Some("tiles.png"));
        assert_eq!((ts.columns, ts.tile_count), (4, 4));
    }

    #[test]
    fn objects_have_kinds_properties_and_anchors() {
        let m = TiledMap::from_json_str(MAP).unwrap();
        let objs: Vec<_> = m.objects().collect();
        assert_eq!(objs.len(), 3);

        assert_eq!((objs[0].name.as_str(), objs[0].kind.as_str()), ("start", "spawn"));
        assert_eq!(objs[0].anchor(), (24.0, 40.0));

        assert_eq!(objs[1].kind, "warp", "'class' is read like 'type'");
        assert_eq!(objs[1].properties.get_str("map"), Some("cabin"));
        assert_eq!(objs[1].properties.get_f64("n"), Some(3.0));
        assert_eq!(objs[1].anchor(), (24.0, 16.0), "bottom-centre of the box");

        // Tile objects are positioned by their bottom-left corner.
        assert_eq!(objs[2].rect(), [32.0, 0.0, 16.0, 32.0]);
        assert_eq!(objs[2].anchor(), (40.0, 32.0));
    }

    #[test]
    fn old_style_object_properties_are_accepted() {
        let text = MAP.replace(
            r#""properties":[{"name":"title","type":"string","value":"Test"}]"#,
            r#""properties":{"title":"Old","level":2,"hard":true,"speed":1.5}"#,
        );
        let m = TiledMap::from_json_str(&text).unwrap();
        assert_eq!(m.properties.get_str("title"), Some("Old"));
        assert_eq!(m.properties.get_f64("level"), Some(2.0));
        assert_eq!(m.properties.get_bool("hard"), Some(true));
        assert_eq!(m.properties.get_f64("speed"), Some(1.5));
    }

    fn unsupported(text: &str) -> bool {
        matches!(TiledMap::from_json_str(text), Err(TiledError::Unsupported(_)))
    }

    fn invalid_map(text: &str) -> bool {
        matches!(TiledMap::from_json_str(text), Err(TiledError::Invalid(_)))
    }

    #[test]
    fn unsupported_features_are_reported() {
        assert!(unsupported(&MAP.replace(r#""infinite":false"#, r#""infinite":true"#)));
        assert!(unsupported(&MAP.replace("orthogonal", "isometric")));
        assert!(unsupported(&MAP.replace("[1,2,0, 3,4,2147483649]", r#""eJztwQEBAAAAgJD+r+..""#)));
        assert!(unsupported(&MAP.replace(r#""image":"tiles.png","#, r#""source":"t.tsx","#)));
        let two = MAP.replace(r#""tilesets":["#, r#""tilesets":[{"firstgid":9,"name":"b"},"#);
        assert!(unsupported(&two));
    }

    #[test]
    fn invalid_maps_are_rejected() {
        assert!(invalid_map(&MAP.replace("[1,2,0, 3,4,2147483649]", "[1,2,0]")), "wrong tile count");
        assert!(invalid_map(&MAP.replace("[1,2,0, 3,4,2147483649]", "[1,2,0,3,4,-1]")), "negative id");
        assert!(invalid_map(&MAP.replace("[1,2,0, 3,4,2147483649]", "[1,2,0,3,4,99]")), "id outside tileset");
        assert!(invalid_map(&MAP.replace(r#""width":3,"height":2,"tilewidth""#, r#""width":0,"height":2,"tilewidth""#)));
        assert!(invalid_map(&MAP.replace(r#""tilewidth":16,"tileheight":16,
      "properties""#, r#""tilewidth":0,"tileheight":16,
      "properties""#)));
        assert!(invalid_map(r#"{"width":1,"height":1,"tilewidth":16,"tileheight":16}"#), "no layers");
        assert!(matches!(TiledMap::from_json_str("{"), Err(TiledError::Json { .. })));
    }

    #[test]
    fn a_map_without_tiles_needs_no_tileset() {
        let text = r#"{"width":1,"height":1,"tilewidth":8,"tileheight":8,
            "layers":[{"type":"tilelayer","name":"empty","data":[0]}]}"#;
        let m = TiledMap::from_json_str(text).unwrap();
        assert!(m.tileset.is_none());
        let with_tile = text.replace("[0]", "[1]");
        assert!(invalid_map(&with_tile));
    }

    #[test]
    fn huge_maps_are_refused() {
        let text = r#"{"width":4097,"height":1,"tilewidth":8,"tileheight":8,"layers":[]}"#;
        assert!(invalid_map(text));
    }
}

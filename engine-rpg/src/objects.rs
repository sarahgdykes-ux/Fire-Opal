use std::fmt;

use engine_core::{Rect, Vec2};
use engine_tiled::{MapObject, Properties, TiledMap};

/// A named place the player can appear: `anchor` is where their feet go.
#[derive(Debug, Clone, PartialEq)]
pub struct Spawn {
    pub name: String,
    pub pos: Vec2,
}

/// A trigger area that sends the player to another map.
#[derive(Debug, Clone, PartialEq)]
pub struct Warp {
    pub rect: Rect,
    /// Name of the map to load (the game decides what the names mean).
    pub map: String,
    /// Name of the spawn point in that map to appear at.
    pub spawn: String,
}

/// Any other object (trees, chests, NPC markers, ...), identified by its kind.
#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub kind: String,
    pub name: String,
    /// Where it stands (see `MapObject::anchor`).
    pub pos: Vec2,
    /// The box it covers, for objects drawn as boxes in Tiled (a point has no size).
    pub rect: Rect,
    /// The object's custom properties from Tiled (e.g. an NPC's `text`).
    pub properties: Properties,
}

/// The gameplay objects of one map, in world units.
///
/// Tiled objects are sorted by their Class:
/// - `spawn`: a point (or box) named for where the player can arrive.
/// - `warp`: a box with string property `map` and optional `spawn`
///   (default `"start"`).
/// - anything else becomes a [`Prop`].
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MapObjects {
    pub spawns: Vec<Spawn>,
    pub warps: Vec<Warp>,
    pub props: Vec<Prop>,
}

/// A map's objects are inconsistent (the message names the object).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectError(pub String);

impl fmt::Display for ObjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "map object error: {}", self.0)
    }
}

impl std::error::Error for ObjectError {}

fn label(o: &MapObject) -> String {
    if o.name.is_empty() {
        format!("object #{}", o.id)
    } else {
        format!("'{}' (object #{})", o.name, o.id)
    }
}

impl MapObjects {
    /// Sorts a map's objects into spawns, warps and props. `scale` converts
    /// Tiled pixels to world units (e.g. 2.0 if 16px art is drawn at 2x).
    /// Invisible objects are ignored, so they can be used for editor notes.
    pub fn from_tiled(map: &TiledMap, scale: f32) -> Result<Self, ObjectError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err(ObjectError(format!("scale must be positive, got {scale}")));
        }
        let s = scale as f64;
        let mut out = MapObjects::default();

        for layer in map.object_layers.iter().filter(|l| l.visible) {
            for o in layer.objects.iter().filter(|o| o.visible) {
                let (ax, ay) = o.anchor();
                let pos = Vec2::new((ax * s) as f32, (ay * s) as f32);
                match o.kind.as_str() {
                    "spawn" => {
                        if o.name.is_empty() {
                            return Err(ObjectError(format!("{} is a spawn but has no name", label(o))));
                        }
                        if out.spawn(&o.name).is_some() {
                            return Err(ObjectError(format!("two spawns are named '{}'", o.name)));
                        }
                        out.spawns.push(Spawn { name: o.name.clone(), pos });
                    }
                    "warp" => {
                        let [left, top, w, h] = o.rect();
                        if o.point || w <= 0.0 || h <= 0.0 {
                            return Err(ObjectError(format!("{} is a warp and needs a box, not a point", label(o))));
                        }
                        let map_name = o.properties.get_str("map").filter(|m| !m.is_empty()).ok_or_else(|| {
                            ObjectError(format!("{} is a warp without a 'map' property", label(o)))
                        })?;
                        let min = Vec2::new((left * s) as f32, (top * s) as f32);
                        let size = Vec2::new((w * s) as f32, (h * s) as f32);
                        out.warps.push(Warp {
                            rect: Rect::from_min_size(min, size),
                            map: map_name.to_string(),
                            spawn: o.properties.get_str("spawn").unwrap_or("start").to_string(),
                        });
                    }
                    kind => out.props.push(Prop {
                        kind: kind.to_string(),
                        name: o.name.clone(),
                        pos,
                        rect: {
                            let [left, top, w, h] = o.rect();
                            Rect::from_min_size(
                                Vec2::new((left * s) as f32, (top * s) as f32),
                                Vec2::new((w * s) as f32, (h * s) as f32),
                            )
                        },
                        properties: o.properties.clone(),
                    }),
                }
            }
        }
        Ok(out)
    }

    /// Where the spawn called `name` is, if the map has one.
    pub fn spawn(&self, name: &str) -> Option<Vec2> {
        self.spawns.iter().find(|s| s.name == name).map(|s| s.pos)
    }

    /// The warp `rect` is touching, if any (the first one in file order).
    pub fn warp_at(&self, rect: Rect) -> Option<&Warp> {
        self.warps.iter().find(|w| w.rect.intersects(rect))
    }

    /// Props of one kind, in file order.
    pub fn props_of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = &'a Prop> + 'a {
        self.props.iter().filter(move |p| p.kind == kind)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map_with(objects: &str) -> TiledMap {
        let text = format!(
            r#"{{"width":4,"height":4,"tilewidth":16,"tileheight":16,
            "layers":[{{"type":"objectgroup","name":"o","objects":[{objects}]}}]}}"#
        );
        TiledMap::from_json_str(&text).unwrap()
    }

    const SPAWN: &str = r#"{"id":1,"name":"start","type":"spawn","x":8,"y":24,"point":true}"#;
    const WARP: &str = r#"{"id":2,"name":"door","type":"warp","x":16,"y":0,"width":16,"height":16,
        "properties":[{"name":"map","type":"string","value":"cabin"},
                      {"name":"spawn","type":"string","value":"inside"}]}"#;
    const TREE: &str = r#"{"id":3,"type":"tree","x":40,"y":48,"point":true}"#;

    #[test]
    fn sorts_objects_and_scales_to_world_units() {
        let m = map_with(&format!("{SPAWN},{WARP},{TREE}"));
        let o = MapObjects::from_tiled(&m, 2.0).unwrap();
        assert_eq!(o.spawn("start"), Some(Vec2::new(16.0, 48.0)));
        assert_eq!(o.spawn("nope"), None);
        assert_eq!(o.warps.len(), 1);
        assert_eq!(o.warps[0].rect, Rect::from_min_size(Vec2::new(32.0, 0.0), Vec2::new(32.0, 32.0)));
        assert_eq!((o.warps[0].map.as_str(), o.warps[0].spawn.as_str()), ("cabin", "inside"));
        let trees: Vec<_> = o.props_of("tree").collect();
        assert_eq!(trees.len(), 1);
        assert_eq!(trees[0].pos, Vec2::new(80.0, 96.0));
        assert_eq!(o.props_of("chest").count(), 0);
    }

    #[test]
    fn props_keep_their_properties() {
        let npc = r#"{"id":7,"name":"Elder","type":"npc","x":8,"y":16,"point":true,
            "properties":[{"name":"text","type":"string","value":"Hello"}]}"#;
        let o = MapObjects::from_tiled(&map_with(npc), 2.0).unwrap();
        let elder = o.props_of("npc").next().unwrap();
        assert_eq!(elder.name, "Elder");
        assert_eq!(elder.properties.get_str("text"), Some("Hello"));
        assert_eq!(elder.pos, Vec2::new(16.0, 32.0));
    }

    #[test]
    fn warp_spawn_defaults_to_start() {
        let w = WARP.replace(
            r#",
                      {"name":"spawn","type":"string","value":"inside"}"#,
            "",
        );
        let o = MapObjects::from_tiled(&map_with(&w), 1.0).unwrap();
        assert_eq!(o.warps[0].spawn, "start");
    }

    #[test]
    fn warp_at_finds_touching_triggers_only() {
        let o = MapObjects::from_tiled(&map_with(WARP), 1.0).unwrap();
        let inside = Rect::from_center(Vec2::new(24.0, 8.0), Vec2::new(4.0, 4.0));
        let outside = Rect::from_center(Vec2::new(24.0, 40.0), Vec2::new(4.0, 4.0));
        assert_eq!(o.warp_at(inside).map(|w| w.map.as_str()), Some("cabin"));
        assert!(o.warp_at(outside).is_none());
    }

    #[test]
    fn invisible_objects_and_layers_are_ignored() {
        let hidden = r#"{"id":9,"name":"x","type":"spawn","x":0,"y":0,"point":true,"visible":false}"#;
        let o = MapObjects::from_tiled(&map_with(hidden), 1.0).unwrap();
        assert!(o.spawns.is_empty());
        let text = r#"{"width":1,"height":1,"tilewidth":16,"tileheight":16,
            "layers":[{"type":"objectgroup","name":"notes","visible":false,"objects":[
            {"id":1,"name":"a","type":"spawn","x":0,"y":0,"point":true}]}]}"#;
        let o = MapObjects::from_tiled(&TiledMap::from_json_str(text).unwrap(), 1.0).unwrap();
        assert!(o.spawns.is_empty());
    }

    #[test]
    fn bad_objects_are_named_in_the_error() {
        let err = |objs: &str| MapObjects::from_tiled(&map_with(objs), 1.0).unwrap_err().0;
        assert!(err(&format!("{SPAWN},{SPAWN}")).contains("'start'"), "duplicate spawn");
        assert!(err(r#"{"id":4,"type":"spawn","x":0,"y":0,"point":true}"#).contains("#4"), "unnamed spawn");
        assert!(err(r#"{"id":5,"name":"d","type":"warp","x":0,"y":0,"width":16,"height":16}"#).contains("'map'"));
        assert!(err(r#"{"id":6,"name":"d","type":"warp","x":0,"y":0,"point":true,
            "properties":[{"name":"map","type":"string","value":"m"}]}"#).contains("box"));
        assert!(MapObjects::from_tiled(&map_with(SPAWN), 0.0).is_err());
        assert!(MapObjects::from_tiled(&map_with(SPAWN), f32::NAN).is_err());
    }
}

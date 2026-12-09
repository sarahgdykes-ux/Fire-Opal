//! Maps: loading an area from its Tiled file, what is standing in it, and the player's dealings with it.

use super::*;

/// A character standing in a map that the player can talk to.
pub(crate) struct Npc {
    pub(crate) name: String,
    pub(crate) feet: Vec2,
    pub(crate) rect: Rect, // blocks movement and is what "talk" reaches
    pub(crate) sprite: Sprite,
    pub(crate) script: Script,
    pub(crate) shop: Option<String>, // opens this shop when the conversation ends
    pub(crate) quests: Vec<String>,  // quests this person gives, in the order they offer them
}

/// Things every area needs that are loaded once.
pub(crate) struct Assets {
    pub(crate) tree_texture: Arc<Texture>,
    pub(crate) npc_sheet: SpriteSheet,
    pub(crate) item_sheet: SpriteSheet,
    pub(crate) enemy_textures: Vec<(&'static str, Arc<Texture>)>,
    pub(crate) db: ItemDb,
    pub(crate) quests: QuestDb,
    pub(crate) recipes: engine_rpg::RecipeDb,
}

impl Assets {
    pub(crate) fn load() -> Self {
        Self::try_load().unwrap_or_else(|e| panic!("{e}"))
    }

    /// Like [`load`](Self::load), but says what is wrong with a data file
    /// instead of stopping the game.
    pub(crate) fn try_load() -> Result<Self, String> {
        let db = items::try_item_db()?;
        let quests = quests::try_quest_db(&db, &creatures::try_species_db(&db)?)?;
        Ok(Self {
            tree_texture: Arc::new(make_tree_texture()),
            npc_sheet: make_character_sheet(NPC_SHIRT),
            item_sheet: items::make_item_sheet(),
            enemy_textures: enemies::all().iter().map(|k| (k.id, Arc::new(enemies::make_texture(k)))).collect(),
            recipes: recipes::try_recipe_db(&db)?,
            db,
            quests,
        })
    }

    pub(crate) fn enemy_texture(&self, id: &str) -> Option<Arc<Texture>> {
        self.enemy_textures.iter().find(|(i, _)| *i == id).map(|(_, t)| t.clone())
    }
}

/// An enemy (or group of them) standing in a map. Touching it starts a battle.
pub(crate) struct Foe {
    pub(crate) key: String, // "map/name": what a save file remembers as defeated
    pub(crate) kinds: Vec<&'static EnemyKind>,
    pub(crate) rect: Rect,
    pub(crate) sprite: Sprite,
}

/// An item lying on the ground. Walking over it picks it up.
pub(crate) struct Pickup {
    pub(crate) key: String, // "map/name": what a save file remembers as collected
    pub(crate) item: String,
    pub(crate) qty: u32,
    pub(crate) forage: bool, // foraged: gives Foraging experience and may give extra
    pub(crate) rect: Rect,
    pub(crate) sprite: Sprite,
}

/// A locked door: solid until the player unlocks it with `item`, which it uses up.
pub(crate) struct Door {
    pub(crate) key: String, // "map/name": what a save file remembers as opened
    pub(crate) item: String,
    pub(crate) rect: Rect,
}

/// A crafting station (workbench, anvil, ...): solid; press E facing it.
pub(crate) struct Station {
    pub(crate) rect: Rect,
    pub(crate) station: String, // which recipes it offers
}

/// One loaded map: tiles, objects from its Tiled file, and scenery.
pub(crate) struct Area {
    pub(crate) name: String,
    pub(crate) map: TileMap,
    pub(crate) objects: MapObjects,
    pub(crate) trees: Vec<Sprite>,
    pub(crate) trunks: Vec<Rect>, // tree trunks block movement; the foliage does not
    pub(crate) npcs: Vec<Npc>,
    pub(crate) pickups: Vec<Pickup>,
    pub(crate) foes: Vec<Foe>,
    pub(crate) fields: Vec<Rect>, // where the soil can be tilled
    pub(crate) beds: Vec<Rect>,   // solid; stand in front and press E to sleep
    pub(crate) barns: Vec<Rect>,  // solid; stand in front and press E to visit the ranch
    pub(crate) doors: Vec<Door>,  // locked doors still shut; solid, press E with the key
    pub(crate) stairs: Vec<Rect>, // just decoration, drawn over a warp
    pub(crate) chests: Vec<Rect>, // solid; stand in front and press E to use the storage chest
    pub(crate) stations: Vec<Station>, // solid; stand in front and press E to craft
}

/// The conversation for an NPC: a code-defined branching script if its `script`
/// property names one, otherwise its `text` property split into pages.
pub(crate) fn npc_script(name: &str, properties: &Properties) -> Result<Script, String> {
    if let Some(key) = properties.get_str("script") {
        return match key {
            "hermit" => Ok(hermit_script()),
            other => Err(format!("npc '{name}' uses unknown script '{other}'")),
        };
    }
    let text = properties
        .get_str("text")
        .ok_or_else(|| format!("npc '{name}' needs a 'text' or 'script' property"))?;
    Script::from_pages(name, text).map_err(|e| format!("npc '{name}': {e}"))
}

pub(crate) fn hermit_script() -> Script {
    Script::new(vec![
        Node::say("hello", "Hermit", "Hm? A visitor. Care for some advice?")
            .choice("Yes please", Some("advice"))
            .choice("No thanks", Some("bye"))
            .choice("Say that again", Some("hello")),
        Node::say("advice", "Hermit", "Never trust a tree that stands perfectly still. They are up to something.")
            .with_event("tip"),
        Node::say("bye", "Hermit", "Suit yourself. The door is behind you."),
    ])
    .expect("the hermit's script is valid")
}

/// Objects that a save file remembers are named with lowercase letters,
/// digits, '_' or '-' so their "map/name" key is safe to write.
pub(crate) fn check_key_name(map: &str, what: &str, name: &str) -> Result<(), String> {
    let ok = !name.is_empty()
        && name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if ok {
        Ok(())
    } else {
        Err(format!("{map}: {what} is named '{name}'; use lowercase letters, digits, '_' or '-'"))
    }
}

/// `picked` and `defeated` hold the keys of pickups already collected and
/// enemies already beaten, which are left out.
pub(crate) fn load_area(
    name: &str,
    assets: &Assets,
    picked: &HashSet<String>,
    defeated: &HashSet<String>,
    opened: &HashSet<String>,
) -> Result<Area, String> {
    let (_, embedded) = MAPS
        .iter()
        .find(|(n, _)| *n == name)
        .ok_or_else(|| format!("no map called '{name}'"))?;
    let text = source::text(&format!("{name}.json"), embedded)?;
    let tiled = TiledMap::from_json_str(&text).map_err(|e| format!("{name}: {e}"))?;
    let tileset = make_tileset().with_solid(&tiled.solid_tile_ids());
    let map = TileMap::from_tiled(&tiled, tileset, SCALE).map_err(|e| format!("{name}: {e}"))?;
    let objects = MapObjects::from_tiled(&tiled, SCALE).map_err(|e| format!("{name}: {e}"))?;

    let mut trees = Vec::new();
    let mut trunks = Vec::new();
    for tree in objects.props_of("tree") {
        trees.push(
            Sprite::new(assets.tree_texture.clone())
                .with_pivot(Vec2::new(0.5, 1.0)) // bottom-centre: position is the base of the trunk
                .with_scale(Vec2::new(2.0, 2.0))
                .with_position(tree.pos),
        );
        trunks.push(Rect::from_center(Vec2::new(tree.pos.x, tree.pos.y - 8.0), Vec2::new(14.0, 16.0)));
    }

    let mut npcs = Vec::new();
    for prop in objects.props_of("npc") {
        let sprite = assets
            .npc_sheet
            .sprite(0) // standing, facing down
            .expect("frame 0 exists")
            .with_pivot(Vec2::new(0.5, 1.0))
            .with_scale(Vec2::new(2.0, 2.0))
            .with_position(prop.pos);
        let shop = prop.properties.get_str("shop").map(str::to_string);
        if let Some(id) = &shop {
            if shops::shop(&assets.db, id).is_none() {
                return Err(format!("{name}: npc '{}' uses unknown shop '{id}'", prop.name));
            }
        }
        let quests: Vec<String> = prop
            .properties
            .get_str("quests")
            .map(|list| list.split(',').map(|q| q.trim().to_string()).filter(|q| !q.is_empty()).collect())
            .unwrap_or_default();
        for q in &quests {
            if assets.quests.get(q).is_none() {
                return Err(format!("{name}: npc '{}' gives unknown quest '{q}'", prop.name));
            }
        }
        npcs.push(Npc {
            name: prop.name.clone(),
            shop,
            quests,
            feet: prop.pos,
            rect: Rect::from_center(Vec2::new(prop.pos.x, prop.pos.y - 7.0), Vec2::new(20.0, 14.0)),
            sprite,
            script: npc_script(&prop.name, &prop.properties).map_err(|e| format!("{name}: {e}"))?,
        });
    }
    let mut pickups = Vec::new();
    for prop in objects.props_of("pickup") {
        check_key_name(name, "a pickup", &prop.name)?;
        let key = format!("{name}/{}", prop.name);
        if picked.contains(&key) {
            continue;
        }
        let item = prop
            .properties
            .get_str("item")
            .ok_or_else(|| format!("{name}: pickup '{}' needs an 'item' property", prop.name))?;
        let def = assets
            .db
            .get(item)
            .ok_or_else(|| format!("{name}: pickup '{}' uses unknown item '{item}'", prop.name))?;
        let qty = prop.properties.get_f64("qty").unwrap_or(1.0);
        if qty < 1.0 || qty.fract() != 0.0 || qty > 999.0 {
            return Err(format!("{name}: pickup '{}' has a bad 'qty'", prop.name));
        }
        pickups.push(Pickup {
            key,
            item: item.to_string(),
            qty: qty as u32,
            forage: prop.properties.get_bool("forage").unwrap_or(false),
            rect: Rect::from_center(prop.pos, Vec2::splat(PICKUP_SIZE)),
            sprite: assets
                .item_sheet
                .sprite(def.icon as usize)
                .ok_or_else(|| format!("{name}: item '{item}' has no icon {}", def.icon))?
                .with_scale(Vec2::new(2.0, 2.0))
                .with_position(prop.pos),
        });
    }
    let mut foes = Vec::new();
    for prop in objects.props_of("enemy") {
        check_key_name(name, "an enemy", &prop.name)?;
        let key = format!("{name}/{}", prop.name);
        if defeated.contains(&key) {
            continue;
        }
        let list = prop
            .properties
            .get_str("kinds")
            .ok_or_else(|| format!("{name}: enemy '{}' needs a 'kinds' property", prop.name))?;
        let kinds = enemies::parse_kinds(list).map_err(|e| format!("{name}: enemy '{}': {e}", prop.name))?;
        let texture = assets
            .enemy_texture(kinds[0].id)
            .ok_or_else(|| format!("{name}: no picture for '{}'", kinds[0].id))?;
        foes.push(Foe {
            key,
            kinds,
            rect: Rect::from_center(Vec2::new(prop.pos.x, prop.pos.y - 8.0), FOE_SIZE),
            sprite: Sprite::new(texture)
                .with_pivot(Vec2::new(0.5, 1.0))
                .with_scale(Vec2::new(2.0, 2.0))
                .with_position(prop.pos),
        });
    }
    let mut fields = Vec::new();
    for prop in objects.props_of("field") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: field '{}' needs a box, not a point", prop.name));
        }
        fields.push(prop.rect);
    }
    let mut beds = Vec::new();
    for prop in objects.props_of("bed") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: bed '{}' needs a box, not a point", prop.name));
        }
        beds.push(prop.rect);
    }
    let mut barns = Vec::new();
    for prop in objects.props_of("barn") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: barn '{}' needs a box, not a point", prop.name));
        }
        barns.push(prop.rect);
    }
    let mut doors = Vec::new();
    for prop in objects.props_of("door") {
        check_key_name(name, "a door", &prop.name)?;
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: door '{}' needs a box, not a point", prop.name));
        }
        let item = prop.properties.get_str("key").ok_or_else(|| format!("{name}: door '{}' needs a 'key' item", prop.name))?;
        if assets.db.get(item).is_none() {
            return Err(format!("{name}: door '{}' needs unknown item '{item}'", prop.name));
        }
        let key = format!("{name}/{}", prop.name);
        if opened.contains(&key) {
            continue;
        }
        doors.push(Door { key, item: item.to_string(), rect: prop.rect });
    }
    let stairs = objects.props_of("stairs").map(|p| p.rect).collect();
    let mut chests = Vec::new();
    for prop in objects.props_of("chest") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: chest '{}' needs a box, not a point", prop.name));
        }
        chests.push(prop.rect);
    }
    let mut stations = Vec::new();
    for prop in objects.props_of("workbench") {
        if prop.rect.size().x <= 0.0 || prop.rect.size().y <= 0.0 {
            return Err(format!("{name}: workbench '{}' needs a box, not a point", prop.name));
        }
        let station = prop.properties.get_str("station").ok_or_else(|| format!("{name}: workbench '{}' needs a 'station' property", prop.name))?;
        if recipes::station_title(station).is_none() {
            return Err(format!("{name}: workbench '{}' uses unknown station '{station}'", prop.name));
        }
        stations.push(Station { rect: prop.rect, station: station.to_string() });
    }
    Ok(Area { name: name.to_string(), map, objects, trees, trunks, npcs, pickups, foes, fields, beds, barns, doors, stairs, chests, stations })
}

impl RpgGame {
    pub(crate) fn player_rect_at(center: Vec2) -> Rect {
        Rect::from_center(center, Vec2::new(PLAYER_BOX, PLAYER_BOX))
    }

    /// Whether `rect` overlaps a tree trunk or a person.
    pub(crate) fn hits_obstacle(&self, rect: Rect) -> bool {
        Self::area_blocks(&self.area, rect)
    }

    pub(crate) fn area_blocks(area: &Area, rect: Rect) -> bool {
        area.trunks.iter().any(|t| t.intersects(rect))
            || area.npcs.iter().any(|n| n.rect.intersects(rect))
            || area.beds.iter().any(|b| b.intersects(rect))
            || area.barns.iter().any(|b| b.intersects(rect))
            || area.doors.iter().any(|d| d.rect.intersects(rect))
            || area.chests.iter().any(|c| c.intersects(rect))
            || area.stations.iter().any(|s| s.rect.intersects(rect))
    }

    /// Switches to map `map` and puts the player at its spawn `spawn`. If the
    /// map or spawn doesn't exist the player stays where they are.
    pub(crate) fn enter(&mut self, map: &str, spawn: &str) -> Result<(), String> {
        let area = load_area(map, &self.assets, &self.picked, &self.defeated, &self.opened)?;
        let feet = area
            .objects
            .spawn(spawn)
            .ok_or_else(|| format!("map '{map}' has no spawn '{spawn}'"))?;
        self.pos = Vec2::new(feet.x, feet.y - FEET_OFFSET);
        self.prev_pos = self.pos; // no sliding in from the old map
        self.area = area;
        self.reset_follower();
        self.camera_ready = false; // snap the camera to the new place
        self.prompt_npc = None;
        self.prompt_bed = false;
        Ok(())
    }

    /// The NPC the player could talk to right now (in front of them and in reach).
    pub(crate) fn npc_in_front(&self) -> Option<usize> {
        let rects: Vec<Rect> = self.area.npcs.iter().map(|n| n.rect).collect();
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &rects)
    }

    /// The barn the player is facing and close enough to use.
    pub(crate) fn barn_in_front(&self) -> Option<usize> {
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &self.area.barns)
    }

    /// Opens the ranch when facing the barn. Returns whether it did.
    pub(crate) fn try_open_barn(&mut self) -> bool {
        if self.barn_in_front().is_none() {
            return false;
        }
        self.ranch_screen = Some(RanchScreen::new(&self.ranch));
        true
    }

    /// The storage chest the player is facing and close enough to use.
    pub(crate) fn chest_in_front(&self) -> Option<usize> {
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &self.area.chests)
    }

    /// Opens the chest when facing it. Returns whether it did.
    pub(crate) fn try_open_chest(&mut self) -> bool {
        if self.chest_in_front().is_none() {
            return false;
        }
        self.chest_screen = Some(ChestScreen::new(&self.inventory, &self.chest));
        true
    }

    /// The crafting station the player is facing and close enough to use.
    pub(crate) fn station_in_front(&self) -> Option<usize> {
        let rects: Vec<Rect> = self.area.stations.iter().map(|s| s.rect).collect();
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &rects)
    }

    /// Opens the crafting screen when facing a station. Returns whether it did.
    pub(crate) fn try_open_station(&mut self) -> bool {
        let Some(i) = self.station_in_front() else {
            return false;
        };
        let station = self.area.stations[i].station.clone();
        let title = recipes::station_title(&station).unwrap_or("Crafting");
        self.craft_screen = Some(CraftScreen::new(title, &station, &self.assets.recipes));
        true
    }

    /// The bed the player is facing and close enough to use.
    pub(crate) fn bed_in_front(&self) -> Option<usize> {
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &self.area.beds)
    }

    /// The locked door the player is facing and close enough to try.
    pub(crate) fn door_in_front(&self) -> Option<usize> {
        let rects: Vec<Rect> = self.area.doors.iter().map(|d| d.rect).collect();
        find_interaction(Self::player_rect_at(self.pos), self.mover.facing(), TALK_REACH, &rects)
    }

    /// Tries the door in front of the player: opens it (using up the key) or says what is missing.
    pub(crate) fn try_unlock_door(&mut self) -> bool {
        let Some(i) = self.door_in_front() else {
            return false;
        };
        let (item, key) = (self.area.doors[i].item.clone(), self.area.doors[i].key.clone());
        let name = self.assets.db.get(&item).map_or(item.clone(), |d| d.name.clone());
        if self.inventory.remove(&item, 1) {
            self.opened.insert(key);
            self.area.doors.remove(i);
            self.show_toast(format!("You unlock the door with the {name}."));
        } else {
            self.show_toast(format!("The door is locked. It needs a {name}."));
        }
        true
    }

    /// Picks up whatever the player is standing on, as far as the bag has room.
    pub(crate) fn collect_pickups(&mut self) {
        let body = Self::player_rect_at(self.pos);
        let mut i = 0;
        while i < self.area.pickups.len() {
            if !self.area.pickups[i].rect.intersects(body) {
                i += 1;
                continue;
            }
            let (item, on_ground) = (self.area.pickups[i].item.clone(), self.area.pickups[i].qty);
            let forage = self.area.pickups[i].forage;
            let bonus = if forage { progression::forage_bonus(&self.skill_db, self.skills.level(progression::FORAGING)) } else { 0 };
            let qty = on_ground + bonus;
            let name = self.assets.db.get(&item).map_or(item.clone(), |d| d.name.clone());
            match self.inventory.add(&self.assets.db, &item, qty) {
                Ok(left) if left == qty => {
                    self.show_toast("Your bag is full".to_string());
                    self.play(Sfx::Deny);
                    i += 1;
                }
                Ok(left) => {
                    let taken = qty - left;
                    let message = if left == 0 {
                        let pickup = self.area.pickups.remove(i);
                        self.picked.insert(pickup.key);
                        format!("Picked up {name} x{taken}")
                    } else {
                        self.area.pickups[i].qty = left.min(on_ground); // the rest stays on the ground
                        i += 1;
                        format!("Picked up {name} x{taken}")
                    };
                    let message = if forage { {
                        let xp = progression::xp(&self.skill_db, progression::FORAGING, "forage");
                        self.with_xp(message, progression::FORAGING, xp)
                    } } else { message };
                    self.show_toast(message);
                    self.play(Sfx::Pickup);
                }
                Err(e) => {
                    eprintln!("pickup failed: {e}");
                    i += 1;
                }
            }
        }
    }
}

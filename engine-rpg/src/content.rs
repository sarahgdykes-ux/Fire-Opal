//! Reads the game's content (items, crops, species and shops) from JSON
//! text, so designers can change it without touching Rust.
//!
//! The readers are strict: a misspelt field, a wrong type or an unknown item
//! is an error that names the place ("items.json, item 3 'apple': ...")
//! rather than being quietly ignored. Optional fields have defaults.
//!
//! ```json
//! { "items": [ { "id": "apple", "name": "Apple", "description": "Crisp.",
//!                "max_stack": 9, "icon": 0, "heal": 5, "value": 4 } ] }
//! { "crops": [ { "id": "turnip", "name": "Turnip", "seed": "turnip_seed",
//!                "harvest": "turnip", "days": 4, "seasons": ["spring"],
//!                "harvest_qty": 1, "regrow": 3 } ] }
//! { "species": [ { "id": "slime", "name": "Slime", "tameness": 0.7,
//!                  "favorite": "apple", "product": "slime_jelly",
//!                  "fighter": { "hp": 14, "attack": 4, "defense": 0, "speed": 3 } } ] }
//! { "palette": { "g": "#59cc59" },
//!   "enemies": [ { "id": "slime", "name": "Slime", "hp": 10, "attack": 4, "defense": 0,
//!                  "speed": 3, "xp": 6, "art": ["....", "..g.", ".gg.", "...."] } ] }
//! { "skills": [ { "id": "farming", "name": "Farming", "max_level": 10,
//!                  "perk": { "what": "harvest", "levels": [5, 10] },
//!                  "xp": { "till": 1, "harvest": 4 } } ] }
//! { "recipes": [ { "id": "brew_potion", "name": "Brew Potion", "station": "workbench",
//!                  "inputs": [ { "item": "berry", "qty": 3 } ],
//!                  "output": { "item": "potion", "qty": 2 } } ] }
//! { "shops": [ { "id": "general", "name": "General Store",
//!                "listings": [ { "item": "potion", "price": 40, "seasons": ["spring"] } ],
//!                "hours": { "open": "08:00", "close": "18:00", "closed": ["sunday"] } } ] }
//! ```

use std::fmt;

use engine_tiled::json::{self, Value};

use crate::calendar::{Season, Weekday};
use crate::combat::{Ability, AbilityKind};
use crate::farm::{CropDb, CropDef};
use crate::inventory::{ItemDb, ItemDef};
use crate::equipment::{Bonus, Equip, Slot};
use crate::quests::{Kind, QuestDb, QuestDef};
use crate::skills::{SkillDb, SkillDef};
use crate::shop::{Hours, Listing, Shop};
use crate::creature::{SpeciesDb, SpeciesDef};
use crate::crafting::{Recipe, RecipeDb};

/// A content file could not be read; the message says where and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentError(pub String);

impl fmt::Display for ContentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ContentError {}

type Result<T> = std::result::Result<T, ContentError>;

fn fail<T>(message: String) -> Result<T> {
    Err(ContentError(message))
}

/// A JSON object being read: it knows where it is (for error messages) and
/// refuses fields it doesn't know about.
struct Obj<'a> {
    value: &'a Value,
    place: String,
}

impl<'a> Obj<'a> {
    fn new(value: &'a Value, place: String, allowed: &[&str]) -> Result<Obj<'a>> {
        let Value::Object(pairs) = value else {
            return fail(format!("{place}: expected an object"));
        };
        for (key, _) in pairs {
            if !allowed.contains(&key.as_str()) {
                return fail(format!("{place}: unknown field '{key}' (allowed: {})", allowed.join(", ")));
            }
        }
        Ok(Obj { value, place })
    }

    fn str(&self, key: &str) -> Result<String> {
        match self.value.get(key) {
            Some(Value::String(s)) => Ok(s.clone()),
            Some(_) => fail(format!("{}: '{key}' must be text", self.place)),
            None => fail(format!("{}: missing '{key}'", self.place)),
        }
    }

    fn u32(&self, key: &str, default: Option<u32>) -> Result<u32> {
        match self.value.get(key) {
            Some(v) => v.as_u32().ok_or_else(|| ContentError(format!("{}: '{key}' must be a whole number, 0 or more", self.place))),
            None => default.ok_or_else(|| ContentError(format!("{}: missing '{key}'", self.place))),
        }
    }

    fn opt_u32(&self, key: &str) -> Result<Option<u32>> {
        match self.value.get(key) {
            Some(_) => self.u32(key, None).map(Some),
            None => Ok(None),
        }
    }

    fn f32(&self, key: &str) -> Result<f32> {
        match self.value.get(key) {
            Some(v) => v.as_f64().map(|n| n as f32).ok_or_else(|| ContentError(format!("{}: '{key}' must be a number", self.place))),
            None => fail(format!("{}: missing '{key}'", self.place)),
        }
    }

    fn array(&self, key: &str) -> Result<&'a [Value]> {
        match self.value.get(key) {
            Some(v) => v.as_array().ok_or_else(|| ContentError(format!("{}: '{key}' must be a list", self.place))),
            None => fail(format!("{}: missing '{key}'", self.place)),
        }
    }

    fn seasons(&self, key: &str) -> Result<Option<Vec<Season>>> {
        let Some(v) = self.value.get(key) else { return Ok(None) };
        let list = v.as_array().ok_or_else(|| ContentError(format!("{}: '{key}' must be a list of seasons", self.place)))?;
        let mut seasons = Vec::new();
        for entry in list {
            let name = entry.as_str().ok_or_else(|| ContentError(format!("{}: '{key}' must hold season names", self.place)))?;
            let season = Season::from_name(name).ok_or_else(|| ContentError(format!("{}: '{name}' is not a season (spring, summer, autumn, winter)", self.place)))?;
            if seasons.contains(&season) {
                return fail(format!("{}: season '{name}' is listed twice", self.place));
            }
            seasons.push(season);
        }
        Ok(Some(seasons))
    }
}

/// "8:00", "08:00" or "24:00" as minutes since midnight.
fn parse_time(place: &str, key: &str, text: &str) -> Result<u32> {
    let bad = || ContentError(format!("{place}: '{key}' must be a time like \"08:00\" (24-hour clock), not '{text}'"));
    let (h, m) = text.split_once(':').ok_or_else(bad)?;
    if h.is_empty() || h.len() > 2 || m.len() != 2 || !h.chars().chain(m.chars()).all(|c| c.is_ascii_digit()) {
        return Err(bad());
    }
    let (h, m): (u32, u32) = (h.parse().map_err(|_| bad())?, m.parse().map_err(|_| bad())?);
    if m > 59 || h > 24 || (h == 24 && m != 0) {
        return Err(bad());
    }
    Ok(h * 60 + m)
}

/// `{ "open": "08:00", "close": "18:00", "closed": ["sunday"] }`.
fn parse_hours(o: &Obj, value: &Value) -> Result<Hours> {
    let place = format!("{}, hours", o.place);
    let h = Obj::new(value, place.clone(), &["open", "close", "closed"])?;
    let open = parse_time(&place, "open", &h.str("open")?)?;
    let close = parse_time(&place, "close", &h.str("close")?)?;
    let mut hours = Hours::new(open, close).map_err(|e| ContentError(format!("{place}: {e}")))?;
    if let Some(list) = h.value.get("closed") {
        let list = list.as_array().ok_or_else(|| ContentError(format!("{place}: 'closed' must be a list of weekday names")))?;
        let mut days: Vec<Weekday> = Vec::new();
        for entry in list {
            let name = entry.as_str().ok_or_else(|| ContentError(format!("{place}: 'closed' must hold weekday names")))?;
            let day = Weekday::from_name(name).ok_or_else(|| ContentError(format!("{place}: '{name}' is not a weekday (monday to sunday)")))?;
            if days.contains(&day) {
                return fail(format!("{place}: weekday '{name}' is listed twice"));
            }
            days.push(day);
        }
        hours = hours.closed_on(&days);
    }
    Ok(hours)
}

/// Parses `text` and returns the list stored under `key`.
fn root_list<'a>(file: &str, root: &'a Value, key: &str) -> Result<&'a [Value]> {
    let Value::Object(pairs) = root else {
        return fail(format!("{file}: expected an object with a '{key}' list"));
    };
    if let Some((other, _)) = pairs.iter().find(|(k, _)| k != key) {
        return fail(format!("{file}: unknown field '{other}' (the only field is '{key}')"));
    }
    root.get(key)
        .and_then(Value::as_array)
        .ok_or_else(|| ContentError(format!("{file}: missing a '{key}' list")))
}

fn parse_json(file: &str, text: &str) -> Result<Value> {
    json::parse(text).map_err(|e| ContentError(format!("{file}: {e}")))
}

/// Items: `{ "items": [ {id, name, description?, max_stack?, icon?, heal?, value?} ] }`.
pub fn parse_items(text: &str) -> Result<ItemDb> {
    let file = "items.json";
    let root = parse_json(file, text)?;
    let mut items = Vec::new();
    for (i, v) in root_list(file, &root, "items")?.iter().enumerate() {
        let place = format!("{file}, item {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "description", "max_stack", "icon", "heal", "value", "equip"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        let description = if v.get("description").is_some() { o.str("description")? } else { String::new() };
        let equip = match v.get("equip") {
            None => None,
            Some(e) => {
                let eo = Obj::new(e, format!("{}, equip", o.place), &["slot", "max_hp", "attack", "defense", "speed"])?;
                let slot_name = eo.str("slot")?;
                let slot = Slot::from_name(&slot_name)
                    .ok_or_else(|| ContentError(format!("{}: '{slot_name}' is not a gear slot (weapon, armor, charm)", eo.place)))?;
                let bonus = Bonus {
                    max_hp: eo.u32("max_hp", Some(0))?,
                    attack: eo.u32("attack", Some(0))?,
                    defense: eo.u32("defense", Some(0))?,
                    speed: eo.u32("speed", Some(0))?,
                };
                if bonus.is_zero() {
                    return Err(ContentError(format!("{}: gear must add something (max_hp, attack, defense or speed)", eo.place)));
                }
                Some(Equip { slot, bonus })
            }
        };
        items.push(ItemDef {
            id,
            name: o.str("name")?,
            description,
            // Gear never stacks.
            max_stack: o.u32("max_stack", Some(if equip.is_some() { 1 } else { 99 }))?,
            icon: o.u32("icon", Some(0))?,
            heal: o.u32("heal", Some(0))?,
            value: o.u32("value", Some(0))?,
            equip,
        });
    }
    ItemDb::new(items).map_err(|e| ContentError(format!("{file}: {e}")))
}

/// Crops: `{ "crops": [ {id, name, seed, harvest, days, seasons, harvest_qty?, regrow?} ] }`.
pub fn parse_crops(text: &str) -> Result<CropDb> {
    let file = "crops.json";
    let root = parse_json(file, text)?;
    let mut crops = Vec::new();
    for (i, v) in root_list(file, &root, "crops")?.iter().enumerate() {
        let place = format!("{file}, crop {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "seed", "harvest", "days", "seasons", "harvest_qty", "regrow"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        let seasons = o.seasons("seasons")?.ok_or_else(|| ContentError(format!("{}: missing 'seasons'", o.place)))?;
        let mut crop = CropDef::new(&id, &o.str("name")?, &o.str("seed")?, &o.str("harvest")?, o.u32("days", None)?, &seasons);
        if let Some(qty) = o.opt_u32("harvest_qty")? {
            crop = crop.with_harvest_qty(qty);
        }
        if let Some(days) = o.opt_u32("regrow")? {
            crop = crop.with_regrow(days);
        }
        crops.push(crop);
    }
    CropDb::new(crops).map_err(|e| ContentError(format!("{file}: {e}")))
}

/// Species: `{ "species": [ {id, name, tameness, favorite, product, fighter?} ] }`.
/// Foods and goods are checked against `items`.
pub fn parse_species(text: &str, items: &ItemDb) -> Result<SpeciesDb> {
    let file = "species.json";
    let root = parse_json(file, text)?;
    let mut species = Vec::new();
    for (i, v) in root_list(file, &root, "species")?.iter().enumerate() {
        let place = format!("{file}, species {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "tameness", "favorite", "product", "fighter", "ability"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        let mut def = SpeciesDef::new(&id, &o.str("name")?, o.f32("tameness")?, &o.str("favorite")?, &o.str("product")?);
        if let Some(f) = v.get("fighter") {
            let fo = Obj::new(f, format!("{}, fighter", o.place), &["hp", "attack", "defense", "speed"])?;
            let hp = fo.u32("hp", None)?;
            if hp == 0 {
                return fail(format!("{}: 'hp' must be at least 1", fo.place));
            }
            def = def.with_fighter(hp, fo.u32("attack", None)?, fo.u32("defense", None)?, fo.u32("speed", None)?);
        }
        if let Some(a) = v.get("ability") {
            def = def.with_ability(parse_ability(&o, a)?);
        }
        species.push(def);
    }
    SpeciesDb::new(items, species).map_err(|e| ContentError(format!("{file}: {e}")))
}

/// `{ "name": "Soothe", "kind": "heal", "amount": 8, "cooldown": 3 }`; `strike`
/// and `sweep` take a `percent` of the companion's attack instead of an `amount`.
fn parse_ability(o: &Obj, value: &Value) -> Result<Ability> {
    let place = format!("{}, ability", o.place);
    let a = Obj::new(value, place.clone(), &["name", "kind", "amount", "percent", "cooldown"])?;
    let kind = a.str("kind")?;
    let (wants, other) = if kind == "heal" { ("amount", "percent") } else { ("percent", "amount") };
    if !matches!(kind.as_str(), "heal" | "strike" | "sweep") {
        return fail(format!("{place}: '{kind}' is not an ability kind (heal, strike, sweep)"));
    }
    if a.value.get(other).is_some() {
        return fail(format!("{place}: a {kind} uses '{wants}', not '{other}'"));
    }
    let n = a.u32(wants, None)?;
    let kind = match kind.as_str() {
        "heal" => AbilityKind::Heal { amount: n },
        "strike" => AbilityKind::Strike { percent: n },
        _ => AbilityKind::Sweep { percent: n },
    };
    Ability::new(&a.str("name")?, kind, a.u32("cooldown", None)?).map_err(|e| ContentError(format!("{place}: {e}")))
}

/// A kind of enemy as written in the data file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnemyDef {
    pub id: String,
    pub name: String,
    pub max_hp: u32,
    pub attack: u32,
    pub defense: u32,
    pub speed: u32,
    /// XP for defeating one.
    pub xp: u32,
    /// Square text art: `.` is empty, any other character is a palette colour.
    pub art: Vec<String>,
}

/// The enemies and the colours their art is drawn in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnemyData {
    /// Art character to `[red, green, blue]`.
    pub palette: Vec<(char, [u8; 3])>,
    pub enemies: Vec<EnemyDef>,
}

impl EnemyData {
    pub fn get(&self, id: &str) -> Option<&EnemyDef> {
        self.enemies.iter().find(|e| e.id == id)
    }

    pub fn colour(&self, c: char) -> Option<[u8; 3]> {
        self.palette.iter().find(|(k, _)| *k == c).map(|(_, rgb)| *rgb)
    }
}

fn parse_hex(place: &str, text: &str) -> Result<[u8; 3]> {
    let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.chars().all(|c| c.is_ascii_hexdigit()));
    let Some(d) = digits else {
        return fail(format!("{place}: '{text}' is not a colour like \"#59cc59\""));
    };
    let byte = |i: usize| u8::from_str_radix(&d[i..i + 2], 16).expect("checked hex digits");
    Ok([byte(0), byte(2), byte(4)])
}

/// Enemies: `{ "palette": { "g": "#rrggbb", ... }, "enemies": [ {id, name, hp, attack,
/// defense, speed, xp, art: [rows]} ] }`. The art must be square and use only
/// `.` and palette characters, and every enemy's art must be the same size.
pub fn parse_enemies(text: &str) -> Result<EnemyData> {
    let file = "enemies.json";
    let root = parse_json(file, text)?;
    let top = Obj::new(&root, file.to_string(), &["palette", "enemies"])?;

    let Some(Value::Object(pairs)) = root.get("palette") else {
        return fail(format!("{file}: missing a 'palette' object"));
    };
    let mut palette: Vec<(char, [u8; 3])> = Vec::new();
    for (key, value) in pairs {
        let mut chars = key.chars();
        let (Some(c), None) = (chars.next(), chars.next()) else {
            return fail(format!("{file}: palette key '{key}' must be a single character"));
        };
        if c == '.' || c.is_whitespace() {
            return fail(format!("{file}: palette key '{key}' can't be used ('.' means empty)"));
        }
        if palette.iter().any(|(k, _)| *k == c) {
            return fail(format!("{file}: palette colour '{key}' is listed twice"));
        }
        let hex = value.as_str().ok_or_else(|| ContentError(format!("{file}: palette colour '{key}' must be text")))?;
        palette.push((c, parse_hex(&format!("{file}, palette '{key}'"), hex)?));
    }

    let mut enemies: Vec<EnemyDef> = Vec::new();
    for (i, v) in top.array("enemies")?.iter().enumerate() {
        let place = format!("{file}, enemy {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "hp", "attack", "defense", "speed", "xp", "art"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return fail(format!("{}: the id must be lowercase letters, digits and '_'", o.place));
        }
        if enemies.iter().any(|e| e.id == id) {
            return fail(format!("{}: two enemies are called '{id}'", o.place));
        }
        let max_hp = o.u32("hp", None)?;
        if max_hp == 0 {
            return fail(format!("{}: 'hp' must be at least 1", o.place));
        }
        let mut art = Vec::new();
        for row in o.array("art")? {
            art.push(row.as_str().ok_or_else(|| ContentError(format!("{}: 'art' must be a list of text rows", o.place)))?.to_string());
        }
        let size = art.len();
        if size == 0 {
            return fail(format!("{}: 'art' has no rows", o.place));
        }
        for (y, row) in art.iter().enumerate() {
            let width = row.chars().count();
            if width != size {
                return fail(format!("{}: art row {} is {width} wide but there are {size} rows (the art must be square)", o.place, y + 1));
            }
            if let Some(c) = row.chars().find(|&c| c != '.' && !palette.iter().any(|(k, _)| *k == c)) {
                return fail(format!("{}: art row {} uses '{c}', which is not in the palette", o.place, y + 1));
            }
        }
        if art.iter().all(|r| r.chars().all(|c| c == '.')) {
            return fail(format!("{}: the art is empty (nothing would be drawn)", o.place));
        }
        enemies.push(EnemyDef {
            id,
            name: o.str("name")?,
            max_hp,
            attack: o.u32("attack", None)?,
            defense: o.u32("defense", None)?,
            speed: o.u32("speed", None)?,
            xp: o.u32("xp", None)?,
            art,
        });
    }
    if let Some(first) = enemies.first() {
        let size = first.art.len();
        if let Some(odd) = enemies.iter().find(|e| e.art.len() != size) {
            return fail(format!(
                "{file}: '{}' has {0}x{0} art but '{}' has {size}x{size}; all enemies must use the same size",
                odd.id, first.id
            ));
        }
    }
    Ok(EnemyData { palette, enemies })
}

/// Every shop in the game, by id.
#[derive(Debug, Clone)]
pub struct ShopDb {
    shops: Vec<(String, Shop)>,
}

impl ShopDb {
    pub fn get(&self, id: &str) -> Option<&Shop> {
        self.shops.iter().find(|(i, _)| i == id).map(|(_, s)| s)
    }

    pub fn ids(&self) -> impl Iterator<Item = &str> {
        self.shops.iter().map(|(i, _)| i.as_str())
    }
}

/// Skills: `{ "skills": [ {id, name, max_level?, perk?: {what, levels}, xp?: {action: amount}} ] }`.
pub fn parse_skills(text: &str) -> Result<SkillDb> {
    let file = "skills.json";
    let root = parse_json(file, text)?;
    let mut defs = Vec::new();
    for (i, v) in root_list(file, &root, "skills")?.iter().enumerate() {
        let place = format!("{file}, skill {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "max_level", "perk", "xp"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        let mut def = SkillDef::new(&id, &o.str("name")?);
        if let Some(max) = o.opt_u32("max_level")? {
            def = def.with_max_level(max);
        }
        if let Some(p) = o.value.get("perk") {
            let po = Obj::new(p, format!("{}, perk", o.place), &["what", "levels"])?;
            let list = po.array("levels")?;
            let mut levels = Vec::new();
            for l in list {
                levels.push(l.as_u32().ok_or_else(|| ContentError(format!("{}: 'levels' must be whole numbers", po.place)))?);
            }
            def = def.with_perk(&po.str("what")?, &levels);
        }
        if let Some(x) = o.value.get("xp") {
            let Value::Object(pairs) = x else {
                return fail(format!("{}: 'xp' must be an object of action: amount", o.place));
            };
            for (action, amount) in pairs {
                let amount = amount.as_u32().ok_or_else(|| ContentError(format!("{}: xp for '{action}' must be a whole number, 0 or more", o.place)))?;
                def = def.with_xp(action, amount);
            }
        }
        defs.push(def);
    }
    SkillDb::new(defs).map_err(|e| ContentError(format!("{file}: {e}")))
}

/// Quests: `{ "quests": [ {id, name, description, offer, progress, done, requires?,
/// objectives: [ {kind, target, count?} ], reward?: {gold?, xp?, items?: [ {item, qty?} ]}} ] }`
/// where `kind` is `defeat`, `harvest`, `tame` or `bring`. Targets are not
/// checked here (the game checks them against its own lists).
pub fn parse_quests(text: &str) -> Result<QuestDb> {
    let file = "quests.json";
    let root = parse_json(file, text)?;
    let mut defs = Vec::new();
    for (i, v) in root_list(file, &root, "quests")?.iter().enumerate() {
        let place = format!("{file}, quest {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "description", "offer", "progress", "done", "requires", "objectives", "reward"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        let mut def = QuestDef::new(&id, &o.str("name")?).with_text(&o.str("description")?, &o.str("offer")?, &o.str("progress")?, &o.str("done")?);
        if let Some(r) = o.value.get("requires") {
            let r = r.as_str().ok_or_else(|| ContentError(format!("{}: 'requires' must be a quest id", o.place)))?;
            def = def.requiring(r);
        }
        for (j, ov) in o.array("objectives")?.iter().enumerate() {
            let oo = Obj::new(ov, format!("{}, objective {}", o.place, j + 1), &["kind", "target", "count"])?;
            let kind_name = oo.str("kind")?;
            let kind = Kind::from_name(&kind_name)
                .ok_or_else(|| ContentError(format!("{}: '{kind_name}' is not an objective kind (defeat, harvest, tame, bring)", oo.place)))?;
            def = def.objective(kind, &oo.str("target")?, oo.u32("count", Some(1))?);
        }
        if let Some(r) = o.value.get("reward") {
            let ro = Obj::new(r, format!("{}, reward", o.place), &["gold", "xp", "items"])?;
            let mut items = Vec::new();
            if ro.value.get("items").is_some() {
                for (j, iv) in ro.array("items")?.iter().enumerate() {
                    let io = Obj::new(iv, format!("{}, item {}", ro.place, j + 1), &["item", "qty"])?;
                    items.push((io.str("item")?, io.u32("qty", Some(1))?));
                }
            }
            let items: Vec<(&str, u32)> = items.iter().map(|(i, n)| (i.as_str(), *n)).collect();
            def = def.reward(ro.u32("gold", Some(0))?, ro.u32("xp", Some(0))?, &items);
        }
        defs.push(def);
    }
    QuestDb::new(defs).map_err(|e| ContentError(format!("{file}: {e}")))
}

/// Shops: `{ "shops": [ {id, name, listings: [ {item, price, seasons?} ], hours?} ] }`,
/// where `hours` is `{open, close, closed?}` (24-hour times, weekday names).
/// Listed items are checked against `items`.
pub fn parse_shops(text: &str, items: &ItemDb) -> Result<ShopDb> {
    let file = "shops.json";
    let root = parse_json(file, text)?;
    let mut shops: Vec<(String, Shop)> = Vec::new();
    for (i, v) in root_list(file, &root, "shops")?.iter().enumerate() {
        let place = format!("{file}, shop {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "listings", "hours"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        if shops.iter().any(|(other, _)| *other == id) {
            return fail(format!("{}: two shops are called '{id}'", o.place));
        }
        let mut listings = Vec::new();
        for (j, l) in o.array("listings")?.iter().enumerate() {
            let lo = Obj::new(l, format!("{}, listing {}", o.place, j + 1), &["item", "price", "seasons"])?;
            let mut listing = Listing::new(&lo.str("item")?, lo.u32("price", None)?);
            if let Some(seasons) = lo.seasons("seasons")? {
                listing = listing.in_seasons(&seasons);
            }
            listings.push(listing);
        }
        let mut shop = Shop::new(items, &o.str("name")?, listings).map_err(|e| ContentError(format!("{}: {e}", o.place)))?;
        if let Some(hours) = o.value.get("hours") {
            shop = shop.with_hours(parse_hours(&o, hours)?);
        }
        shops.push((id, shop));
    }
    Ok(ShopDb { shops })
}

/// Recipes: `{ "recipes": [ {id, name, station, inputs: [ {item, qty?} ], output: {item, qty?}} ] }`
/// (`qty` is 1 when left out). Items are checked against `items`.
pub fn parse_recipes(text: &str, items: &ItemDb) -> Result<RecipeDb> {
    let file = "recipes.json";
    let root = parse_json(file, text)?;
    let mut recipes = Vec::new();
    for (i, v) in root_list(file, &root, "recipes")?.iter().enumerate() {
        let place = format!("{file}, recipe {}", i + 1);
        let o = Obj::new(v, place.clone(), &["id", "name", "station", "inputs", "output"])?;
        let id = o.str("id")?;
        let o = Obj { value: o.value, place: format!("{place} '{id}'") };
        let mut inputs = Vec::new();
        for (j, e) in o.array("inputs")?.iter().enumerate() {
            let eo = Obj::new(e, format!("{}, input {}", o.place, j + 1), &["item", "qty"])?;
            inputs.push((eo.str("item")?, eo.u32("qty", Some(1))?));
        }
        let out = o.value.get("output").ok_or_else(|| ContentError(format!("{}: missing 'output'", o.place)))?;
        let oo = Obj::new(out, format!("{}, output", o.place), &["item", "qty"])?;
        recipes.push(Recipe { id, name: o.str("name")?, station: o.str("station")?, inputs, output: oo.str("item")?, qty: oo.u32("qty", Some(1))? });
    }
    RecipeDb::new(items, recipes).map_err(|e| ContentError(format!("{file}: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ITEMS: &str = r#"{"items":[
        {"id":"apple","name":"Apple","description":"Crisp.","max_stack":9,"icon":2,"heal":5,"value":4},
        {"id":"seed","name":"Seed"},
        {"id":"jelly","name":"Jelly","value":25}
    ]}"#;

    fn items() -> ItemDb {
        parse_items(ITEMS).unwrap()
    }

    fn err(r: Result<impl std::fmt::Debug>) -> String {
        r.unwrap_err().0
    }

    #[test]
    fn items_are_read_with_defaults() {
        let db = items();
        let apple = db.get("apple").unwrap();
        assert_eq!((apple.max_stack, apple.icon, apple.heal, apple.value), (9, 2, 5, 4));
        assert_eq!(apple.description, "Crisp.");
        let seed = db.get("seed").unwrap();
        assert_eq!((seed.max_stack, seed.icon, seed.heal, seed.value, seed.description.as_str()), (99, 0, 0, 0, ""));
    }

    #[test]
    fn item_mistakes_are_reported_with_their_place() {
        let bad = |body: &str| err(parse_items(&format!(r#"{{"items":[{body}]}}"#)));
        assert!(bad(r#"{"id":"a"}"#).contains("item 1 'a': missing 'name'"));
        assert!(bad(r#"{"id":"a","name":"A","helth":3}"#).contains("unknown field 'helth'"));
        assert!(bad(r#"{"id":"a","name":"A","heal":-3}"#).contains("'heal' must be a whole number"));
        assert!(bad(r#"{"id":"a","name":"A","heal":1.5}"#).contains("'heal' must be a whole number"));
        assert!(bad(r#"{"id":"a","name":3}"#).contains("'name' must be text"));
        assert!(bad(r#"{"id":"A B","name":"x"}"#).contains("lowercase"));
        assert!(bad(r#"{"id":"a","name":"A"},{"id":"a","name":"B"}"#).contains("two items are called 'a'"));
        assert!(bad(r#"{"id":"a","name":"A","max_stack":0}"#).contains("at least 1"));
        assert!(bad("5").contains("expected an object"));
        assert!(bad(r#"{"name":"A"}"#).contains("missing 'id'"));
    }

    #[test]
    fn the_file_shape_is_checked() {
        assert!(err(parse_items("{")).starts_with("items.json: invalid JSON"));
        assert!(err(parse_items("[]")).contains("expected an object"));
        assert!(err(parse_items(r#"{"itmes":[]}"#)).contains("unknown field 'itmes'"));
        assert!(err(parse_items(r#"{"items":5}"#)).contains("missing a 'items' list"));
        assert_eq!(parse_items(r#"{"items":[]}"#).unwrap().iter().count(), 0);
    }

    #[test]
    fn crops_are_read() {
        let db = parse_crops(
            r#"{"crops":[
            {"id":"turnip","name":"Turnip","seed":"turnip_seed","harvest":"turnip","days":4,"seasons":["spring"]},
            {"id":"tomato","name":"Tomato","seed":"tomato_seed","harvest":"tomato","days":6,"seasons":["Summer","autumn"],"harvest_qty":2,"regrow":3}
        ]}"#,
        )
        .unwrap();
        let turnip = db.get("turnip").unwrap();
        assert_eq!((turnip.days_to_grow, turnip.harvest_qty, turnip.regrow_days), (4, 1, None));
        let tomato = db.get("tomato").unwrap();
        assert_eq!((tomato.harvest_qty, tomato.regrow_days, tomato.seasons.len()), (2, Some(3), 2));
        assert_eq!(db.for_seed("tomato_seed").unwrap().id, "tomato");
    }

    #[test]
    fn crop_mistakes_are_reported() {
        let bad = |body: &str| err(parse_crops(&format!(r#"{{"crops":[{body}]}}"#)));
        let base = r#""id":"c","name":"C","seed":"s","harvest":"h","days":3"#;
        assert!(bad(&format!("{{{base}}}")).contains("missing 'seasons'"));
        assert!(bad(&format!(r#"{{{base},"seasons":["fall"]}}"#)).contains("'fall' is not a season"));
        assert!(bad(&format!(r#"{{{base},"seasons":["spring","Spring"]}}"#)).contains("listed twice"));
        assert!(bad(&format!(r#"{{{base},"seasons":"spring"}}"#)).contains("must be a list of seasons"));
        assert!(bad(&format!(r#"{{{base},"seasons":[]}}"#)).contains("crops.json"), "an empty season list is refused by the crop rules");
        assert!(bad(r#"{"id":"c","name":"C","seed":"s","harvest":"h","days":"3","seasons":["spring"]}"#).contains("'days' must be a whole number"));
        assert!(bad(&format!(r#"{{{base},"seasons":["spring"],"regrow":9}}"#)).contains("crops.json"), "slower regrow than growth is refused");
    }

    const SPECIES: &str = r#"{"species":[
        {"id":"slime","name":"Slime","tameness":0.7,"favorite":"apple","product":"jelly",
         "fighter":{"hp":14,"attack":4,"defense":0,"speed":3}},
        {"id":"rock","name":"Rock","tameness":0.2,"favorite":"apple","product":"jelly"}
    ]}"#;

    #[test]
    fn species_are_read_and_checked_against_the_items() {
        let items = items();
        let db = parse_species(SPECIES, &items).unwrap();
        assert_eq!(db.get("slime").unwrap().fighter, Some((14, 4, 0, 3)));
        assert_eq!(db.get("rock").unwrap().fighter, None);
        assert!((db.get("slime").unwrap().tameness - 0.7).abs() < 1e-6);
        assert!(err(parse_species(&SPECIES.replace("jelly\",\n", "gold\",\n"), &items)).contains("unknown item 'gold'"));
        assert!(err(parse_species(&SPECIES.replace("0.7", "1.7"), &items)).contains("tameness"));
        assert!(err(parse_species(&SPECIES.replace("\"hp\":14", "\"hp\":0"), &items)).contains("'hp' must be at least 1"));
        assert!(err(parse_species(&SPECIES.replace("\"speed\":3", "\"spede\":3"), &items)).contains("unknown field 'spede'"));
        assert!(err(parse_species(&SPECIES.replace("\"tameness\":0.7,", ""), &items)).contains("missing 'tameness'"));
        assert!(err(parse_species(&SPECIES.replace("0.7", "\"high\""), &items)).contains("'tameness' must be a number"));
    }

    #[test]
    fn companion_abilities_are_read_and_checked() {
        let items = items();
        let with = |ability: &str| SPECIES.replace("\"speed\":3}}", &format!("\"speed\":3}},\"ability\":{ability}}}"));
        let ok = |ability: &str| parse_species(&with(ability), &items).unwrap().get("slime").unwrap().ability.clone().unwrap();
        let heal = ok(r#"{"name":"Soothe","kind":"heal","amount":8,"cooldown":3}"#);
        assert_eq!((heal.name.as_str(), heal.kind, heal.cooldown), ("Soothe", AbilityKind::Heal { amount: 8 }, 3));
        assert_eq!(ok(r#"{"name":"Dive","kind":"strike","percent":200,"cooldown":2}"#).kind, AbilityKind::Strike { percent: 200 });
        assert_eq!(ok(r#"{"name":"Cloud","kind":"sweep","percent":60,"cooldown":4}"#).kind, AbilityKind::Sweep { percent: 60 });
        assert!(parse_species(SPECIES, &items).unwrap().get("slime").unwrap().ability.is_none(), "abilities are optional");

        let e = |ability: &str| err(parse_species(&with(ability), &items));
        assert!(e(r#"{"name":"X","kind":"fireball","percent":9,"cooldown":3}"#).contains("not an ability kind"));
        assert!(e(r#"{"name":"X","kind":"heal","percent":9,"cooldown":3}"#).contains("a heal uses 'amount', not 'percent'"));
        assert!(e(r#"{"name":"X","kind":"strike","amount":9,"cooldown":3}"#).contains("a strike uses 'percent', not 'amount'"));
        assert!(e(r#"{"name":"X","kind":"heal","cooldown":3}"#).contains("missing 'amount'"));
        assert!(e(r#"{"name":"X","kind":"heal","amount":5}"#).contains("missing 'cooldown'"));
        assert!(e(r#"{"kind":"heal","amount":5,"cooldown":2}"#).contains("missing 'name'"));
        assert!(e(r#"{"name":"X","kind":"heal","amount":5,"cooldown":0}"#).contains("cooldown must be at least 1"));
        assert!(e(r#"{"name":"X","kind":"heal","amount":0,"cooldown":2}"#).contains("at least 1 HP"));
        assert!(e(r#"{"name":"X","kind":"sweep","percent":0,"cooldown":2}"#).contains("percent must be at least 1"));
        assert!(e(r#"{"name":"X","kind":"heal","amount":5,"cooldown":2,"power":1}"#).contains("unknown field 'power'"));
        // The rock can't fight, so it can't have a special move.
        let rock = SPECIES.replace("\"product\":\"jelly\"}\n", "\"product\":\"jelly\",\"ability\":{\"name\":\"X\",\"kind\":\"heal\",\"amount\":5,\"cooldown\":2}}\n");
        assert!(err(parse_species(&rock, &items)).contains("has an ability but cannot fight"));
    }

    const SKILLS: &str = r#"{"skills":[
        {"id":"farming","name":"Farming","max_level":10,
         "perk":{"what":"harvest","levels":[5,10]},
         "xp":{"till":1,"harvest":4}},
        {"id":"fishing","name":"Fishing"}
    ]}"#;

    #[test]
    fn skills_are_read_with_perks_and_rewards() {
        let db = parse_skills(SKILLS).unwrap();
        let f = db.get("farming").unwrap();
        assert_eq!((f.max_level, f.bonus(5), f.bonus(10), f.xp_for("harvest")), (10, 1, 2, Some(4)));
        let fish = db.get("fishing").unwrap();
        assert_eq!((fish.max_level, fish.perk.is_none(), fish.xp.len()), (10, true, 0), "perks, rewards and levels are optional");
    }

    #[test]
    fn skill_mistakes_are_reported() {
        let e = |from: &str, to: &str| err(parse_skills(&SKILLS.replace(from, to)));
        assert!(e("\"levels\":[5,10]", "\"levels\":[10,5]").contains("must rise"));
        assert!(e("\"levels\":[5,10]", "\"levels\":[5,11]").contains("between 2 and"));
        assert!(e("\"levels\":[5,10]", "\"levels\":[\"five\"]").contains("must be whole numbers"));
        assert!(e("\"levels\":[5,10]", "\"lvls\":[5]").contains("unknown field 'lvls'"));
        assert!(e("\"what\":\"harvest\",", "").contains("missing 'what'"));
        assert!(e("\"till\":1", "\"till\":-1").contains("xp for 'till' must be a whole number"));
        assert!(e("\"till\":1", "\"till\":1,\"till\":2").contains("listed twice"));
        assert!(e("\"xp\":{\"till\":1,\"harvest\":4}", "\"xp\":[1]").contains("'xp' must be an object"));
        assert!(e("\"max_level\":10", "\"max_level\":1").contains("maximum level"));
        assert!(e("\"id\":\"fishing\"", "\"id\":\"farming\"").contains("two skills are called 'farming'"));
        assert!(e("\"Farming\"", "7").contains("'name' must be text"));
        assert!(e("\"name\":\"Farming\",", "").contains("missing 'name'"));
        assert!(e("\"skills\"", "\"skils\"").contains("skills"));
    }

    const SHOPS: &str = r#"{"shops":[
        {"id":"general","name":"General Store","listings":[
            {"item":"seed","price":20,"seasons":["spring"]},
            {"item":"apple","price":8}
        ]},
        {"id":"empty","name":"Empty","listings":[]}
    ]}"#;

    #[test]
    fn shops_are_read_by_id() {
        let items = items();
        let db = parse_shops(SHOPS, &items).unwrap();
        assert_eq!(db.ids().collect::<Vec<_>>(), ["general", "empty"]);
        let general = db.get("general").unwrap();
        assert_eq!(general.name, "General Store");
        assert_eq!(general.stock(Season::Spring).len(), 2);
        assert_eq!(general.stock(Season::Winter).len(), 1);
        assert!(db.get("nowhere").is_none());
    }

    #[test]
    fn opening_hours_are_read_and_optional() {
        let items = items();
        let with = SHOPS.replace("\"name\":\"General Store\",", "\"name\":\"General Store\",\"hours\":{\"open\":\"8:00\",\"close\":\"18:30\",\"closed\":[\"Sunday\",\"monday\"]},");
        let db = parse_shops(&with, &items).unwrap();
        let hours = db.get("general").unwrap().hours().unwrap();
        assert_eq!(hours.text(), "8:00 AM to 6:30 PM, closed Monday and Sunday");
        assert!(db.get("empty").unwrap().hours().is_none(), "no hours means always open");
    }

    #[test]
    fn opening_hour_mistakes_are_reported() {
        let items = items();
        let with = |hours: &str| SHOPS.replace("\"name\":\"General Store\",", &format!("\"name\":\"General Store\",\"hours\":{hours},"));
        let e = |hours: &str| err(parse_shops(&with(hours), &items));
        assert!(e(r#"{"open":"8am","close":"18:00"}"#).contains("must be a time"));
        assert!(e(r#"{"open":"08:60","close":"18:00"}"#).contains("must be a time"));
        assert!(e(r#"{"open":"08:00","close":"24:30"}"#).contains("must be a time"));
        assert!(e(r#"{"open":"18:00","close":"08:00"}"#).contains("make no sense"));
        assert!(e(r#"{"open":"08:00","close":"08:00"}"#).contains("make no sense"));
        assert!(e(r#"{"open":"08:00"}"#).contains("missing 'close'"));
        assert!(e(r#"{"open":"08:00","close":"18:00","closd":[]}"#).contains("unknown field 'closd'"));
        assert!(e(r#"{"open":"08:00","close":"18:00","closed":["someday"]}"#).contains("not a weekday"));
        assert!(e(r#"{"open":"08:00","close":"18:00","closed":["sunday","Sunday"]}"#).contains("listed twice"));
        assert!(e(r#"{"open":"08:00","close":"18:00","closed":"sunday"}"#).contains("must be a list"));
        assert!(parse_shops(&with(r#"{"open":"08:00","close":"24:00"}"#), &items).is_ok(), "closing at midnight is allowed");
    }

    #[test]
    fn shop_mistakes_are_reported() {
        let items = items();
        assert!(err(parse_shops(&SHOPS.replace("\"apple\"", "\"sword\""), &items)).contains("unknown item 'sword'"));
        assert!(err(parse_shops(&SHOPS.replace("\"price\":8", "\"price\":0"), &items)).contains("for nothing"));
        assert!(err(parse_shops(&SHOPS.replace("\"id\":\"empty\"", "\"id\":\"general\""), &items)).contains("two shops are called 'general'"));
        assert!(err(parse_shops(&SHOPS.replace("\"price\":8", "\"cost\":8"), &items)).contains("unknown field 'cost'"));
        assert!(err(parse_shops(&SHOPS.replace("\"price\":8", "\"prise\":1"), &items)).contains("unknown field"));
        assert!(err(parse_shops(&SHOPS.replace("[\"spring\"]", "[\"monsoon\"]"), &items)).contains("not a season"));
        assert!(err(parse_shops(&SHOPS.replace(",\"listings\":[]", ""), &items)).contains("missing 'listings'"));
    }

    const ENEMIES: &str = r##"{
        "palette": { "g": "#59cc59", "k": "#0d0d14" },
        "enemies": [
            { "id": "blob", "name": "Blob", "hp": 10, "attack": 4, "defense": 1, "speed": 3, "xp": 6,
              "art": ["....", ".gg.", ".gk.", "...."] },
            { "id": "dot", "name": "Dot", "hp": 1, "attack": 0, "defense": 0, "speed": 1, "xp": 1,
              "art": ["....", "....", "..k.", "...."] }
        ]
    }"##;

    #[test]
    fn enemies_and_their_palette_are_read() {
        let data = parse_enemies(ENEMIES).unwrap();
        assert_eq!(data.enemies.len(), 2);
        let blob = data.get("blob").unwrap();
        assert_eq!((blob.max_hp, blob.attack, blob.defense, blob.speed, blob.xp), (10, 4, 1, 3, 6));
        assert_eq!(blob.art, ["....", ".gg.", ".gk.", "...."]);
        assert_eq!(data.colour('g'), Some([0x59, 0xcc, 0x59]));
        assert_eq!(data.colour('x'), None);
        assert!(data.get("ghost").is_none());
    }

    #[test]
    fn enemy_mistakes_are_reported() {
        let bad = |from: &str, to: &str| {
            assert!(ENEMIES.contains(from), "test setup: '{from}' not in the sample");
            err(parse_enemies(&ENEMIES.replace(from, to)))
        };
        assert!(bad("#59cc59", "green").contains("is not a colour"));
        assert!(bad("#59cc59", "#59cc5").contains("is not a colour"));
        assert!(bad(r##""k": "#0d0d14""##, r##""kk": "#0d0d14""##).contains("single character"));
        assert!(bad(r##""k": "#0d0d14""##, r##"".": "#0d0d14""##).contains("can't be used"));
        assert!(bad(r#""hp": 10"#, r#""hp": 0"#).contains("'hp' must be at least 1"));
        assert!(bad(r#""id": "dot""#, r#""id": "blob""#).contains("two enemies are called 'blob'"));
        assert!(bad(r#""id": "dot""#, r#""id": "Dot!""#).contains("lowercase"));
        assert!(bad(r#"".gg.""#, r#"".gg""#).contains("must be square"));
        assert!(bad(r#"".gg.""#, r#"".gz.""#).contains("'z', which is not in the palette"));
        assert!(bad(r#""..k.""#, r#""....""#).contains("art is empty"));
        assert!(bad(r#""speed": 3"#, r#""sped": 3"#).contains("unknown field 'sped'"));
        assert!(bad(r#""xp": 6,"#, "").contains("missing 'xp'"));
        assert!(bad(r#""palette""#, r#""colours""#).contains("unknown field 'colours'"));
        let mixed = ENEMIES.replace(r#"["....", "....", "..k.", "...."]"#, r#"["..", ".k"]"#);
        assert!(err(parse_enemies(&mixed)).contains("same size"));
    }

    const QUESTS: &str = r#"{ "quests": [
        { "id": "slimes", "name": "Slimes", "description": "d", "offer": "o", "progress": "p", "done": "x",
          "objectives": [ { "kind": "defeat", "target": "slime", "count": 3 } ],
          "reward": { "gold": 40, "xp": 15, "items": [ { "item": "potion", "qty": 2 } ] } },
        { "id": "herbs", "name": "Herbs", "description": "d", "offer": "o", "progress": "p", "done": "x",
          "requires": "slimes", "objectives": [ { "kind": "bring", "target": "mushroom" } ] }
    ] }"#;

    #[test]
    fn quests_are_read_with_objectives_and_rewards() {
        let db = parse_quests(QUESTS).unwrap();
        assert_eq!(db.len(), 2);
        let q = db.get("slimes").unwrap();
        assert_eq!((q.objectives[0].kind, q.objectives[0].count), (Kind::Defeat, 3));
        assert_eq!((q.reward.gold, q.reward.xp), (40, 15));
        assert_eq!(q.reward.items, vec![("potion".to_string(), 2)]);
        let h = db.get("herbs").unwrap();
        assert_eq!(h.requires.as_deref(), Some("slimes"));
        assert_eq!(h.objectives[0].count, 1, "count defaults to 1");
        assert_eq!(h.reward, Default::default());
    }

    #[test]
    fn bad_quest_files_say_where() {
        let bad = |from: &str, to: &str| match parse_quests(&QUESTS.replace(from, to)) {
            Ok(_) => panic!("should fail: {to}"),
            Err(e) => e.0,
        };
        assert!(bad(r#""kind": "defeat""#, r#""kind": "dance""#).contains("not an objective kind"));
        assert!(bad(r#""count": 3"#, r#""count": 0"#).contains("count of 0"));
        assert!(bad(r#""gold": 40"#, r#""golds": 40"#).contains("unknown field 'golds'"));
        assert!(bad(r#""requires": "slimes""#, r#""requires": "nope""#).contains("nope"));
        assert!(bad(r#""name": "Herbs""#, r#""name": 5"#).contains("'name' must be text"));
        assert!(parse_quests("{}").is_err());
    }

    #[test]
    fn gear_is_read_from_items() {
        let db = parse_items(r#"{ "items": [
            { "id": "sword", "name": "Sword", "equip": { "slot": "weapon", "attack": 3, "speed": 1 } },
            { "id": "apple", "name": "Apple" } ] }"#).unwrap();
        let sword = db.get("sword").unwrap();
        let equip = sword.equip.unwrap();
        assert_eq!(equip.slot, Slot::Weapon);
        assert_eq!((equip.bonus.attack, equip.bonus.speed, equip.bonus.defense), (3, 1, 0));
        assert_eq!(sword.max_stack, 1, "gear never stacks");
        assert_eq!(db.get("apple").unwrap().equip, None);
        assert_eq!(db.get("apple").unwrap().max_stack, 99);
    }

    #[test]
    fn bad_gear_says_where() {
        let bad = |equip: &str, extra: &str| match parse_items(&format!(
            r#"{{ "items": [ {{ "id": "g", "name": "G" {extra}, "equip": {equip} }} ] }}"#
        )) {
            Ok(_) => panic!("should fail: {equip}"),
            Err(e) => e.0,
        };
        assert!(bad(r#"{ "slot": "boots", "attack": 1 }"#, "").contains("not a gear slot"));
        assert!(bad(r#"{ "slot": "weapon" }"#, "").contains("must add something"));
        assert!(bad(r#"{ "slot": "weapon", "attack": 1, "luck": 2 }"#, "").contains("unknown field 'luck'"));
        assert!(bad(r#"{ "slot": "weapon", "attack": 1 }"#, r#", "max_stack": 5"#).contains("can't stack"));
    }

    #[test]
    fn recipes_are_read_and_checked() {
        let db = parse_recipes(r#"{"recipes":[{"id":"stew","name":"Stew","station":"bench","inputs":[{"item":"apple","qty":2},{"item":"jelly"}],"output":{"item":"seed"}}]}"#, &items()).unwrap();
        let r = db.get("stew").unwrap();
        assert_eq!(r.inputs, [("apple".to_string(), 2), ("jelly".to_string(), 1)]);
        assert_eq!((r.output.as_str(), r.qty), ("seed", 1));
        let bad = |body: &str| err(parse_recipes(&format!(r#"{{"recipes":[{body}]}}"#), &items()));
        assert!(bad(r#"{"id":"x","name":"X","station":"b","inputs":[{"item":"ghost"}],"output":{"item":"seed"}}"#).contains("unknown ingredient 'ghost'"));
        assert!(bad(r#"{"id":"x","name":"X","station":"b","inputs":[{"item":"apple"}]}"#).contains("missing 'output'"));
        assert!(bad(r#"{"id":"x","name":"X","station":"b","inputs":[{"item":"apple","qtty":1}],"output":{"item":"seed"}}"#).contains("unknown field 'qtty'"));
        assert!(bad(r#"{"id":"x","name":"X","inputs":[{"item":"apple"}],"output":{"item":"seed"}}"#).contains("missing 'station'"));
    }
}

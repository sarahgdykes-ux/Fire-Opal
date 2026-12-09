//! The game's quests, read from `assets/data/quests.json`, and what the
//! people who give them say. The file sets what each quest asks for and
//! pays; this module checks the targets exist and turns a quest's state
//! into the conversation to have.

use engine_rpg::quests::ANY;
use engine_rpg::{Inventory, ItemDb, Node, ObjectiveKind, QuestDb, QuestDef, QuestLog, QuestStatus, Script, SpeciesDb};

use crate::enemies;

/// Checks every target and reward item in `db` exists in the game.
pub fn validate(db: &QuestDb, items: &ItemDb, species: &SpeciesDb) -> Result<(), String> {
    for q in db.iter() {
        for o in &q.objectives {
            let known = o.target == ANY
                || match o.kind {
                    ObjectiveKind::Defeat => enemies::kind(&o.target).is_some(),
                    ObjectiveKind::Harvest | ObjectiveKind::Bring => items.get(&o.target).is_some(),
                    ObjectiveKind::Tame => species.get(&o.target).is_some(),
                };
            if !known {
                return Err(format!("quests.json: quest '{}' asks to {} '{}', which isn't in the game", q.id, o.kind.name(), o.target));
            }
        }
        for (item, _) in &q.reward.items {
            if items.get(item).is_none() {
                return Err(format!("quests.json: quest '{}' rewards unknown item '{item}'", q.id));
            }
        }
    }
    Ok(())
}

/// The quests, read from `assets/data/quests.json`.
#[cfg(test)]
pub fn quest_db(items: &ItemDb, species: &SpeciesDb) -> QuestDb {
    try_quest_db(items, species).unwrap_or_else(|e| panic!("{e}"))
}

/// Like [`quest_db`], but says what is wrong instead of stopping the game.
pub fn try_quest_db(items: &ItemDb, species: &SpeciesDb) -> Result<QuestDb, String> {
    let text = crate::source::text("data/quests.json", include_str!("../assets/data/quests.json"))?;
    let db = engine_rpg::parse_quests(&text).map_err(|e| e.to_string())?;
    validate(&db, items, species)?;
    Ok(db)
}

/// One line describing an objective and how far along it is, e.g.
/// "Defeat Slime  1/2".
pub fn objective_line(kind: ObjectiveKind, target: &str, have: u32, need: u32, items: &ItemDb, species: &SpeciesDb) -> String {
    let item = |id: &str| items.get(id).map_or_else(|| id.to_string(), |d| d.name.clone());
    let what = match (kind, target) {
        (ObjectiveKind::Defeat, ANY) => "Defeat any enemy".to_string(),
        (ObjectiveKind::Defeat, id) => format!("Defeat {}", enemies::kind(id).map_or(id, |k| k.name)),
        (ObjectiveKind::Harvest, ANY) => "Harvest any crop".to_string(),
        (ObjectiveKind::Harvest, id) => format!("Harvest {}", item(id)),
        (ObjectiveKind::Tame, ANY) => "Tame any creature".to_string(),
        (ObjectiveKind::Tame, id) => format!("Tame {}", species.get(id).map_or(id.to_string(), |s| s.name.clone())),
        (ObjectiveKind::Bring, id) => format!("Bring {}", item(id)),
    };
    format!("{what}  {have}/{need}")
}

/// The reward as a short sentence fragment: "40 gold, 15 XP, Potion x2".
pub fn reward_text(def: &QuestDef, items: &ItemDb) -> String {
    let mut parts = Vec::new();
    if def.reward.gold > 0 {
        parts.push(format!("{} gold", def.reward.gold));
    }
    if def.reward.xp > 0 {
        parts.push(format!("{} XP", def.reward.xp));
    }
    for (item, qty) in &def.reward.items {
        parts.push(format!("{} x{qty}", items.get(item).map_or(item.as_str(), |d| d.name.as_str())));
    }
    parts.join(", ")
}

/// Whether the bag could take `def`'s reward after handing over the items it
/// asks to bring.
pub fn bag_has_room(def: &QuestDef, inventory: &Inventory, items: &ItemDb) -> bool {
    let mut bag = inventory.clone();
    for o in def.objectives.iter().filter(|o| o.kind == ObjectiveKind::Bring) {
        bag.remove(&o.target, o.count);
    }
    def.reward.items.iter().all(|(item, qty)| bag.add(items, item, *qty) == Ok(0))
}

/// Pages for a node chain: `text` split at blank lines, ids `"0"`, `"1"`...
/// Returns the nodes and the id of the last one (not yet linked onward).
fn pages(speaker: &str, text: &str) -> Vec<Node> {
    let normalized = text.replace("\r\n", "\n");
    let texts: Vec<&str> = normalized.split("\n\n").map(str::trim).filter(|p| !p.is_empty()).collect();
    let texts = if texts.is_empty() { vec!["..."] } else { texts };
    texts
        .iter()
        .enumerate()
        .map(|(i, t)| {
            let node = Node::say(&i.to_string(), speaker, t);
            if i + 1 < texts.len() {
                node.then(&(i + 1).to_string())
            } else {
                node
            }
        })
        .collect()
}

/// What a quest-giver has to say right now, or `None` when there is nothing
/// quest-related and they should talk as usual. A finished quest comes first
/// (handing it in), then a quest to offer, then a reminder of one under way.
///
/// The script reports `quest_start:ID` when the player accepts and
/// `quest_done:ID` when a quest is handed in; the game does the rest.
pub fn script_for(speaker: &str, quest_ids: &[String], db: &QuestDb, log: &QuestLog, inventory: &Inventory, items: &ItemDb) -> Option<Script> {
    let in_bag = |item: &str| inventory.count(item);
    let defs: Vec<&QuestDef> = quest_ids.iter().filter_map(|id| db.get(id)).collect();
    let status = |d: &QuestDef| log.status(db, &d.id);

    if let Some(def) = defs.iter().find(|d| log.is_ready(db, &d.id, in_bag)) {
        if !bag_has_room(def, inventory, items) {
            return Script::from_pages(speaker, "You have done it! But your bag is too full to carry my thanks.\n\nCome back when you have made some room.").ok();
        }
        let mut nodes = pages(speaker, &def.done);
        nodes[0].event = Some(format!("quest_done:{}", def.id));
        return Script::new(nodes).ok();
    }
    if let Some(def) = defs.iter().find(|d| status(d) == QuestStatus::Available) {
        let mut nodes = pages(speaker, &def.offer);
        let last = nodes.len() - 1;
        nodes[last] = nodes[last].clone().choice("I'll do it.", Some("accepted")).choice("Not right now.", None);
        nodes.push(Node::say("accepted", speaker, "Splendid! Come back and tell me when it is done.").with_event(&format!("quest_start:{}", def.id)));
        return Script::new(nodes).ok();
    }
    if let Some(def) = defs.iter().find(|d| status(d) == QuestStatus::Active) {
        return Script::new(pages(speaker, &def.progress)).ok();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{creatures::species_db, items::item_db};

    fn setup() -> (ItemDb, SpeciesDb, QuestDb) {
        let items = item_db();
        let species = species_db(&items);
        let db = quest_db(&items, &species);
        (items, species, db)
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn the_bundled_quests_are_valid() {
        let (items, species, db) = setup();
        assert!(db.len() >= 4);
        validate(&db, &items, &species).unwrap();
    }

    #[test]
    fn unknown_targets_and_rewards_are_refused() {
        let (items, species, _) = setup();
        let one = |kind, target: &str, reward: &str| {
            QuestDb::new(vec![QuestDef::new("q", "Q").objective(kind, target, 1).reward(0, 0, &[(reward, 1)])]).unwrap()
        };
        assert!(validate(&one(ObjectiveKind::Defeat, "dragon", "potion"), &items, &species).is_err());
        assert!(validate(&one(ObjectiveKind::Bring, "unobtainium", "potion"), &items, &species).is_err());
        assert!(validate(&one(ObjectiveKind::Tame, "dragon", "potion"), &items, &species).is_err());
        assert!(validate(&one(ObjectiveKind::Defeat, "slime", "gold_bar"), &items, &species).is_err());
        assert!(validate(&one(ObjectiveKind::Defeat, "slime", "potion"), &items, &species).is_ok());
        assert!(validate(&one(ObjectiveKind::Harvest, "*", "potion"), &items, &species).is_ok());
    }

    #[test]
    fn objectives_read_well() {
        let (items, species, _) = setup();
        assert_eq!(objective_line(ObjectiveKind::Defeat, "slime", 1, 2, &items, &species), "Defeat Slime  1/2");
        assert_eq!(objective_line(ObjectiveKind::Bring, "mushroom", 0, 2, &items, &species), "Bring Mushroom  0/2");
        assert_eq!(objective_line(ObjectiveKind::Tame, "*", 0, 1, &items, &species), "Tame any creature  0/1");
        assert_eq!(objective_line(ObjectiveKind::Harvest, "*", 2, 3, &items, &species), "Harvest any crop  2/3");
    }

    #[test]
    fn a_giver_offers_then_reminds_then_takes_the_hand_in() {
        let (items, _, db) = setup();
        let bag = Inventory::new(8);
        let mut log = QuestLog::new();
        let elder = ids(&["slime_trouble", "first_harvest"]);
        let say = |log: &QuestLog, bag: &Inventory| script_for("Elder", &elder, &db, log, bag, &items);

        // Offer: the first quest, with accept and decline choices.
        let offer = say(&log, &bag).expect("something to offer");
        let last = (0..offer.len()).map(|i| i.to_string()).filter_map(|id| offer.node(&id)).last().unwrap();
        assert_eq!(last.choices.len(), 2);
        assert_eq!(offer.node("accepted").unwrap().event.as_deref(), Some("quest_start:slime_trouble"));

        // Under way: a reminder with no events.
        log.accept(&db, "slime_trouble").unwrap();
        let remind = say(&log, &bag).expect("a reminder");
        assert!(remind.node("0").unwrap().event.is_none());

        // Ready: the hand-in reports the quest.
        log.record(&db, ObjectiveKind::Defeat, "slime", 2);
        let done = say(&log, &bag).unwrap();
        assert_eq!(done.node("0").unwrap().event.as_deref(), Some("quest_done:slime_trouble"));

        // Everything done or locked: nothing to say.
        log.complete(&db, "slime_trouble", |_| 0).unwrap();
        log.accept(&db, "first_harvest").unwrap();
        assert!(say(&log, &bag).is_some(), "a reminder while it is under way");
        log.record(&db, ObjectiveKind::Harvest, "turnip", 3);
        log.complete(&db, "first_harvest", |_| 0).unwrap();
        assert!(say(&log, &bag).is_none());
    }

    #[test]
    fn a_full_bag_delays_the_hand_in() {
        let (items, _, db) = setup();
        let mut log = QuestLog::new();
        log.accept(&db, "slime_trouble").unwrap();
        log.record(&db, ObjectiveKind::Defeat, "slime", 2);
        let mut bag = Inventory::new(1);
        bag.add(&items, "apple", 1).unwrap(); // the only slot, and potions need their own
        let script = script_for("Elder", &ids(&["slime_trouble"]), &db, &log, &bag, &items).unwrap();
        assert!(script.node("0").unwrap().event.is_none(), "no reward while the bag is full");
        assert!(script.node("0").unwrap().text.contains("too full"));
    }

    #[test]
    fn bring_quests_count_what_is_in_the_bag() {
        let (items, _, db) = setup();
        let mut log = QuestLog::new();
        let forager = ids(&["foragers_basket"]);
        log.accept(&db, "foragers_basket").unwrap();
        let mut bag = Inventory::new(8);
        bag.add(&items, "mushroom", 2).unwrap();
        let remind = script_for("Forager", &forager, &db, &log, &bag, &items).unwrap();
        assert!(remind.node("0").unwrap().event.is_none());
        bag.add(&items, "berry", 2).unwrap();
        let done = script_for("Forager", &forager, &db, &log, &bag, &items).unwrap();
        assert_eq!(done.node("0").unwrap().event.as_deref(), Some("quest_done:foragers_basket"));
    }

    #[test]
    fn rewards_read_as_a_sentence_fragment() {
        let (items, _, db) = setup();
        assert_eq!(reward_text(db.get("slime_trouble").unwrap(), &items), "40 gold, 15 XP, Wooden Sword x1, Potion x2");
    }
}

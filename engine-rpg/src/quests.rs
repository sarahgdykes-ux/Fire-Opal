//! Quests: what they ask for, where the player stands in each, and the
//! rewards. Pure logic: it knows nothing about NPCs, dialogue or drawing,
//! only that things happen ([`QuestLog::record`]) and what the bag holds.
//!
//! A quest is *locked* until the quest it `requires` is done, then
//! *available*, *active* once accepted, and *done* once handed in. Kill, harvest
//! and tame objectives count events that happen while the quest is active;
//! "bring" objectives look at the bag when asked (and the game takes the
//! items at hand-in).

use std::fmt;

use crate::save::{SaveData, SaveError};

/// A target that matches anything: "harvest any crop", "tame any creature".
pub const ANY: &str = "*";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Defeat an enemy kind.
    Defeat,
    /// Harvest a crop (the item you get).
    Harvest,
    /// Tame a creature species.
    Tame,
    /// Have items in the bag; they are handed over on completion.
    Bring,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Defeat => "defeat",
            Kind::Harvest => "harvest",
            Kind::Tame => "tame",
            Kind::Bring => "bring",
        }
    }

    pub fn from_name(name: &str) -> Option<Kind> {
        [Kind::Defeat, Kind::Harvest, Kind::Tame, Kind::Bring].into_iter().find(|k| k.name() == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Objective {
    pub kind: Kind,
    /// An enemy id, an item id (harvest, bring) or a species id; `"*"`
    /// matches any (except for bring).
    pub target: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Reward {
    pub gold: u32,
    pub xp: u32,
    pub items: Vec<(String, u32)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestDef {
    pub id: String,
    pub name: String,
    /// Shown in the quest log.
    pub description: String,
    /// What the giver says when offering it, when reminding, and when it is handed in.
    pub offer: String,
    pub progress: String,
    pub done: String,
    pub requires: Option<String>,
    pub objectives: Vec<Objective>,
    pub reward: Reward,
}

impl QuestDef {
    pub fn new(id: &str, name: &str) -> Self {
        Self {
            id: id.to_string(),
            name: name.to_string(),
            description: String::new(),
            offer: String::new(),
            progress: String::new(),
            done: String::new(),
            requires: None,
            objectives: Vec::new(),
            reward: Reward::default(),
        }
    }

    pub fn with_text(mut self, description: &str, offer: &str, progress: &str, done: &str) -> Self {
        self.description = description.to_string();
        self.offer = offer.to_string();
        self.progress = progress.to_string();
        self.done = done.to_string();
        self
    }

    pub fn requiring(mut self, quest: &str) -> Self {
        self.requires = Some(quest.to_string());
        self
    }

    pub fn objective(mut self, kind: Kind, target: &str, count: u32) -> Self {
        self.objectives.push(Objective { kind, target: target.to_string(), count });
        self
    }

    pub fn reward(mut self, gold: u32, xp: u32, items: &[(&str, u32)]) -> Self {
        self.reward = Reward { gold, xp, items: items.iter().map(|(i, n)| (i.to_string(), *n)).collect() };
        self
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestError(pub String);

impl fmt::Display for QuestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for QuestError {}

fn err<T>(message: String) -> Result<T, QuestError> {
    Err(QuestError(message))
}

/// A checked list of quests.
#[derive(Debug, Clone)]
pub struct QuestDb {
    quests: Vec<QuestDef>,
}

impl QuestDb {
    /// Checks the quests: unique ids made of lowercase letters, digits and
    /// `_`; a name; at least one objective, each with a target and a count of
    /// at least 1; and a `requires` that names an *earlier* quest (so quests
    /// can never wait on each other in a circle).
    pub fn new(quests: Vec<QuestDef>) -> Result<QuestDb, QuestError> {
        for (i, q) in quests.iter().enumerate() {
            let valid_id = !q.id.is_empty() && q.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
            if !valid_id {
                return err(format!("quest id '{}' must be lowercase letters, digits and '_'", q.id));
            }
            if quests[..i].iter().any(|o| o.id == q.id) {
                return err(format!("two quests are called '{}'", q.id));
            }
            if q.name.trim().is_empty() {
                return err(format!("quest '{}' has no name", q.id));
            }
            if q.objectives.is_empty() {
                return err(format!("quest '{}' has no objectives", q.id));
            }
            for o in &q.objectives {
                if o.target.trim().is_empty() || o.count == 0 {
                    return err(format!("quest '{}' has an objective with no target or a count of 0", q.id));
                }
                if o.kind == Kind::Bring && o.target == ANY {
                    return err(format!("quest '{}': you can't bring '*' (name the item)", q.id));
                }
            }
            if let Some(r) = &q.requires {
                if !quests[..i].iter().any(|o| &o.id == r) {
                    return err(format!("quest '{}' requires '{r}', which must be listed before it", q.id));
                }
            }
            for (item, qty) in &q.reward.items {
                if item.trim().is_empty() || *qty == 0 {
                    return err(format!("quest '{}' has a reward item with no name or a quantity of 0", q.id));
                }
            }
        }
        Ok(QuestDb { quests })
    }

    pub fn get(&self, id: &str) -> Option<&QuestDef> {
        self.quests.iter().find(|q| q.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &QuestDef> {
        self.quests.iter()
    }

    pub fn len(&self) -> usize {
        self.quests.len()
    }

    pub fn is_empty(&self) -> bool {
        self.quests.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuestStatus {
    /// Waiting for an earlier quest to be done.
    Locked,
    /// Can be accepted.
    Available,
    Active,
    Done,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum State {
    Active(Vec<u32>),
    Done,
}

/// Where the player stands in each quest.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuestLog {
    started: Vec<(String, State)>,
}

impl QuestLog {
    pub fn new() -> Self {
        Self::default()
    }

    fn state(&self, id: &str) -> Option<&State> {
        self.started.iter().find(|(q, _)| q == id).map(|(_, s)| s)
    }

    pub fn status(&self, db: &QuestDb, id: &str) -> QuestStatus {
        match self.state(id) {
            Some(State::Active(_)) => QuestStatus::Active,
            Some(State::Done) => QuestStatus::Done,
            None => match db.get(id).and_then(|q| q.requires.as_deref()) {
                Some(r) if self.status(db, r) != QuestStatus::Done => QuestStatus::Locked,
                _ => QuestStatus::Available,
            },
        }
    }

    /// Accepts an available quest.
    pub fn accept(&mut self, db: &QuestDb, id: &str) -> Result<(), QuestError> {
        let Some(def) = db.get(id) else {
            return err(format!("there is no quest '{id}'"));
        };
        match self.status(db, id) {
            QuestStatus::Available => {
                self.started.push((id.to_string(), State::Active(vec![0; def.objectives.len()])));
                Ok(())
            }
            QuestStatus::Locked => err(format!("'{}' is not available yet", def.name)),
            QuestStatus::Active => err(format!("'{}' is already under way", def.name)),
            QuestStatus::Done => err(format!("'{}' is already done", def.name)),
        }
    }

    /// Something happened: `count` of `target` were defeated, harvested or
    /// tamed. Counts toward every active quest asking for it (never past
    /// what it asks); returns the ids of the quests it moved forward.
    pub fn record(&mut self, db: &QuestDb, kind: Kind, target: &str, count: u32) -> Vec<String> {
        let mut moved = Vec::new();
        if kind == Kind::Bring {
            return moved;
        }
        for (id, state) in &mut self.started {
            let (State::Active(progress), Some(def)) = (state, db.get(id)) else {
                continue;
            };
            let mut changed = false;
            for (o, have) in def.objectives.iter().zip(progress.iter_mut()) {
                if o.kind == kind && (o.target == ANY || o.target == target) && *have < o.count {
                    *have = have.saturating_add(count).min(o.count);
                    changed = true;
                }
            }
            if changed {
                moved.push(id.clone());
            }
        }
        moved
    }

    /// `(have, need)` for each objective of `id`. Bring objectives look at
    /// the bag through `in_bag`; the others at what was recorded. A quest
    /// that isn't active has nothing counted.
    pub fn progress(&self, db: &QuestDb, id: &str, in_bag: impl Fn(&str) -> u32) -> Vec<(u32, u32)> {
        let Some(def) = db.get(id) else {
            return Vec::new();
        };
        let counted = match self.state(id) {
            Some(State::Active(p)) => Some(p),
            _ => None,
        };
        def.objectives
            .iter()
            .enumerate()
            .map(|(i, o)| {
                let have = match (o.kind, counted) {
                    (Kind::Bring, Some(_)) => in_bag(&o.target),
                    (_, Some(p)) => p[i],
                    _ => 0,
                };
                (have.min(o.count), o.count)
            })
            .collect()
    }

    /// Whether `id` is active and every objective is met.
    pub fn is_ready(&self, db: &QuestDb, id: &str, in_bag: impl Fn(&str) -> u32) -> bool {
        self.status(db, id) == QuestStatus::Active && self.progress(db, id, in_bag).iter().all(|(have, need)| have >= need)
    }

    /// Hands in a ready quest: marks it done and returns the reward. The
    /// game takes the "bring" items and gives the reward; check the bag has
    /// room *before* calling this.
    pub fn complete(&mut self, db: &QuestDb, id: &str, in_bag: impl Fn(&str) -> u32) -> Result<Reward, QuestError> {
        if !self.is_ready(db, id, in_bag) {
            return err(format!("'{id}' is not ready to hand in"));
        }
        let reward = db.get(id).map(|q| q.reward.clone()).unwrap_or_default();
        if let Some(entry) = self.started.iter_mut().find(|(q, _)| q == id) {
            entry.1 = State::Done;
        }
        Ok(reward)
    }

    /// The quests under way, in the order they were accepted.
    pub fn active(&self) -> Vec<&str> {
        self.started.iter().filter(|(_, s)| matches!(s, State::Active(_))).map(|(id, _)| id.as_str()).collect()
    }

    pub fn done_count(&self) -> usize {
        self.started.iter().filter(|(_, s)| matches!(s, State::Done)).count()
    }

    /// Writes `quest.<id>` as `done` or `active:` and the progress of each objective.
    pub fn save_into(&self, data: &mut SaveData) -> Result<(), SaveError> {
        for (id, state) in &self.started {
            let value = match state {
                State::Done => "done".to_string(),
                State::Active(p) => format!("active:{}", p.iter().map(u32::to_string).collect::<Vec<_>>().join(",")),
            };
            data.set(&format!("quest.{id}"), value)?;
        }
        Ok(())
    }

    /// Reads what [`save_into`](Self::save_into) wrote. Saves from before
    /// quests have none and start with an empty log; an unknown quest, a
    /// quest started without its prerequisite, or progress that doesn't fit
    /// the quest is an error.
    pub fn load_from(data: &SaveData, db: &QuestDb) -> Result<QuestLog, SaveError> {
        let bad = |m: String| Err(SaveError(m));
        let mut log = QuestLog::new();
        // Saved in the database's order, so a prerequisite is checked first.
        for def in db.iter() {
            let key = format!("quest.{}", def.id);
            let Some(value) = data.get(&key) else { continue };
            let state = if value == "done" {
                State::Done
            } else if let Some(list) = value.strip_prefix("active:") {
                let progress: Result<Vec<u32>, _> = list.split(',').map(str::parse).collect();
                let Ok(progress) = progress else {
                    return bad(format!("'{key}' has bad progress '{value}'"));
                };
                if progress.len() != def.objectives.len() {
                    return bad(format!("'{key}' has {} counts for {} objectives", progress.len(), def.objectives.len()));
                }
                for (have, o) in progress.iter().zip(&def.objectives) {
                    let limit = if o.kind == Kind::Bring { 0 } else { o.count };
                    if *have > limit {
                        return bad(format!("'{key}' counts {have} of something that needs {}", o.count));
                    }
                }
                State::Active(progress)
            } else {
                return bad(format!("'{key}' should be 'done' or 'active:...', got '{value}'"));
            };
            if let Some(r) = &def.requires {
                if !matches!(log.state(r), Some(State::Done)) {
                    return bad(format!("'{key}' was started before its prerequisite '{r}' was done"));
                }
            }
            log.started.push((def.id.clone(), state));
        }
        for key in data.keys_with_prefix("quest.") {
            if db.get(&key["quest.".len()..]).is_none() {
                return bad(format!("'{key}' is not a quest in the game"));
            }
        }
        Ok(log)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> QuestDb {
        QuestDb::new(vec![
            QuestDef::new("slimes", "Slimes")
                .with_text("Clear the slimes.", "Please!", "Still some left.", "Thanks!")
                .objective(Kind::Defeat, "slime", 3)
                .reward(40, 15, &[("potion", 2)]),
            QuestDef::new("herbs", "Herbs")
                .requiring("slimes")
                .objective(Kind::Bring, "mushroom", 2)
                .objective(Kind::Harvest, "turnip", 1),
        ])
        .unwrap()
    }

    fn bag(mushrooms: u32) -> impl Fn(&str) -> u32 {
        move |item| if item == "mushroom" { mushrooms } else { 0 }
    }

    #[test]
    fn quests_unlock_in_order() {
        let (db, mut log) = (db(), QuestLog::new());
        assert_eq!(log.status(&db, "slimes"), QuestStatus::Available);
        assert_eq!(log.status(&db, "herbs"), QuestStatus::Locked);
        assert!(log.accept(&db, "herbs").is_err());
        log.accept(&db, "slimes").unwrap();
        assert_eq!(log.status(&db, "slimes"), QuestStatus::Active);
        assert!(log.accept(&db, "slimes").is_err(), "not twice");
        for _ in 0..3 {
            log.record(&db, Kind::Defeat, "slime", 1);
        }
        log.complete(&db, "slimes", bag(0)).unwrap();
        assert_eq!(log.status(&db, "slimes"), QuestStatus::Done);
        assert_eq!(log.status(&db, "herbs"), QuestStatus::Available);
        assert!(log.accept(&db, "slimes").is_err(), "done quests stay done");
    }

    #[test]
    fn only_active_quests_count_events_and_never_past_the_goal() {
        let (db, mut log) = (db(), QuestLog::new());
        assert!(log.record(&db, Kind::Defeat, "slime", 1).is_empty(), "before accepting nothing counts");
        log.accept(&db, "slimes").unwrap();
        assert!(log.record(&db, Kind::Defeat, "bat", 1).is_empty(), "other targets don't");
        assert!(log.record(&db, Kind::Harvest, "slime", 1).is_empty(), "nor other kinds");
        assert_eq!(log.record(&db, Kind::Defeat, "slime", 2), vec!["slimes"]);
        log.record(&db, Kind::Defeat, "slime", 50);
        assert_eq!(log.progress(&db, "slimes", bag(0)), vec![(3, 3)]);
    }

    #[test]
    fn bring_objectives_read_the_bag() {
        let (db, mut log) = (db(), QuestLog::new());
        log.accept(&db, "slimes").unwrap();
        log.record(&db, Kind::Defeat, "slime", 3);
        log.complete(&db, "slimes", bag(0)).unwrap();
        log.accept(&db, "herbs").unwrap();
        assert_eq!(log.progress(&db, "herbs", bag(1)), vec![(1, 2), (0, 1)]);
        assert_eq!(log.progress(&db, "herbs", bag(9)), vec![(2, 2), (0, 1)], "capped at what is asked");
        log.record(&db, Kind::Harvest, "turnip", 1);
        assert!(!log.is_ready(&db, "herbs", bag(1)));
        assert!(log.is_ready(&db, "herbs", bag(2)));
        assert!(log.complete(&db, "herbs", bag(1)).is_err());
        assert_eq!(log.status(&db, "herbs"), QuestStatus::Active, "a failed hand-in changes nothing");
    }

    #[test]
    fn handing_in_gives_the_reward_once() {
        let (db, mut log) = (db(), QuestLog::new());
        log.accept(&db, "slimes").unwrap();
        log.record(&db, Kind::Defeat, "slime", 3);
        let reward = log.complete(&db, "slimes", bag(0)).unwrap();
        assert_eq!((reward.gold, reward.xp), (40, 15));
        assert_eq!(reward.items, vec![("potion".to_string(), 2)]);
        assert!(log.complete(&db, "slimes", bag(0)).is_err());
        assert_eq!(log.done_count(), 1);
        assert!(log.active().is_empty());
    }

    #[test]
    fn a_log_round_trips_through_a_save() {
        let (db, mut log) = (db(), QuestLog::new());
        log.accept(&db, "slimes").unwrap();
        log.record(&db, Kind::Defeat, "slime", 3);
        log.complete(&db, "slimes", bag(0)).unwrap();
        log.accept(&db, "herbs").unwrap();
        log.record(&db, Kind::Harvest, "turnip", 1);
        let mut data = SaveData::new();
        log.save_into(&mut data).unwrap();
        let back = SaveData::from_text(&data.to_text()).unwrap();
        assert_eq!(QuestLog::load_from(&back, &db).unwrap(), log);
        assert_eq!(QuestLog::load_from(&SaveData::new(), &db).unwrap(), QuestLog::new(), "old saves start empty");
    }

    #[test]
    fn damaged_quest_saves_are_refused() {
        let db = db();
        for (key, value) in [
            ("quest.ghost", "done"),
            ("quest.slimes", "maybe"),
            ("quest.slimes", "active:9"),
            ("quest.slimes", "active:1,2"),
            ("quest.slimes", "active:x"),
            ("quest.herbs", "done"),
            ("quest.herbs", "active:1,0"),
        ] {
            let mut data = SaveData::new();
            data.set(key, value).unwrap();
            assert!(QuestLog::load_from(&data, &db).is_err(), "{key}={value}");
        }
    }

    #[test]
    fn the_database_checks_its_quests() {
        let ok = || QuestDef::new("a", "A").objective(Kind::Defeat, "slime", 1);
        assert!(QuestDb::new(vec![ok()]).is_ok());
        assert!(QuestDb::new(vec![ok(), ok()]).is_err(), "duplicate ids");
        assert!(QuestDb::new(vec![QuestDef::new("a", "A")]).is_err(), "no objectives");
        assert!(QuestDb::new(vec![QuestDef::new("a", "A").objective(Kind::Defeat, "slime", 0)]).is_err());
        assert!(QuestDb::new(vec![QuestDef::new("a", "A").objective(Kind::Defeat, "", 1)]).is_err());
        assert!(QuestDb::new(vec![QuestDef::new("Bad Id", "A").objective(Kind::Defeat, "s", 1)]).is_err());
        assert!(QuestDb::new(vec![QuestDef::new("a", " ").objective(Kind::Defeat, "s", 1)]).is_err());
        assert!(QuestDb::new(vec![ok().requiring("b")]).is_err(), "unknown prerequisite");
        let later = QuestDef::new("b", "B").requiring("c").objective(Kind::Tame, "fox", 1);
        let c = QuestDef::new("c", "C").objective(Kind::Tame, "fox", 1);
        assert!(QuestDb::new(vec![later, c]).is_err(), "a prerequisite must come first");
    }

    #[test]
    fn a_star_target_counts_anything_of_its_kind() {
        let db = QuestDb::new(vec![
            QuestDef::new("any", "Any").objective(Kind::Harvest, "*", 2),
            QuestDef::new("bad", "Bad").objective(Kind::Bring, "*", 1),
        ]);
        assert!(db.is_err(), "can't bring '*'");
        let db = QuestDb::new(vec![QuestDef::new("any", "Any").objective(Kind::Harvest, ANY, 2)]).unwrap();
        let mut log = QuestLog::new();
        log.accept(&db, "any").unwrap();
        log.record(&db, Kind::Harvest, "turnip", 1);
        log.record(&db, Kind::Harvest, "pumpkin", 1);
        assert!(log.is_ready(&db, "any", |_| 0));
    }

    #[test]
    fn kinds_have_names() {
        for k in [Kind::Defeat, Kind::Harvest, Kind::Tame, Kind::Bring] {
            assert_eq!(Kind::from_name(k.name()), Some(k));
        }
        assert_eq!(Kind::from_name("dance"), None);
    }
}

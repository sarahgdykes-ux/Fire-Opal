use std::fmt;

use crate::rng::Rng;

/// Chance an attack misses, and the chance a hit is critical (1.5x damage).
pub const MISS_CHANCE: f32 = 0.05;
pub const CRIT_CHANCE: f32 = 0.08;
/// Most enemies in one battle.
pub const MAX_ENEMIES: usize = 4;
/// How often an enemy goes for the hero's ally (when it is still standing).
pub const ALLY_TARGETED: f32 = 0.35;

/// What a fighter is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stats {
    pub max_hp: u32,
    pub hp: u32,
    pub attack: u32,
    pub defense: u32,
    /// Higher speed acts earlier in a round and makes running away easier.
    pub speed: u32,
}

impl Stats {
    /// Full-health stats.
    pub fn new(max_hp: u32, attack: u32, defense: u32, speed: u32) -> Self {
        Self { max_hp, hp: max_hp, attack, defense, speed }
    }

    pub fn is_alive(&self) -> bool {
        self.hp > 0
    }

    /// Takes damage, never below 0 HP; returns the damage actually taken.
    pub fn take_damage(&mut self, amount: u32) -> u32 {
        let taken = amount.min(self.hp);
        self.hp -= taken;
        taken
    }

    /// Heals, never above max HP; returns the amount actually restored.
    pub fn heal(&mut self, amount: u32) -> u32 {
        let restored = amount.min(self.max_hp.saturating_sub(self.hp));
        self.hp += restored;
        restored
    }
}

/// One side of a fight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fighter {
    pub name: String,
    pub stats: Stats,
    /// Set by `Defend`: damage is halved until this fighter acts again.
    pub defending: bool,
}

/// What the hero does on their turn.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Hit enemy number `target` (an index into [`Battle::enemies`]).
    Attack { target: usize },
    /// Take half damage until the hero's next turn.
    Defend,
    /// Recover up to `amount` HP. The game removes the item and says what it
    /// was called (`label`, e.g. "Potion").
    Heal { amount: u32, label: String },
    /// Try to tame enemy number `target`, succeeding with probability
    /// `chance` (the game works that out; see `creature::capture_chance`).
    /// The game removes whatever item was used. A tamed enemy leaves the
    /// fight unhurt and gives no XP; a failed try wastes the turn.
    Tame { target: usize, chance: f32 },
    /// Try to leave. Faster heroes get away more easily.
    Run,
}

/// Something that happened during a round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    Attack { attacker: String, target: String, damage: u32, crit: bool },
    Miss { attacker: String, target: String },
    Defend { name: String },
    Heal { name: String, amount: u32, label: String },
    Tamed { name: String },
    TameFailed { name: String },
    RunFailed { name: String },
    Fled { name: String },
    Fell { name: String },
    Victory { xp: u32 },
    Defeat,
}

/// An event plus everyone's health right after it, so a screen can show the
/// bars changing one event at a time even though the round is worked out at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub kind: EventKind,
    pub hero_hp: u32,
    pub enemy_hp: Vec<u32>,
    /// The ally's health, if the hero has one.
    pub ally_hp: Option<u32>,
}

impl Event {
    /// A line of text for the message box.
    pub fn text(&self) -> String {
        match &self.kind {
            EventKind::Attack { attacker, target, damage, crit } => {
                let prefix = if *crit { "Critical hit! " } else { "" };
                format!("{prefix}{attacker} hits {target} for {damage}!")
            }
            EventKind::Miss { attacker, target } => format!("{attacker} misses {target}."),
            EventKind::Defend { name } => format!("{name} braces for impact."),
            EventKind::Heal { name, amount, label } => format!("{name} uses {label} and recovers {amount} HP."),
            EventKind::Tamed { name } => format!("{name} calms down and decides to trust you!"),
            EventKind::TameFailed { name } => format!("{name} wasn't convinced."),
            EventKind::RunFailed { name } => format!("{name} couldn't get away!"),
            EventKind::Fled { name } => format!("{name} ran away!"),
            EventKind::Fell { name } => format!("{name} was defeated!"),
            EventKind::Victory { xp } => format!("Victory! Gained {xp} XP."),
            EventKind::Defeat => "You were defeated...".to_string(),
        }
    }
}

/// How a battle ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// All enemies are down; `xp` is the total reward.
    Victory { xp: u32 },
    Defeat,
    Fled,
}

/// An action was refused (the battle is over, or the target isn't valid).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatError(pub String);

impl fmt::Display for CombatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "combat error: {}", self.0)
    }
}

impl std::error::Error for CombatError {}

/// Rolls one attack: `None` for a miss, otherwise `(damage, crit)`. Damage is
/// the attacker's attack (varied by up to 15% either way, 1.5x on a crit)
/// minus half the defender's defense, halved again if defending, and at
/// least 1.
pub fn roll_damage(rng: &mut Rng, attack: u32, defense: u32, defending: bool) -> Option<(u32, bool)> {
    if rng.chance(MISS_CHANCE) {
        return None;
    }
    let mut damage = attack as f32 * (0.85 + 0.3 * rng.next_f32());
    let crit = rng.chance(CRIT_CHANCE);
    if crit {
        damage *= 1.5;
    }
    damage -= defense as f32 * 0.5;
    if defending {
        damage *= 0.5;
    }
    Some((damage.round().max(1.0) as u32, crit))
}

/// A turn-based fight between the hero and 1 to [`MAX_ENEMIES`] enemies.
///
/// Each call to [`submit`](Self::submit) plays one round: everyone alive acts
/// once, fastest first (the hero wins ties, then enemies in order), and the
/// returned events say what happened. Enemies always attack the hero. The
/// battle stops the moment it is decided.
#[derive(Debug, Clone)]
pub struct Battle {
    hero: Fighter,
    ally: Option<Fighter>,
    enemies: Vec<Fighter>,
    xp: Vec<u32>,
    tamed: Vec<usize>,
    rng: Rng,
    outcome: Option<Outcome>,
}

#[derive(Clone, Copy)]
enum Actor {
    Hero,
    Ally,
    Enemy(usize),
}

impl Battle {
    /// `enemies` are `(name, stats, xp reward)`. Everyone must start alive.
    pub fn new(
        hero_name: &str,
        hero: Stats,
        enemies: Vec<(String, Stats, u32)>,
        rng: Rng,
    ) -> Result<Battle, CombatError> {
        if enemies.is_empty() || enemies.len() > MAX_ENEMIES {
            return Err(CombatError(format!("a battle needs 1 to {MAX_ENEMIES} enemies, got {}", enemies.len())));
        }
        if !hero.is_alive() || enemies.iter().any(|(_, s, _)| !s.is_alive()) {
            return Err(CombatError("everyone must start the battle alive".into()));
        }
        let xp = enemies.iter().map(|e| e.2).collect();
        Ok(Battle {
            hero: Fighter { name: hero_name.to_string(), stats: hero, defending: false },
            ally: None,
            enemies: enemies
                .into_iter()
                .map(|(name, stats, _)| Fighter { name, stats, defending: false })
                .collect(),
            xp,
            tamed: Vec::new(),
            rng,
            outcome: None,
        })
    }

    /// Gives the hero a companion who fights on their own: it attacks a
    /// random enemy each round and enemies sometimes go for it instead of the
    /// hero. If it falls it sits out the rest of the fight; that is all.
    pub fn with_ally(mut self, name: &str, stats: Stats) -> Result<Battle, CombatError> {
        if !stats.is_alive() {
            return Err(CombatError("the ally must start the battle alive".into()));
        }
        self.ally = Some(Fighter { name: name.to_string(), stats, defending: false });
        Ok(self)
    }

    pub fn ally(&self) -> Option<&Fighter> {
        self.ally.as_ref()
    }

    pub fn hero(&self) -> &Fighter {
        &self.hero
    }

    /// All enemies, including fallen ones (so indices stay stable).
    pub fn enemies(&self) -> &[Fighter] {
        &self.enemies
    }

    /// Indices of the enemies still standing.
    pub fn living_enemies(&self) -> Vec<usize> {
        (0..self.enemies.len()).filter(|&i| self.enemies[i].stats.is_alive()).collect()
    }

    /// Indices of the enemies that were tamed (in the order it happened).
    pub fn tamed(&self) -> &[usize] {
        &self.tamed
    }

    /// `None` while the fight goes on.
    pub fn outcome(&self) -> Option<Outcome> {
        self.outcome
    }

    fn event(&self, kind: EventKind) -> Event {
        Event {
            kind,
            hero_hp: self.hero.stats.hp,
            enemy_hp: self.enemies.iter().map(|e| e.stats.hp).collect(),
            ally_hp: self.ally.as_ref().map(|a| a.stats.hp),
        }
    }

    /// Plays one round with the hero doing `action`. Nothing changes if the
    /// action is refused.
    pub fn submit(&mut self, action: Action) -> Result<Vec<Event>, CombatError> {
        if self.outcome.is_some() {
            return Err(CombatError("the battle is over".into()));
        }
        if let Action::Attack { target } | Action::Tame { target, .. } = &action {
            match self.enemies.get(*target) {
                None => return Err(CombatError(format!("there is no enemy number {target}"))),
                Some(e) if !e.stats.is_alive() => {
                    return Err(CombatError(format!("{} is already defeated", e.name)))
                }
                Some(_) => {}
            }
        }

        let mut order: Vec<Actor> = std::iter::once(Actor::Hero)
            .chain(self.ally.as_ref().filter(|a| a.stats.is_alive()).map(|_| Actor::Ally))
            .chain(self.living_enemies().into_iter().map(Actor::Enemy))
            .collect();
        order.sort_by_key(|a| match a {
            Actor::Hero => (std::cmp::Reverse(self.hero.stats.speed), 0, 0),
            Actor::Ally => (std::cmp::Reverse(self.ally.as_ref().map_or(0, |a| a.stats.speed)), 1, 0),
            Actor::Enemy(i) => (std::cmp::Reverse(self.enemies[*i].stats.speed), 2, *i),
        });

        let mut events = Vec::new();
        for actor in order {
            if self.outcome.is_some() {
                break;
            }
            match actor {
                Actor::Hero => self.hero_acts(&action, &mut events),
                Actor::Ally => {
                    if self.ally.as_ref().is_some_and(|a| a.stats.is_alive()) {
                        self.ally_attacks(&mut events);
                    }
                }
                Actor::Enemy(i) => {
                    if self.enemies[i].stats.is_alive() {
                        self.enemy_attacks(i, &mut events);
                    }
                }
            }
            self.check_end(&mut events);
        }
        Ok(events)
    }

    fn hero_acts(&mut self, action: &Action, events: &mut Vec<Event>) {
        self.hero.defending = false;
        match action {
            Action::Attack { target } => {
                let defending = self.enemies[*target].defending;
                let (attacker, victim) = (self.hero.name.clone(), self.enemies[*target].name.clone());
                match roll_damage(&mut self.rng, self.hero.stats.attack, self.enemies[*target].stats.defense, defending) {
                    None => events.push(self.event(EventKind::Miss { attacker, target: victim })),
                    Some((damage, crit)) => {
                        let damage = self.enemies[*target].stats.take_damage(damage);
                        events.push(self.event(EventKind::Attack { attacker, target: victim.clone(), damage, crit }));
                        if !self.enemies[*target].stats.is_alive() {
                            events.push(self.event(EventKind::Fell { name: victim }));
                        }
                    }
                }
            }
            Action::Tame { target, chance } => {
                let name = self.enemies[*target].name.clone();
                if self.rng.chance(*chance) {
                    self.enemies[*target].stats.hp = 0;
                    self.tamed.push(*target);
                    events.push(self.event(EventKind::Tamed { name }));
                } else {
                    events.push(self.event(EventKind::TameFailed { name }));
                }
            }
            Action::Defend => {
                self.hero.defending = true;
                events.push(self.event(EventKind::Defend { name: self.hero.name.clone() }));
            }
            Action::Heal { amount, label } => {
                let restored = self.hero.stats.heal(*amount);
                events.push(self.event(EventKind::Heal {
                    name: self.hero.name.clone(),
                    amount: restored,
                    label: label.clone(),
                }));
            }
            Action::Run => {
                let fastest = self
                    .living_enemies()
                    .into_iter()
                    .map(|i| self.enemies[i].stats.speed)
                    .max()
                    .unwrap_or(0);
                let edge = self.hero.stats.speed as f32 - fastest as f32;
                let chance = (0.5 + 0.05 * edge).clamp(0.2, 0.9);
                let name = self.hero.name.clone();
                if self.rng.chance(chance) {
                    self.outcome = Some(Outcome::Fled);
                    events.push(self.event(EventKind::Fled { name }));
                } else {
                    events.push(self.event(EventKind::RunFailed { name }));
                }
            }
        }
    }

    fn ally_attacks(&mut self, events: &mut Vec<Event>) {
        let living = self.living_enemies();
        if living.is_empty() {
            return;
        }
        let target = living[self.rng.range(0, living.len() as u32 - 1) as usize];
        let (attacker, victim) = (self.ally.as_ref().expect("checked").name.clone(), self.enemies[target].name.clone());
        let attack = self.ally.as_ref().expect("checked").stats.attack;
        match roll_damage(&mut self.rng, attack, self.enemies[target].stats.defense, self.enemies[target].defending) {
            None => events.push(self.event(EventKind::Miss { attacker, target: victim })),
            Some((damage, crit)) => {
                let damage = self.enemies[target].stats.take_damage(damage);
                events.push(self.event(EventKind::Attack { attacker, target: victim.clone(), damage, crit }));
                if !self.enemies[target].stats.is_alive() {
                    events.push(self.event(EventKind::Fell { name: victim }));
                }
            }
        }
    }

    fn enemy_attacks(&mut self, i: usize, events: &mut Vec<Event>) {
        if self.ally.as_ref().is_some_and(|a| a.stats.is_alive()) && self.rng.chance(ALLY_TARGETED) {
            let (attacker, target) = (self.enemies[i].name.clone(), self.ally.as_ref().expect("checked").name.clone());
            let defense = self.ally.as_ref().expect("checked").stats.defense;
            match roll_damage(&mut self.rng, self.enemies[i].stats.attack, defense, false) {
                None => events.push(self.event(EventKind::Miss { attacker, target })),
                Some((damage, crit)) => {
                    let damage = self.ally.as_mut().expect("checked").stats.take_damage(damage);
                    events.push(self.event(EventKind::Attack { attacker, target: target.clone(), damage, crit }));
                    if !self.ally.as_ref().expect("checked").stats.is_alive() {
                        events.push(self.event(EventKind::Fell { name: target }));
                    }
                }
            }
            return;
        }
        let (attacker, target) = (self.enemies[i].name.clone(), self.hero.name.clone());
        match roll_damage(&mut self.rng, self.enemies[i].stats.attack, self.hero.stats.defense, self.hero.defending) {
            None => events.push(self.event(EventKind::Miss { attacker, target })),
            Some((damage, crit)) => {
                let damage = self.hero.stats.take_damage(damage);
                events.push(self.event(EventKind::Attack { attacker, target: target.clone(), damage, crit }));
                if !self.hero.stats.is_alive() {
                    events.push(self.event(EventKind::Fell { name: target }));
                }
            }
        }
    }

    fn check_end(&mut self, events: &mut Vec<Event>) {
        if self.outcome.is_some() {
            return;
        }
        if self.living_enemies().is_empty() {
            let xp = (0..self.xp.len()).filter(|i| !self.tamed.contains(i)).map(|i| self.xp[i]).sum();
            self.outcome = Some(Outcome::Victory { xp });
            events.push(self.event(EventKind::Victory { xp }));
        } else if !self.hero.stats.is_alive() {
            self.outcome = Some(Outcome::Defeat);
            events.push(self.event(EventKind::Defeat));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enemy(name: &str, hp: u32, attack: u32, defense: u32, speed: u32, xp: u32) -> (String, Stats, u32) {
        (name.to_string(), Stats::new(hp, attack, defense, speed), xp)
    }

    fn battle(hero: Stats, enemies: Vec<(String, Stats, u32)>, seed: u64) -> Battle {
        Battle::new("Hero", hero, enemies, Rng::new(seed)).unwrap()
    }

    fn hero(hp: u32, attack: u32, defense: u32, speed: u32) -> Stats {
        Stats::new(hp, attack, defense, speed)
    }

    // ---- stats ----

    #[test]
    fn damage_and_healing_are_clamped() {
        let mut s = Stats::new(10, 1, 1, 1);
        assert_eq!(s.take_damage(4), 4);
        assert_eq!(s.take_damage(99), 6);
        assert!(!s.is_alive());
        assert_eq!(s.heal(3), 3);
        assert_eq!(s.heal(99), 7);
        assert_eq!(s.heal(1), 0);
        assert_eq!(s.hp, 10);
    }

    // ---- damage ----

    #[test]
    fn damage_is_within_the_expected_range() {
        let mut rng = Rng::new(1);
        let (mut misses, mut crits, mut hits) = (0, 0, 0);
        for _ in 0..20_000 {
            match roll_damage(&mut rng, 20, 4, false) {
                None => misses += 1,
                Some((d, crit)) => {
                    hits += 1;
                    // 20 * 0.85..1.15 = 17..23, minus 2; a crit is 1.5x before the minus.
                    let (low, high) = if crit { (24, 33) } else { (15, 21) };
                    assert!((low..=high).contains(&d), "damage {d} crit {crit}");
                    crits += crit as u32;
                }
            }
        }
        assert!((800..1200).contains(&misses), "{misses} misses of 20000 at 5%");
        assert!((0.06..0.10).contains(&(crits as f32 / hits as f32)), "crit rate");
    }

    #[test]
    fn damage_is_never_below_one_however_tough_the_target() {
        let mut rng = Rng::new(2);
        for _ in 0..1000 {
            if let Some((d, _)) = roll_damage(&mut rng, 1, 1000, true) {
                assert_eq!(d, 1);
            }
        }
    }

    #[test]
    fn defending_halves_damage() {
        for seed in 0..200 {
            let normal = roll_damage(&mut Rng::new(seed), 30, 0, false);
            let guarded = roll_damage(&mut Rng::new(seed), 30, 0, true);
            match (normal, guarded) {
                (Some((n, _)), Some((g, _))) => assert!(g * 2 <= n + 1 && g * 2 + 1 >= n, "{n} vs {g}"),
                (None, None) => {}
                other => panic!("the same seed must miss or hit alike: {other:?}"),
            }
        }
    }

    // ---- setup ----

    #[test]
    fn a_battle_needs_one_to_four_living_enemies() {
        let new = |enemies| Battle::new("H", hero(10, 1, 1, 1), enemies, Rng::new(1));
        assert!(new(vec![]).is_err());
        assert!(new((0..5).map(|_| enemy("x", 5, 1, 0, 1, 1)).collect()).is_err());
        assert!(new((0..4).map(|_| enemy("x", 5, 1, 0, 1, 1)).collect()).is_ok());
        let mut dead = enemy("x", 5, 1, 0, 1, 1);
        dead.1.hp = 0;
        assert!(new(vec![dead]).is_err());
        let mut dead_hero = hero(10, 1, 1, 1);
        dead_hero.hp = 0;
        assert!(Battle::new("H", dead_hero, vec![enemy("x", 5, 1, 0, 1, 1)], Rng::new(1)).is_err());
    }

    // ---- rounds ----

    #[test]
    fn killing_the_last_enemy_wins_and_stops_the_round() {
        let mut b = battle(hero(50, 100, 0, 9), vec![enemy("Slime", 5, 3, 0, 1, 7)], 3);
        let events = b.submit(Action::Attack { target: 0 }).unwrap();
        let kinds: Vec<_> = events.iter().map(|e| &e.kind).collect();
        assert!(
            matches!(kinds[..], [EventKind::Attack { .. }, EventKind::Fell { .. }, EventKind::Victory { xp: 7 }])
                || matches!(kinds[..], [EventKind::Miss { .. }, EventKind::Attack { .. }, EventKind::Fell { .. }, EventKind::Victory { .. }])
                || matches!(kinds[0], EventKind::Miss { .. }),
            "{kinds:?}"
        );
        if matches!(events[0].kind, EventKind::Attack { .. }) {
            assert_eq!(b.outcome(), Some(Outcome::Victory { xp: 7 }));
            assert_eq!(events.last().unwrap().enemy_hp, [0]);
            assert!(!events.iter().any(|e| matches!(&e.kind, EventKind::Attack { attacker, .. } if attacker == "Slime")), "the dead don't hit back");
        }
    }

    /// A seed where the hero's first attack hits.
    fn hitting_seed() -> u64 {
        (0..).find(|&s| roll_damage(&mut Rng::new(s), 1, 0, false).is_some()).unwrap()
    }

    #[test]
    fn victory_totals_the_xp_of_every_enemy() {
        let seed = hitting_seed();
        let mut b = battle(hero(500, 500, 0, 9), vec![enemy("A", 5, 1, 0, 1, 7), enemy("B", 5, 1, 0, 1, 5)], seed);
        let mut total = None;
        for _ in 0..20 {
            if b.outcome().is_some() {
                break;
            }
            let target = b.living_enemies()[0];
            let events = b.submit(Action::Attack { target }).unwrap();
            if let Some(Event { kind: EventKind::Victory { xp }, .. }) = events.last() {
                total = Some(*xp);
            }
        }
        assert_eq!(total, Some(12));
        assert_eq!(b.outcome(), Some(Outcome::Victory { xp: 12 }));
    }

    #[test]
    fn faster_fighters_act_first_and_the_hero_wins_ties() {
        let mut slow_hero = battle(hero(500, 1, 0, 2), vec![enemy("Bat", 500, 1, 0, 9, 1)], 4);
        let events = slow_hero.submit(Action::Defend).unwrap();
        assert!(matches!(&events[0].kind, EventKind::Attack { attacker, .. } | EventKind::Miss { attacker, .. } if attacker == "Bat"));
        assert!(matches!(events.last().unwrap().kind, EventKind::Defend { .. }));

        let mut quick_hero = battle(hero(500, 1, 0, 9), vec![enemy("Slime", 500, 1, 0, 2, 1)], 4);
        let events = quick_hero.submit(Action::Defend).unwrap();
        assert!(matches!(events[0].kind, EventKind::Defend { .. }));

        let mut tie = battle(hero(500, 1, 0, 5), vec![enemy("Slime", 500, 1, 0, 5, 1)], 4);
        assert!(matches!(tie.submit(Action::Defend).unwrap()[0].kind, EventKind::Defend { .. }));
    }

    #[test]
    fn every_living_enemy_acts_once_per_round_and_fallen_ones_do_not() {
        let seed = hitting_seed();
        let mut b = battle(hero(10_000, 500, 0, 9), vec![enemy("A", 5, 1, 0, 1, 1), enemy("B", 900, 1, 0, 1, 1), enemy("C", 900, 1, 0, 1, 1)], seed);
        let acts = |events: &[Event], who: &str| {
            events.iter().filter(|e| matches!(&e.kind, EventKind::Attack { attacker, .. } | EventKind::Miss { attacker, .. } if attacker == who)).count()
        };
        let round1 = b.submit(Action::Attack { target: 0 }).unwrap(); // kills A first (hero is fastest)
        assert_eq!(acts(&round1, "A"), 0);
        assert_eq!((acts(&round1, "B"), acts(&round1, "C")), (1, 1));
        let round2 = b.submit(Action::Defend).unwrap();
        assert_eq!(acts(&round2, "A"), 0, "A stays down");
        assert_eq!((acts(&round2, "B"), acts(&round2, "C")), (1, 1));
    }

    #[test]
    fn events_carry_the_health_after_each_step() {
        let mut b = battle(hero(100, 8, 0, 9), vec![enemy("A", 200, 20, 0, 1, 1), enemy("B", 200, 20, 0, 1, 1)], 5);
        let events = b.submit(Action::Attack { target: 1 }).unwrap();
        let mut prev_hero = 100;
        for e in &events {
            assert!(e.hero_hp <= prev_hero, "health only drops here");
            prev_hero = e.hero_hp;
            assert_eq!(e.enemy_hp.len(), 2);
        }
        let last = events.last().unwrap();
        assert_eq!(last.hero_hp, b.hero().stats.hp);
        assert_eq!(last.enemy_hp, b.enemies().iter().map(|e| e.stats.hp).collect::<Vec<_>>());
    }

    #[test]
    fn defending_reduces_what_enemies_deal() {
        let (mut plain, mut guarded) = (0u32, 0u32);
        for seed in 0..300 {
            let mk = || battle(hero(10_000, 1, 0, 9), vec![enemy("Ogre", 10, 40, 0, 1, 1)], seed);
            let (mut a, mut b) = (mk(), mk());
            a.submit(Action::Heal { amount: 0, label: "x".into() }).unwrap(); // any non-defending action
            b.submit(Action::Defend).unwrap();
            plain += 10_000 - a.hero().stats.hp;
            guarded += 10_000 - b.hero().stats.hp;
        }
        assert!(guarded * 10 < plain * 7, "guarded {guarded} vs plain {plain}");
    }

    #[test]
    fn defending_lasts_until_the_heros_next_turn_even_against_faster_enemies() {
        let mk = |seed| battle(hero(10_000, 1, 0, 1), vec![enemy("Bat", 10, 100, 0, 9, 1)], seed);
        let (mut plain, mut guarded) = (0u32, 0u32);
        for seed in 0..200 {
            let (mut a, mut b) = (mk(seed), mk(seed));
            a.submit(Action::Heal { amount: 0, label: "x".into() }).unwrap();
            b.submit(Action::Defend).unwrap();
            let (hp_a, hp_b) = (a.hero().stats.hp, b.hero().stats.hp);
            a.submit(Action::Heal { amount: 0, label: "x".into() }).unwrap();
            b.submit(Action::Heal { amount: 0, label: "x".into() }).unwrap();
            // The round-2 bat attack lands before the hero acts, so it still meets the guard.
            plain += hp_a - a.hero().stats.hp;
            guarded += hp_b - b.hero().stats.hp;
        }
        assert!(guarded * 10 < plain * 7, "guarded {guarded} vs plain {plain}");
    }

    #[test]
    fn healing_reports_what_was_actually_restored() {
        let mut b = battle(Stats { hp: 15, ..hero(20, 1, 99, 9) }, vec![enemy("Slime", 50, 1, 0, 1, 1)], 6);
        let events = b.submit(Action::Heal { amount: 10, label: "Potion".into() }).unwrap();
        match &events[0].kind {
            EventKind::Heal { amount, label, .. } => assert_eq!((*amount, label.as_str()), (5, "Potion")),
            other => panic!("{other:?}"),
        }
        assert_eq!(events[0].hero_hp, 20);
        assert_eq!(events[0].text(), "Hero uses Potion and recovers 5 HP.");
    }

    #[test]
    fn running_works_often_when_fast_and_rarely_when_slow() {
        let rate = |hero_speed, enemy_speed| {
            (0..1000u64)
                .filter(|&seed| {
                    let mut b = battle(hero(1000, 1, 99, hero_speed), vec![enemy("E", 50, 1, 0, enemy_speed, 1)], seed);
                    b.submit(Action::Run).unwrap();
                    b.outcome() == Some(Outcome::Fled)
                })
                .count()
        };
        assert!(rate(20, 2) > 850, "fast hero: {}", rate(20, 2));
        assert!(rate(2, 20) < 280, "slow hero: {}", rate(2, 20));
        let even = rate(5, 5);
        assert!((430..570).contains(&even), "even: {even}");
    }

    #[test]
    fn fleeing_ends_the_round_immediately() {
        let seed = (0..).find(|&s| {
            let mut b = battle(hero(100, 1, 0, 30), vec![enemy("E", 50, 1, 0, 1, 1)], s);
            b.submit(Action::Run).unwrap();
            b.outcome() == Some(Outcome::Fled)
        }).unwrap();
        let mut b = battle(hero(100, 1, 0, 30), vec![enemy("E", 50, 1, 0, 1, 1)], seed);
        let events = b.submit(Action::Run).unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].text(), "Hero ran away!");
        assert!(b.submit(Action::Defend).is_err());
    }

    #[test]
    fn a_failed_escape_gives_enemies_their_turn() {
        let seed = (0..).find(|&s| {
            let mut b = battle(hero(1000, 1, 0, 1), vec![enemy("E", 50, 1, 0, 30, 1)], s);
            b.submit(Action::Run).unwrap();
            b.outcome().is_none()
        }).unwrap();
        let mut b = battle(hero(1000, 1, 0, 1), vec![enemy("E", 50, 1, 0, 30, 1)], seed);
        let events = b.submit(Action::Run).unwrap();
        assert!(events.iter().any(|e| matches!(e.kind, EventKind::RunFailed { .. })));
        assert!(events.iter().any(|e| matches!(&e.kind, EventKind::Attack { attacker, .. } | EventKind::Miss { attacker, .. } if attacker == "E")));
    }

    #[test]
    fn the_hero_can_lose() {
        let mut b = battle(hero(1, 1, 0, 1), vec![enemy("Ogre", 99, 99, 0, 9, 1)], 7);
        let mut all = Vec::new();
        for _ in 0..50 {
            if b.outcome().is_some() {
                break;
            }
            all.extend(b.submit(Action::Defend).unwrap());
        }
        assert_eq!(b.outcome(), Some(Outcome::Defeat));
        let n = all.len();
        assert!(matches!(all[n - 2].kind, EventKind::Fell { ref name } if name == "Hero"));
        assert!(matches!(all[n - 1].kind, EventKind::Defeat));
        assert_eq!(b.hero().stats.hp, 0);
    }

    #[test]
    fn finished_battles_refuse_more_actions() {
        let mut b = battle(hero(1, 1, 0, 1), vec![enemy("Ogre", 99, 99, 0, 9, 1)], 7);
        while b.outcome().is_none() {
            b.submit(Action::Defend).unwrap();
        }
        assert!(b.submit(Action::Defend).unwrap_err().0.contains("over"));
    }

    #[test]
    fn bad_targets_are_refused_without_changing_anything() {
        let seed = hitting_seed();
        let mut b = battle(hero(500, 500, 0, 9), vec![enemy("A", 5, 1, 0, 1, 1), enemy("B", 900, 1, 0, 1, 1)], seed);
        b.submit(Action::Attack { target: 0 }).unwrap(); // A falls
        let snapshot = b.clone();
        assert!(b.submit(Action::Attack { target: 0 }).unwrap_err().0.contains("already defeated"));
        assert!(b.submit(Action::Attack { target: 7 }).unwrap_err().0.contains("no enemy number 7"));
        assert_eq!(b.hero(), snapshot.hero());
        assert_eq!(b.enemies(), snapshot.enemies());
        assert_eq!(b.submit(Action::Defend).unwrap().len() > 0, true, "the battle goes on");
    }

    #[test]
    fn the_same_seed_plays_out_the_same_way() {
        let run = || {
            let mut b = battle(hero(60, 9, 2, 5), vec![enemy("A", 30, 8, 1, 6, 5), enemy("B", 30, 7, 1, 4, 5)], 99);
            let mut texts = Vec::new();
            for _ in 0..40 {
                if b.outcome().is_some() {
                    break;
                }
                let target = b.living_enemies()[0];
                texts.extend(b.submit(Action::Attack { target }).unwrap().iter().map(Event::text));
            }
            texts
        };
        assert_eq!(run(), run());
    }

    #[test]
    fn a_whole_fight_always_finishes() {
        for seed in 0..200 {
            let mut b = battle(hero(25, 7, 2, 5), vec![enemy("Slime", 12, 5, 0, 3, 6), enemy("Bat", 9, 6, 0, 8, 8)], seed);
            let mut rounds = 0;
            while b.outcome().is_none() {
                let target = b.living_enemies()[0];
                b.submit(Action::Attack { target }).unwrap();
                rounds += 1;
                assert!(rounds < 100, "seed {seed} never ends");
            }
        }
    }

    #[test]
    fn event_text_reads_well() {
        let ev = |kind| Event { kind, hero_hp: 0, enemy_hp: vec![], ally_hp: None }.text();
        let (a, t) = ("Slime".to_string(), "Hero".to_string());
        assert_eq!(ev(EventKind::Attack { attacker: a.clone(), target: t.clone(), damage: 4, crit: false }), "Slime hits Hero for 4!");
        assert_eq!(ev(EventKind::Attack { attacker: a.clone(), target: t.clone(), damage: 9, crit: true }), "Critical hit! Slime hits Hero for 9!");
        assert_eq!(ev(EventKind::Miss { attacker: a, target: t }), "Slime misses Hero.");
        assert_eq!(ev(EventKind::Defend { name: "Hero".into() }), "Hero braces for impact.");
        assert_eq!(ev(EventKind::Fell { name: "Slime".into() }), "Slime was defeated!");
        assert_eq!(ev(EventKind::Victory { xp: 12 }), "Victory! Gained 12 XP.");
        assert_eq!(ev(EventKind::RunFailed { name: "Hero".into() }), "Hero couldn't get away!");
        assert_eq!(ev(EventKind::Defeat), "You were defeated...");
    }

    // ---- taming ----

    #[test]
    fn a_sure_tame_removes_the_enemy_without_xp() {
        let mut b = battle(hero(50, 5, 0, 5), vec![enemy("Slime", 10, 3, 0, 1, 6), enemy("Bat", 8, 3, 0, 1, 9)], 3);
        let events = b.submit(Action::Tame { target: 0, chance: 1.0 }).unwrap();
        assert!(matches!(events[0].kind, EventKind::Tamed { .. }));
        assert_eq!(b.tamed(), [0]);
        assert_eq!(b.living_enemies(), [1]);
        assert!(!events.iter().any(|e| matches!(e.kind, EventKind::Fell { .. })), "tamed is not defeated");
        // Beat the bat: only its XP counts.
        loop {
            b.submit(Action::Attack { target: 1 }).unwrap();
            if let Some(o) = b.outcome() {
                assert_eq!(o, Outcome::Victory { xp: 9 });
                break;
            }
        }
    }

    #[test]
    fn taming_the_last_enemy_wins_the_fight_with_no_xp() {
        let mut b = battle(hero(50, 5, 0, 5), vec![enemy("Slime", 10, 3, 0, 1, 6)], 4);
        let events = b.submit(Action::Tame { target: 0, chance: 1.0 }).unwrap();
        assert_eq!(b.outcome(), Some(Outcome::Victory { xp: 0 }));
        assert!(matches!(events.last().unwrap().kind, EventKind::Victory { xp: 0 }));
    }

    #[test]
    fn a_failed_tame_wastes_the_turn_and_enemies_hit_back() {
        let mut b = battle(hero(50, 5, 0, 5), vec![enemy("Slime", 10, 9, 0, 1, 6)], 5);
        let events = b.submit(Action::Tame { target: 0, chance: 0.0 }).unwrap();
        assert!(matches!(events[0].kind, EventKind::TameFailed { .. }));
        assert!(b.tamed().is_empty());
        assert_eq!(b.living_enemies(), [0]);
        assert!(events.len() >= 2, "the slime still gets its turn");
    }

    #[test]
    fn tame_targets_are_validated_and_nothing_changes_when_refused() {
        let mut b = battle(hero(50, 5, 0, 5), vec![enemy("Slime", 10, 3, 0, 1, 6), enemy("Bat", 8, 3, 0, 1, 9)], 6);
        assert!(b.submit(Action::Tame { target: 7, chance: 1.0 }).is_err());
        b.submit(Action::Tame { target: 0, chance: 1.0 }).unwrap();
        let hp = b.hero().stats.hp;
        assert!(b.submit(Action::Tame { target: 0, chance: 1.0 }).is_err(), "already gone");
        assert_eq!(b.hero().stats.hp, hp);
    }

    #[test]
    fn the_tame_chance_is_respected_over_many_tries() {
        let mut wins = 0;
        for seed in 0..2000 {
            let mut b = battle(hero(500, 5, 0, 5), vec![enemy("Slime", 10, 0, 0, 1, 6), enemy("Bat", 8, 0, 0, 1, 9)], seed);
            b.submit(Action::Tame { target: 0, chance: 0.3 }).unwrap();
            wins += b.tamed().len();
        }
        assert!((500..700).contains(&wins), "{wins} of 2000 at 30%");
    }

    // ---- allies ----

    fn ally_battle(enemies: Vec<(String, Stats, u32)>, ally: Stats, seed: u64) -> Battle {
        battle(hero(60, 4, 0, 5), enemies, seed).with_ally("Pal", ally).unwrap()
    }

    #[test]
    fn an_ally_must_start_alive_and_is_reported_in_events() {
        let b = battle(hero(10, 1, 0, 1), vec![enemy("Slime", 10, 1, 0, 1, 1)], 1);
        assert!(b.clone().with_ally("Pal", Stats { max_hp: 5, hp: 0, attack: 1, defense: 0, speed: 1 }).is_err());
        let mut b = b.with_ally("Pal", Stats::new(5, 1, 0, 1)).unwrap();
        assert_eq!(b.ally().unwrap().name, "Pal");
        let events = b.submit(Action::Defend).unwrap();
        assert!(events.iter().all(|e| e.ally_hp.is_some()));
        let plain = battle(hero(10, 1, 0, 1), vec![enemy("Slime", 10, 1, 0, 1, 1)], 1).submit(Action::Defend).unwrap();
        assert!(plain.iter().all(|e| e.ally_hp.is_none()));
    }

    #[test]
    fn the_ally_fights_every_round_and_can_win_the_battle() {
        // The hero only defends; the ally alone must finish the slime.
        let mut won = false;
        for seed in 0..20 {
            let mut b = ally_battle(vec![enemy("Slime", 6, 0, 0, 1, 7)], Stats::new(30, 9, 0, 2), seed);
            for _ in 0..10 {
                let events = b.submit(Action::Defend).unwrap();
                assert!(events.iter().any(|e| matches!(&e.kind, EventKind::Attack { attacker, .. } | EventKind::Miss { attacker, .. } if attacker == "Pal")) || b.outcome().is_some());
                if b.outcome().is_some() {
                    break;
                }
            }
            if b.outcome() == Some(Outcome::Victory { xp: 7 }) {
                won = true;
                break;
            }
        }
        assert!(won);
    }

    #[test]
    fn enemies_sometimes_target_the_ally_and_a_fallen_ally_sits_out() {
        let mut hit_ally = 0;
        let mut hit_hero = 0;
        for seed in 0..100 {
            let mut b = ally_battle(vec![enemy("Brute", 500, 3, 0, 1, 1)], Stats::new(200, 1, 0, 1), seed);
            for e in b.submit(Action::Defend).unwrap() {
                if let EventKind::Attack { attacker, target, .. } | EventKind::Miss { attacker, target } = &e.kind {
                    if attacker == "Brute" {
                        if target == "Pal" { hit_ally += 1 } else { hit_hero += 1 }
                    }
                }
            }
        }
        assert!(hit_ally > 15 && hit_hero > 40, "ally {hit_ally} hero {hit_hero}");

        // A weak ally falls, announces it once, and then the fight goes on without it.
        let mut b = ally_battle(vec![enemy("Brute", 500, 40, 0, 1, 1)], Stats::new(1, 1, 0, 1), 3);
        let mut fell = 0;
        for _ in 0..30 {
            if b.outcome().is_some() {
                break;
            }
            for e in b.submit(Action::Defend).unwrap() {
                if matches!(&e.kind, EventKind::Fell { name } if name == "Pal") {
                    fell += 1;
                }
            }
        }
        assert_eq!(fell, 1);
        assert_eq!(b.ally().unwrap().stats.hp, 0);
        let later = b.submit(Action::Defend);
        if let Ok(events) = later {
            assert!(!events.iter().any(|e| matches!(&e.kind, EventKind::Attack { attacker, .. } if attacker == "Pal")));
        }
    }

    #[test]
    fn the_ally_falling_does_not_end_the_battle_but_the_hero_does() {
        let mut b = ally_battle(vec![enemy("Brute", 500, 30, 0, 1, 1)], Stats::new(1, 1, 0, 1), 8);
        let mut outcome = None;
        for _ in 0..40 {
            b.submit(Action::Defend).unwrap();
            outcome = b.outcome();
            if outcome.is_some() {
                break;
            }
        }
        assert_eq!(outcome, Some(Outcome::Defeat), "only the hero falling is a defeat");
    }

    #[test]
    fn battles_without_allies_play_exactly_as_before() {
        let run = |seed| {
            let mut b = battle(hero(40, 6, 1, 4), vec![enemy("Slime", 12, 4, 0, 3, 5)], seed);
            let mut log = Vec::new();
            for _ in 0..6 {
                if b.outcome().is_some() {
                    break;
                }
                log.extend(b.submit(Action::Attack { target: 0 }).unwrap().into_iter().map(|e| e.text()));
            }
            log
        };
        assert_eq!(run(11), run(11));
        assert!(run(11).iter().all(|l| !l.contains("Pal")));
    }
}

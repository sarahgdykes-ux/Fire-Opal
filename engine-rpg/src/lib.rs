//! Building blocks for top-down 2D RPGs: four-way facing, walk/idle clip
//! selection, Y-sorting, spawn points / warps read from Tiled maps, text
//! wrapping, branching dialogue, "talk to the thing in front of me", items and
//! inventory, list menus, save files, turn-based combat with levelling, a
//! calendar, farming, and skills that level up with use, and shops.
//! Everything here is plain logic (no window, no rendering), so it is easy to
//! test and to reuse from any game loop.

pub mod calendar;
pub mod combat;
pub mod content;
pub mod controls;
pub mod crafting;
pub mod creature;
pub mod dialogue;
pub mod direction;
pub mod equipment;
pub mod farm;
pub mod hero;
pub mod interaction;
pub mod inventory;
pub mod menu;
pub mod mover;
pub mod objects;
pub mod quests;
pub mod rng;
pub mod save;
pub mod shop;
pub mod skills;
pub mod text;
pub mod title;
pub mod volume;
pub mod watch;
pub mod weather;
pub mod ysort;

pub use controls::{key_name, Bound, Control, ControlError, Controls, KEY_NAMES};
pub use calendar::{clock_label, Calendar, Season, Weekday};
pub use combat::{roll_damage, Ability, AbilityKind, Action, Battle, CombatError, Event, EventKind, Fighter, Outcome, Stats};
pub use dialogue::{Choice, Conversation, DialogueError, Node, Script};
pub use direction::Direction;
pub use equipment::{Bonus, Equip, EquipError, Equipment, Slot as EquipSlot};
pub use farm::{Crop, CropDb, CropDef, DayReport, Farm, FarmError, Plot};
pub use hero::Hero;
pub use interaction::{find_interaction, interaction_probe};
pub use inventory::{Inventory, InventoryError, ItemDb, ItemDef, Slot};
pub use menu::ListMenu;
pub use quests::{Kind as ObjectiveKind, Objective, QuestDb, QuestDef, QuestError, QuestLog, QuestStatus, Reward};
pub use rng::Rng;
pub use save::{SaveData, SaveError};
pub use content::{parse_crops, parse_enemies, parse_items, parse_quests, parse_recipes, parse_shops, parse_skills, parse_species, ContentError, EnemyData, EnemyDef, ShopDb};
pub use crafting::{CraftError, Recipe, RecipeDb, Shortfall};
pub use creature::{capture_chance, Creature, Ranch, RanchError, RanchReport, SpeciesDb, SpeciesDef, COMPANION_BOND, MAX_BOND, MAX_PRODUCTS};
pub use shop::{Hours, Listing, Shop, ShopError, Wallet, MAX_GOLD};
pub use skills::{xp_to_next, Perk, SkillDb, SkillDef, SkillError, Skills};
pub use mover::TopDownMover;
pub use objects::{MapObjects, ObjectError, Prop, Spawn, Warp};
pub use text::{char_count, reveal, wrap_text};
pub use title::{SlotInfo, SlotState, TitleAction, TitleKeys, TitleMode, TitleScreen};
pub use volume::Volume;
pub use watch::FileWatcher;
pub use weather::Weather;
pub use ysort::y_sort;

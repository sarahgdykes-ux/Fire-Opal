//! The game itself: the state the whole game keeps and its per-frame stepping.

use super::*;

pub(crate) struct RpgGame {
    pub(crate) area: Area,
    pub(crate) assets: Assets,
    pub(crate) pos: Vec2,      // centre of the player's collision box
    pub(crate) prev_pos: Vec2, // position before the last fixed step, for smooth rendering
    pub(crate) input: Vec2,
    pub(crate) mover: TopDownMover,
    pub(crate) sprite: Sprite,
    pub(crate) animator: Animator,
    pub(crate) camera_ready: bool,
    pub(crate) talk: Option<Conversation>,
    pub(crate) prompt_npc: Option<usize>, // the NPC in front of the player, if any
    pub(crate) tips: u32,                 // how many pieces of advice the hermit has given
    pub(crate) inventory: Inventory,
    pub(crate) picked: HashSet<String>, // keys of pickups already collected, across maps
    pub(crate) opened: HashSet<String>, // keys of locked doors already unlocked, across maps
    pub(crate) pause: Option<Pause>,
    pub(crate) toast: Option<(String, f32)>, // a short message and the seconds it has left
    /// Where the save slots live, the file of the slot being played, and the
    /// title screen while it is up.
    pub(crate) save_dir: PathBuf,
    pub(crate) save_path: PathBuf,
    pub(crate) title: Option<TitleScreen>,
    pub(crate) hero: Hero,
    pub(crate) defeated: HashSet<String>, // keys of enemies already beaten, across maps
    pub(crate) battle: Option<BattleScreen>,
    pub(crate) battle_foe: Option<String>, // key of the enemy being fought
    pub(crate) flee_cooldown: f32,         // seconds before enemies can start another battle
    pub(crate) rng: Rng,
    pub(crate) calendar: Calendar,
    pub(crate) farm: Farm,
    pub(crate) crops: CropDb,
    pub(crate) tool: Tool,
    pub(crate) seed_choice: usize, // which crop's seeds the Seeds tool plants
    pub(crate) prompt_bed: bool,
    pub(crate) skills: Skills,
    pub(crate) skill_db: SkillDb,
    /// Sounds waiting to be played, and whether the player muted them.
    pub(crate) sfx: Vec<Sfx>,
    pub(crate) muted: bool,
    /// The player's volume setting, and whether the playing music still
    /// has to be told about a change.
    pub(crate) volume: Volume,
    pub(crate) volume_dirty: bool,
    pub(crate) sounds_loaded: bool,
    /// The tune the engine was last told to play, and its handle for stopping it.
    pub(crate) music_now: Option<Track>,
    pub(crate) music_handle: Option<SoundHandle>,
    pub(crate) gold: Wallet,
    pub(crate) quests: QuestLog,
    pub(crate) equipment: Equipment,
    pub(crate) shop: Option<ShopScreen>,
    pub(crate) ranch: Ranch,
    pub(crate) species: SpeciesDb,
    pub(crate) ranch_screen: Option<RanchScreen>,
    pub(crate) prompt_barn: bool,
    pub(crate) chest: Inventory, // the storage chest's contents, shared by every chest
    pub(crate) chest_screen: Option<ChestScreen>,
    pub(crate) prompt_chest: bool,
    pub(crate) craft_screen: Option<CraftScreen>,
    /// The controls screen, opened from the pause menu (which stays open under it).
    pub(crate) controls_screen: Option<ControlsScreen>,
    /// Which keys do what.
    pub(crate) controls: Controls,
    pub(crate) prompt_station: bool,
    pub(crate) weather_time: f32, // seconds, for animating rain and snow
    pub(crate) trail: VecDeque<Vec2>, // where the hero has been, for the companion to follow
    pub(crate) follower: Vec2,        // the companion's body centre in the world
    pub(crate) talk_shop: Option<String>, // the shop to open once the current conversation ends
    /// Watches the assets folder when the files are read from disk (see `source.rs`).
    pub(crate) watcher: Option<FileWatcher>,
    pub(crate) watch_timer: f32,
    /// Changed files waiting for a battle to end before they are reloaded.
    pub(crate) pending_reload: Vec<String>,
}

impl RpgGame {
    pub(crate) fn new() -> Self {
        let sheet = make_character_sheet(PLAYER_SHIRT);
        let sprite = sheet
            .sprite(0)
            .expect("frame 0 exists")
            .with_pivot(Vec2::new(0.5, 1.0)) // bottom-centre: position is the feet
            .with_scale(Vec2::new(2.0, 2.0));

        let assets = Assets::load();
        let skill_db = progression::skill_db();
        let area = load_area(START_MAP, &assets, &HashSet::new(), &HashSet::new(), &HashSet::new()).expect("the bundled start map is valid");
        let feet = area.objects.spawn(START_SPAWN).expect("the start map has a 'start' spawn");
        let pos = Vec2::new(feet.x, feet.y - FEET_OFFSET);
        Self {
            area,
            assets,
            pos,
            prev_pos: pos,
            input: Vec2::ZERO,
            mover: TopDownMover::new(WALK_SPEED),
            sprite,
            animator: make_player_animator(&sheet),
            camera_ready: false,
            talk: None,
            prompt_npc: None,
            tips: 0,
            inventory: Inventory::new(INVENTORY_SLOTS),
            picked: HashSet::new(),
            opened: HashSet::new(),
            pause: None,
            toast: None,
            save_dir: PathBuf::from("."),
            save_path: PathBuf::from(SAVE_SLOTS[0]),
            title: None,
            hero: Hero::new(HERO_NAME),
            defeated: HashSet::new(),
            battle: None,
            battle_foe: None,
            flee_cooldown: 0.0,
            rng: Rng::from_time(),
            calendar: Calendar::new(),
            farm: Farm::new(),
            crops: farming::crop_db(),
            tool: Tool::Hoe,
            seed_choice: 0,
            prompt_bed: false,
            skills: Skills::new(&skill_db),
            sfx: Vec::new(),
            muted: false,
            volume: Volume::default(),
            volume_dirty: false,
            sounds_loaded: false,
            music_now: None,
            music_handle: None,
            skill_db,
            gold: Wallet::new(START_GOLD),
            quests: QuestLog::new(),
            equipment: Equipment::new(),
            shop: None,
            ranch: Ranch::new(creatures::RANCH_CAPACITY),
            species: creatures::species_db(&items::item_db()),
            ranch_screen: None,
            prompt_barn: false,
            chest: Inventory::new(chest_screen::CHEST_SLOTS),
            chest_screen: None,
            prompt_chest: false,
            craft_screen: None,
            controls_screen: None,
            controls: Controls::new(),
            watcher: hot_reload::make_watcher(),
            watch_timer: 0.0,
            pending_reload: Vec::new(),
            prompt_station: false,
            weather_time: 0.0,
            trail: VecDeque::new(),
            follower: pos,
            talk_shop: None,
        }
    }

    /// Puts the companion right beside the hero (after a warp, a load or a change of companion).
    pub(crate) fn reset_follower(&mut self) {
        self.trail.clear();
        self.follower = self.pos + Vec2::new(0.0, FOLLOW_GAP);
    }

    /// Moves the companion along the hero's trail, staying a little way back.
    pub(crate) fn follow(&mut self) {
        self.trail.push_back(self.pos);
        if self.trail.len() > FOLLOW_STEPS {
            if let Some(target) = self.trail.pop_front() {
                if (target - self.pos).length() > FOLLOW_GAP {
                    self.follower = target;
                }
            }
        }
    }

    /// Shows `message` for a couple of seconds (keeps the timer if it is already showing).
    pub(crate) fn show_toast(&mut self, message: String) {
        if self.toast.as_ref().map_or(true, |(m, _)| *m != message) {
            self.toast = Some((message, TOAST_SECONDS));
        }
    }

    // ---- time and farming ----

    /// Whether the game clock is running (it stops for conversations, menus and battles).
    pub(crate) fn time_flows(&self) -> bool {
        self.title.is_none() && self.talk.is_none() && self.pause.is_none() && self.battle.is_none() && self.shop.is_none() && self.ranch_screen.is_none() && self.chest_screen.is_none() && self.craft_screen.is_none()
    }

    /// Lets `dt` seconds of real time pass. Reaching bedtime makes the hero pass out.
    /// Today's weather (worked out from the date, so it needs no saving).
    pub(crate) fn weather(&self) -> Weather {
        Weather::for_day(self.calendar.day(), self.calendar.season())
    }

    /// Tomorrow's weather, as a forecast.
    pub(crate) fn forecast(&self) -> Weather {
        let tomorrow = self.calendar.day() + 1;
        Weather::for_day(tomorrow, Calendar::at(tomorrow, 0).season())
    }

    pub(crate) fn tick_time(&mut self, dt: f32) {
        self.weather_time += dt;
        if self.time_flows() && self.calendar.tick(dt) {
            self.pass_out();
        }
    }

    /// How dark the night tint is right now, from 0 (none) to `DARKEST_NIGHT`.
    pub(crate) fn night_tint(&self) -> f32 {
        if INDOOR_MAPS.contains(&self.area.name.as_str()) {
            return 0.0;
        }
        (1.0 - self.calendar.daylight()) / 0.7 * DARKEST_NIGHT
    }

    /// Advances the player by one fixed step of `dt` seconds. Each axis is
    /// resolved on its own so the player slides along walls and obstacles.
    /// The player stands still while talking. Ends by following a warp if the
    /// player is standing on one.
    pub(crate) fn step(&mut self, dt: f32) {
        self.prev_pos = self.pos;
        let frozen = self.title.is_some() || self.talk.is_some() || self.pause.is_some() || self.battle.is_some() || self.shop.is_some() || self.ranch_screen.is_some() || self.chest_screen.is_some() || self.craft_screen.is_some();
        let input = if frozen { Vec2::ZERO } else { self.input };
        let motion = self.mover.steer(input) * dt;

        let mut rect = Self::player_rect_at(self.pos);
        for part in [Vec2::new(motion.x, 0.0), Vec2::new(0.0, motion.y)] {
            let moved = self.area.map.move_rect(rect, part).rect;
            if !self.hits_obstacle(moved) {
                rect = moved;
            }
        }

        let new_pos = rect.center();
        self.mover.report_motion(new_pos - self.pos);
        self.pos = new_pos;
        if self.ranch.companion().is_some() {
            self.follow();
        }
        self.collect_pickups();

        if self.flee_cooldown > 0.0 {
            self.flee_cooldown = (self.flee_cooldown - dt).max(0.0);
        } else if !frozen {
            let touching = self.area.foes.iter().position(|f| f.rect.intersects(Self::player_rect_at(self.pos)));
            if let Some(i) = touching {
                self.start_battle(i);
                return; // no warping out of a fight that just began
            }
        }

        if let Some(warp) = self.area.objects.warp_at(rect).cloned() {
            match self.enter(&warp.map, &warp.spawn) {
                Ok(()) => self.play(Sfx::Door),
                Err(message) => eprintln!("warp failed: {message}"),
            }
        }
    }

    /// The companion's picture, standing where it follows (if there is one).
    pub(crate) fn companion_sprite(&self) -> Option<Sprite> {
        let (def, _) = self.ranch.companion_fighter(&self.species)?;
        let texture = self.assets.enemy_texture(&def.id)?;
        Some(
            Sprite::new(texture)
                .with_pivot(Vec2::new(0.5, 1.0))
                .with_scale(Vec2::new(1.5, 1.5))
                .with_position(Vec2::new(self.follower.x, self.follower.y + FEET_OFFSET)),
        )
    }

    pub(crate) fn render_pos(&self, alpha: f32) -> Vec2 {
        let alpha = if alpha.is_finite() { alpha.clamp(0.0, 1.0) } else { 1.0 };
        self.prev_pos.lerp(self.pos, alpha)
    }

    pub(crate) fn animate(&mut self, dt: f32, alpha: f32) {
        self.animator.play(self.mover.clip());
        self.animator.update(dt);
        self.animator.apply(&mut self.sprite);
        let p = self.render_pos(alpha);
        self.sprite.position = Vec2::new(p.x, p.y + FEET_OFFSET); // feet
    }
}

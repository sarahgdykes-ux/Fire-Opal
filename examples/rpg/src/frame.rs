//! One frame of the game: reading input, updating, and drawing everything.

use super::*;

impl Game for RpgGame {
    fn fixed_update(&mut self, _engine: &mut Engine, dt: f32) {
        self.step(dt);
    }

    fn update(&mut self, engine: &mut Engine) {
        let keyboard = engine.keyboard();
        let controls = &self.controls;
        let held = |c: Control| keymap::held(keyboard, controls, c);
        let pressed = |c: Control| keymap::just_pressed(keyboard, controls, c);
        let mut input = Vec2::ZERO;
        if held(Control::MoveLeft) {
            input.x -= 1.0;
        }
        if held(Control::MoveRight) {
            input.x += 1.0;
        }
        if held(Control::MoveUp) {
            input.y -= 1.0;
        }
        if held(Control::MoveDown) {
            input.y += 1.0;
        }
        // Enter and Escape are fixed; everything else follows the controls screen.
        let enter = keyboard.is_just_pressed(KeyCode::Enter);
        let confirm = pressed(Control::Interact) || enter;
        let up = pressed(Control::MoveUp);
        let down = pressed(Control::MoveDown);
        let left = pressed(Control::MoveLeft);
        let right = pressed(Control::MoveRight);
        let menu_key = pressed(Control::Menu);
        let use_key = pressed(Control::UseTool);
        let mute_key = pressed(Control::Mute);
        let picked_tool = [
            (Control::Tool1, Tool::Hoe),
            (Control::Tool2, Tool::WateringCan),
            (Control::Tool3, Tool::Seeds),
            (Control::Tool4, Tool::Hand),
        ]
        .iter()
        .find(|(c, _)| pressed(*c))
        .map(|(_, t)| *t);
        let escape = keyboard.is_just_pressed(KeyCode::Escape);
        let back = menu_key || escape;
        let capturing = self.controls_screen.as_ref().is_some_and(|s| s.is_capturing());
        let pressed_key = keymap::pressed_key(keyboard);
        let (release_key, companion_key) = (pressed(Control::Release), pressed(Control::Companion));
        self.input = input;

        let dt = engine.delta_time();
        let alpha = engine.alpha();
        let window_width = engine.renderer().map_or(800.0, |r| r.width() as f32);

        if self.title.is_some() {
            self.update_title(TitleKeys { confirm, back, up, down });
        } else if self.battle.is_some() {
            self.update_battle(dt, Keys { confirm, back, up, down });
        } else if self.talk.is_some() {
            self.update_talk(dt, confirm, up, down);
        } else if self.shop.is_some() {
            self.update_shop(shop_screen::Keys { confirm, all: use_key, back, up, down, left, right });
        } else if self.ranch_screen.is_some() {
            self.update_ranch(ranch_screen::Keys { confirm, collect: use_key, release: release_key, companion: companion_key, back, up, down });
        } else if self.craft_screen.is_some() {
            self.update_craft(craft_screen::Keys { confirm, back, up, down });
        } else if self.chest_screen.is_some() {
            self.update_chest(chest_screen::Keys { confirm, one: use_key, switch: left || right, back, up, down });
        } else if self.controls_screen.is_some() {
            self.update_controls(controls_screen::Keys { confirm, back, escape, up, down, left, right, pressed: pressed_key });
        } else if self.pause.is_some() {
            self.update_pause(confirm, back, up, down);
            if left {
                self.nudge_volume(-1);
            }
            if right {
                self.nudge_volume(1);
            }
        } else if menu_key {
            self.open_pause();
        } else {
            if confirm && !self.start_talk(window_width) && !self.try_open_barn() && !self.try_open_chest() && !self.try_open_station() && !self.try_unlock_door() {
                self.try_sleep();
            }
            if let Some(tool) = picked_tool {
                self.select_tool(tool);
            }
            if use_key && self.talk.is_none() {
                self.use_held_tool();
            }
        }
        if mute_key && !capturing {
            self.toggle_mute();
        }
        self.poll_assets(dt);
        self.tick_time(dt);
        let free = self.time_flows();
        self.prompt_npc = if free { self.npc_in_front() } else { None };
        self.prompt_bed = free && self.bed_in_front().is_some();
        self.prompt_barn = free && self.barn_in_front().is_some();
        self.prompt_chest = free && self.chest_in_front().is_some();
        self.prompt_station = free && self.station_in_front().is_some();
        if let Some(toast) = self.toast.as_mut() {
            toast.1 -= dt;
        }
        if self.toast.as_ref().is_some_and(|t| t.1 <= 0.0) {
            self.toast = None;
        }
        self.animate(dt, alpha);
        self.play_queued_sounds(engine);

        let target = self.render_pos(alpha);
        let bounds = self.area.map.world_bounds();
        let camera = engine.camera_mut();
        if !self.camera_ready {
            camera.set_position(target); // start on the player, not the origin
            self.camera_ready = true;
        } else {
            camera.follow_smooth(target, 8.0, dt);
        }
        camera.clamp_to(bounds); // maps smaller than the window are centred
    }

    fn render(&mut self, engine: &mut Engine) {
        if let Some((camera, renderer)) = engine.camera_and_renderer() {
            renderer.set_clear_color(Color::new(0.08, 0.10, 0.08, 1.0));
            renderer.clear();
            self.area.map.render(renderer, camera);
            for field in &self.area.fields {
                renderer.draw_rect_world(camera, *field, Color::new(1.0, 1.0, 1.0, 0.25));
            }
            for (tile, plot) in self.farm.plots_in(&self.area.name) {
                farming::draw_plot(renderer, camera, self.area.map.tile_rect(tile.0, tile.1), plot, &self.crops);
            }
            if self.time_flows() {
                let tile = self.target_tile();
                if self.in_field(tile) {
                    renderer.draw_rect_world(camera, self.area.map.tile_rect(tile.0, tile.1), Color::WHITE);
                }
            }
            for bed in &self.area.beds {
                farming::draw_bed(renderer, camera, *bed);
            }
            for barn in &self.area.barns {
                farming::draw_barn(renderer, camera, *barn);
            }
            for chest in &self.area.chests {
                farming::draw_chest(renderer, camera, *chest);
            }
            for station in &self.area.stations {
                farming::draw_station(renderer, camera, station.rect, &station.station);
            }
            for stairs in &self.area.stairs {
                farming::draw_stairs(renderer, camera, *stairs);
            }
            for door in &self.area.doors {
                farming::draw_door(renderer, camera, door.rect);
            }
            for pickup in &self.area.pickups {
                renderer.draw_sprite(camera, &pickup.sprite); // items lie on the ground, under everyone
            }

            // Trees, people and the player share one list sorted by feet, so
            // lower things draw in front of higher ones.
            let mut drawables: Vec<&Sprite> = self.area.trees.iter().collect();
            drawables.extend(self.area.npcs.iter().map(|n| &n.sprite));
            drawables.extend(self.area.foes.iter().map(|f| &f.sprite));
            drawables.push(&self.sprite);
            let companion = self.companion_sprite();
            if let Some(sprite) = &companion {
                drawables.push(sprite);
            }
            y_sort(&mut drawables, |s| s.position.y);
            for sprite in drawables {
                renderer.draw_sprite(camera, sprite);
            }

            let tint = self.night_tint();
            if tint > 0.0 {
                let (w, h) = (renderer.width() as f32, renderer.height() as f32);
                renderer.fill_rect(Rect::from_min_size(Vec2::ZERO, Vec2::new(w, h)), Color::new(0.02, 0.03, 0.2, tint));
            }
            if !INDOOR_MAPS.contains(&self.area.name.as_str()) {
                weather_fx::draw(renderer, self.weather(), self.weather_time);
            }
            if self.prompt_bed {
                if let Some(bed) = self.area.beds.first() {
                    let screen = camera.world_to_screen(Vec2::new(bed.center().x, bed.min.y - 8.0));
                    let label = "[E] sleep";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            if self.time_flows() {
                if let Some(door) = self.door_in_front().map(|i| self.area.doors[i].rect) {
                    let screen = camera.world_to_screen(Vec2::new(door.center().x, door.min.y - 8.0));
                    let label = "[E] unlock";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            if self.prompt_station {
                if let Some(station) = self.station_in_front().map(|i| &self.area.stations[i]) {
                    let screen = camera.world_to_screen(Vec2::new(station.rect.center().x, station.rect.min.y - 8.0));
                    let label = format!("[E] {}", recipes::station_title(&station.station).unwrap_or("craft").to_lowercase());
                    let half_width = measure_text(&label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, &label, Color::WHITE, 1);
                }
            }

            if self.prompt_chest {
                if let Some(chest) = self.area.chests.first() {
                    let screen = camera.world_to_screen(Vec2::new(chest.center().x, chest.min.y - 8.0));
                    let label = "[E] storage";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            if self.prompt_barn {
                if let Some(barn) = self.area.barns.first() {
                    let screen = camera.world_to_screen(Vec2::new(barn.center().x, barn.min.y - 8.0));
                    let label = "[E] ranch";
                    let half_width = measure_text(label, 1).0 as i32 / 2;
                    renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, label, Color::WHITE, 1);
                }
            }

            // Name tags (and a talk prompt) above NPCs: world position to screen.
            for (i, npc) in self.area.npcs.iter().enumerate() {
                let label = if self.prompt_npc == Some(i) { format!("{}  [E] talk", npc.name) } else { npc.name.clone() };
                let screen = camera.world_to_screen(Vec2::new(npc.feet.x, npc.feet.y - 60.0));
                let half_width = measure_text(&label, 1).0 as i32 / 2;
                renderer.draw_text(screen.x as i32 - half_width, screen.y as i32, &label, Color::WHITE, 1);
            }

            renderer.draw_text(10, 10, &self.area.name, Color::WHITE, 2);
            let hud = format!(
                "Lv {}  HP {}/{}   Gold: {}   Tips: {}   Bag: {}/{}",
                self.hero.level(),
                self.hero.hp(),
                self.hero.max_hp(),
                self.gold.gold(),
                self.tips,
                self.inventory.len(),
                self.inventory.capacity()
            );
            renderer.draw_text(10, 34, &hud, Color::new(1.0, 0.85, 0.3, 1.0), 1);
            let when = format!("{}  {}   {} (tomorrow: {})", self.calendar.date_text(), self.calendar.clock_text(), self.weather().name(), self.forecast().name());
            renderer.draw_text(10, 48, &when, Color::new(0.8, 0.9, 1.0, 1.0), 1);
            let held = match (self.tool, self.seed_in_hand()) {
                (Tool::Seeds, Some((name, _, count))) => format!("Tool: Seeds - {name} x{count}"),
                (tool, _) => format!("Tool: {}", tool.name()),
            };
            renderer.draw_text(10, 62, &held, Color::new(1.0, 0.85, 0.3, 1.0), 1);
            let y = renderer.height() as i32 - 18;
            let hint = format!(
                "{}{}{}{}: walk   {}: talk/sleep   {}-{}: tool   {}: use   {}: menu   {}: sound",
                self.key_hint(Control::MoveUp),
                self.key_hint(Control::MoveLeft),
                self.key_hint(Control::MoveDown),
                self.key_hint(Control::MoveRight),
                self.key_hint(Control::Interact),
                self.key_hint(Control::Tool1),
                self.key_hint(Control::Tool4),
                self.key_hint(Control::UseTool),
                self.key_hint(Control::Menu),
                self.key_hint(Control::Mute),
            );
            renderer.draw_text(10, y, &hint, Color::WHITE, 1);

            if let Some((message, _)) = &self.toast {
                let half_width = measure_text(message, TEXT_SCALE).0 as i32 / 2;
                renderer.draw_text(renderer.width() as i32 / 2 - half_width, 84, message, Color::WHITE, TEXT_SCALE);
            }
            if let Some(talk) = &self.talk {
                draw_dialogue(renderer, talk);
            }
            if let Some(shop) = &self.shop {
                shop.draw(renderer, &self.assets.db, &self.inventory, &self.gold);
            }
            if let Some(ranch_screen) = &self.ranch_screen {
                ranch_screen.draw(renderer, &self.species, &self.assets.db, &self.ranch);
            }
            if let Some(craft_screen) = &self.craft_screen {
                craft_screen.draw(renderer, &self.assets.recipes, &self.assets.db, &self.inventory);
            }
            if let Some(chest_screen) = &self.chest_screen {
                chest_screen.draw(renderer, &self.assets.db, &self.inventory, &self.chest);
            }
            if let Some(pause) = &self.pause {
                draw_pause(renderer, pause, &self.inventory, &self.assets.db, &self.hero, &self.calendar, &self.skills, &self.skill_db, self.volume, self.muted, (&self.assets.quests, &self.quests, &self.species), &self.equipment);
            }
            if let Some(screen) = &self.controls_screen {
                screen.draw(renderer, &self.controls);
            }
            if let Some(battle) = &self.battle {
                battle.draw(renderer); // covers the whole screen
            }
            if let Some(title) = &self.title {
                draw_title(renderer, title);
            }
        }
    }
}

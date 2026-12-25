//! The game in the window: passes what the player does to the session, runs the city of the
//! battle and keeps the picture up to date.

use std::error::Error;
use std::sync::Arc;
use std::time::Duration;

use game::WAVES;
use glam::Vec2;
use render::{BarrierShape, Camera, Dot, DotLook, HousePaint, Line, Reach, RenderError};
use sim::city::CityMap;
use sim::crowd::{Census, Crowd, STEPS_PER_SECOND};
use winit::dpi::PhysicalPosition;
use winit::keyboard::KeyCode;

use crate::controls;
use crate::effects::Effects;
use crate::game_window::GameWindow;
use crate::hud::HudButton;
use crate::play::{Frame, Play};
use crate::pointer::Pointer;
use crate::presenter;
use crate::scenario;
use crate::session::{Command, Session, Stage};
use crate::world::World;

/// What the renderer already has, so that nothing unchanged is sent again.
#[derive(Default)]
struct Sent {
    /// The revision of the plan and whether the battle goes on.
    marks: Option<(u64, bool)>,
    barriers: Vec<BarrierShape>,
    paints: Vec<(usize, HousePaint)>,
    lines: Vec<Line>,
    ranges: Vec<Reach>,
    hovered_range: Option<Reach>,
    has_heights: bool,
    has_effects: bool,
    /// The standing residents of the preparation.
    has_residents: bool,
}

pub struct DefencePlay {
    session: Session,
    /// The city of the battle. `None` before it.
    world: Option<World>,
    effects: Effects,
    sent: Sent,
    /// Kept to make the ground of the other waves.
    city: Arc<CityMap>,
    /// The window has still to turn to the arena of a new wave.
    is_new_arena: bool,
    /// Every start takes a new one, so that the outbreak begins in a new place.
    new_seed: fn() -> u64,
}

impl DefencePlay {
    pub fn new(session: Session, city: Arc<CityMap>, new_seed: fn() -> u64) -> Self {
        Self {
            session,
            world: None,
            effects: Effects::default(),
            sent: Sent::default(),
            city,
            is_new_arena: false,
            new_seed,
        }
    }

    /// Starts in the middle of a battle that has been lived through without a window.
    pub fn in_battle(
        mut session: Session,
        crowd: Crowd,
        city: Arc<CityMap>,
        new_seed: fn() -> u64,
    ) -> Self {
        session.button(HudButton::Ready);
        let mut play = Self::new(session, city, new_seed);
        play.world = Some(World::start(move || crowd));
        play
    }

    fn carry_out(&mut self, command: Option<Command>) {
        match command {
            None => {}
            Some(Command::Start) => self.start_battle(),
            Some(Command::Deploy(kind, house)) => {
                if let Some(world) = &self.world {
                    world.deploy(kind, house);
                }
            }
            Some(Command::Restart) => self.leave_battle(),
            Some(Command::NextWave) => {
                if let Some(surface) = self.session.next_surface() {
                    let ground = scenario::ground(self.city.clone(), surface);
                    self.session.next_wave(ground, (self.new_seed)());
                    self.enter_new_arena();
                }
            }
            Some(Command::StartOver) => {
                let ground = scenario::ground(self.city.clone(), WAVES[0].surface);
                self.session.start_over(ground, (self.new_seed)());
                self.enter_new_arena();
            }
        }
    }

    fn leave_battle(&mut self) {
        self.world = None;
        self.effects.clear();
        self.sent.has_residents = false;
    }

    fn enter_new_arena(&mut self) {
        self.leave_battle();
        self.is_new_arena = true;
    }

    fn start_battle(&mut self) {
        let seed = (self.new_seed)();
        self.world = Some(World::start(battle_crowd(&self.session, seed)));
    }

    /// Shows the next moment of the battle if its time has come and it is ready.
    fn advance_battle(
        &mut self,
        elapsed: Duration,
        window: &mut GameWindow,
    ) -> Result<Vec<Duration>, Box<dyn Error>> {
        let (Stage::Battle(_), Some(world)) = (self.session.stage(), &self.world) else {
            return Ok(Vec::new());
        };
        self.session.clock.advance(elapsed);
        if !self.session.clock.is_moment_over() {
            return Ok(Vec::new());
        }
        let Some(moment) = world.next_moment(self.session.clock.steps_per_moment())? else {
            return Ok(Vec::new());
        };
        self.session.clock.start_moment();
        window.renderer_mut().set_dots(&moment.dots)?;
        self.effects.add(moment.events);
        self.session.take_report(moment.report);
        Ok(moment.step_times)
    }

    fn pointer(&self, window: &GameWindow, cursor: PhysicalPosition<f64>) -> Option<Pointer> {
        if window.is_over_text(cursor) {
            return None;
        }
        let skyline = self.session.ground().skyline();
        let point = 2.0 / window.size_in_points().x;
        Pointer::new(&window.camera, skyline, window.cursor(cursor), point)
    }

    /// Sends what has changed to the renderer and the panel.
    fn show(&mut self, frame: Frame, window: &mut GameWindow) -> Result<(), RenderError> {
        let pointer = frame.cursor.and_then(|cursor| self.pointer(window, cursor));
        window.hud.show(presenter::hud_state(&self.session));
        window.hud.show_legend(presenter::legend(&self.session));
        window
            .hud
            .show_pinned(presenter::pinned_card(&self.session));
        let tip = pointer.and_then(|at| presenter::tip(&self.session, &at));
        let place = frame.cursor.map(|cursor| window.ns_point(cursor));
        window.hud.show_tip(place.zip(tip));
        window.overlay.show_frame_rate(frame.frame_rate);
        self.show_city(pointer.as_ref(), window)
    }

    fn show_city(
        &mut self,
        pointer: Option<&Pointer>,
        window: &mut GameWindow,
    ) -> Result<(), RenderError> {
        let renderer = window.renderer_mut();
        let is_preparation = matches!(self.session.stage(), Stage::Preparation);
        if is_preparation && !self.sent.has_residents {
            let residents = self.session.plan().residents().iter();
            let dots: Vec<Dot> = residents
                .map(|&place| Dot::new(place, place, DotLook::Healthy))
                .collect();
            renderer.set_dots(&dots)?;
            self.sent.has_residents = true;
        }
        let marks = (self.session.revision(), is_preparation);
        if self.sent.marks != Some(marks) {
            let marks_on_ground = presenter::ground_marks(self.session.survey(), is_preparation);
            renderer.set_ground_marks(Some(&marks_on_ground))?;
            self.sent.marks = Some(marks);
        }
        let barriers = presenter::barriers(&self.session, pointer);
        if self.sent.barriers != barriers {
            renderer.set_barriers(&barriers)?;
            self.sent.barriers = barriers;
        }
        let paints = presenter::paints(&self.session, pointer);
        if self.sent.paints != paints {
            renderer.paint_houses(&paints)?;
            self.sent.paints = paints;
        }
        let lines = presenter::lines(&self.session, pointer);
        if self.sent.lines != lines {
            renderer.set_lines(&lines)?;
            self.sent.lines = lines;
        }
        let ranges = presenter::ranges(&self.session);
        if self.sent.ranges != ranges {
            renderer.set_ranges(&ranges)?;
            self.sent.ranges = ranges;
        }
        let hovered_range = presenter::hovered_range(&self.session, pointer);
        if self.sent.hovered_range != hovered_range {
            renderer.set_hovered_range(hovered_range.as_ref())?;
            self.sent.hovered_range = hovered_range;
        }
        let shows_heights = self.session.are_heights_shown();
        if self.sent.has_heights != shows_heights {
            renderer.show_heights(shows_heights)?;
            self.sent.has_heights = shows_heights;
        }
        let effects = self.effects.shown();
        if self.sent.has_effects || !effects.is_empty() {
            renderer.set_effects(&effects)?;
            self.sent.has_effects = !effects.is_empty();
        }
        Ok(())
    }
}

/// Makes the crowd of a battle of this session. That takes a while, so the caller chooses when.
pub fn battle_crowd(session: &Session, seed: u64) -> impl FnOnce() -> Crowd + Send + use<> {
    let ground = session.ground().clone();
    let residents = session.plan().residents().to_vec();
    let defences = session.plan().defences().clone();
    let outbreaks = session.wave().outbreaks;
    move || Crowd::new(ground, &residents, &defences, seed).with_outbreaks(outbreaks)
}

impl Play for DefencePlay {
    fn help(&self) -> &'static str {
        controls::DEFENCE_HELP
    }

    fn open(&mut self, window: &mut GameWindow) -> Result<(), Box<dyn Error>> {
        let arena = self.session.ground().arena();
        window.renderer_mut().set_arena(arena);
        // The heights of the new arena are still to be shown.
        self.sent.has_heights = false;
        // The player may have turned the camera, and the arena is looked over from the south.
        let size: Vec2 = window.size_in_points();
        window.camera = Camera::new(self.city.size);
        window.camera.set_aspect(size.x, size.y);
        scenario::look_over_arena(&mut window.camera, arena, size);
        Ok(())
    }

    fn advance(
        &mut self,
        frame: Frame,
        window: &mut GameWindow,
    ) -> Result<Vec<Duration>, Box<dyn Error>> {
        if std::mem::take(&mut self.is_new_arena) {
            self.open(window)?;
        }
        self.effects.advance(frame.elapsed);
        let step_times = self.advance_battle(frame.elapsed, window)?;
        self.show(frame, window)?;
        Ok(step_times)
    }

    fn progress(&self) -> f32 {
        match self.session.stage() {
            Stage::Battle(_) => self.session.clock.progress(),
            // Nothing moves before the battle and after it.
            Stage::Preparation | Stage::Result(..) => 1.0,
        }
    }

    fn steps_per_second(&self) -> u32 {
        STEPS_PER_SECOND * self.session.clock.steps_per_moment()
    }

    fn can_start_over(&self) -> bool {
        true
    }

    fn battle_census(&self) -> Option<Census> {
        match self.session.stage() {
            Stage::Preparation => None,
            Stage::Battle(battle) | Stage::Result(battle, _) => Some(battle.report.census),
        }
    }

    fn has_ended(&self) -> bool {
        matches!(self.session.stage(), Stage::Result(..))
    }

    fn key(&mut self, key: KeyCode) {
        let command = self.session.key(key);
        self.carry_out(command);
    }

    fn button(&mut self, button: HudButton) {
        let command = self.session.button(button);
        self.carry_out(command);
    }

    fn click(&mut self, window: &GameWindow, cursor: PhysicalPosition<f64>) {
        let command = self
            .pointer(window, cursor)
            .and_then(|at| self.session.click(&at));
        self.carry_out(command);
    }

    fn right_click(&mut self, window: &GameWindow, cursor: PhysicalPosition<f64>) {
        if let Some(pointer) = self.pointer(window, cursor) {
            self.session.right_click(&pointer);
        }
    }
}

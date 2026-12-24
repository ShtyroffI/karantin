//! Where the game takes place, how it starts and from where the player looks first.

use std::sync::Arc;

use game::{Plan, WAVES};
use glam::{Vec2, Vec3};
use render::Camera;
use sim::arena::Arena;
use sim::city::CityMap;
use sim::defences::GATE_LENGTH;
use sim::ground::Ground;
use sim::troops::TroopKind;

/// Beside the Rozhdestvenskaya and Pokrovskaya streets. The map is centred here.
const ARENA_CENTER: Vec2 = Vec2::ZERO;
/// Of the city without a defence. Larger circles make every step much slower.
const FREE_SURFACE: f32 = 16_000_000.0;

/// Radians from a straight look down at the start.
const START_TILT: f32 = 0.3;
/// Points at the top of the window taken by the text.
const TOP_TEXT: f32 = 52.0;
/// The panel takes this part of the window at the bottom, but not less than so many points.
const PANEL_PART: f32 = 0.22;
const SMALLEST_PANEL: f32 = 140.0;

/// Enough for all of the measured defence, whatever the game starts with.
const MEASURED_MONEY: u32 = 3000;
/// Half the side of the zone of the measured battle, which covers 17% of the arena.
const MEASURED_HALF_SIDE: f32 = 206.0;
/// Its middle is this far from the middle of the arena.
const MEASURED_SHIFT: Vec2 = Vec2::new(100.0, -50.0);
/// Troops beside the gates of the measured battle.
const MEASURED_GUARD: [TroopKind; 3] = [TroopKind::Garrison, TroopKind::Turret, TroopKind::Sniper];

/// The ground of a wave with an arena of this many square metres.
pub fn ground(city: Arc<CityMap>, surface: f32) -> Arc<Ground> {
    let arena = Arena::with_surface(ARENA_CENTER, surface);
    Arc::new(Ground::new(city, arena))
}

/// The wide surroundings of the arena, where the free city lives.
pub fn free_ground(city: Arc<CityMap>) -> Arc<Ground> {
    let arena = Arena::with_surface(ARENA_CENTER, FREE_SURFACE);
    Arc::new(Ground::new(city, arena))
}

/// Nothing is built yet, and the residents stand beside their houses.
pub fn new_plan(ground: &Arc<Ground>, seed: u64) -> Plan {
    Plan::new(ground.clone(), ground.settle(WAVES[0].residents(), seed))
}

/// A fixed defence for measurements: a square zone with a gate in each side and troops beside
/// three of the gates. The fourth is left open, otherwise the outbreak is put down before the
/// measurement starts.
pub fn measured_plan(ground: &Arc<Ground>, seed: u64) -> Plan {
    let residents = ground.settle(WAVES[0].residents(), seed);
    let mut plan = Plan::with_money(
        ground.clone(),
        residents,
        Default::default(),
        MEASURED_MONEY,
    );
    let middle = ground.arena().center + MEASURED_SHIFT;
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|corner| middle + Vec2::from(corner) * MEASURED_HALF_SIDE);
    // The budget is enough for all of this, and a refused part would only be missing.
    let _ = plan.add_zone(&corners);
    for side in 0..corners.len() {
        add_gate_near(
            &mut plan,
            corners[side],
            corners[(side + 1) % corners.len()],
        );
    }
    let gates: Vec<Vec2> = plan.defences().gates.iter().take(3).copied().collect();
    for kind in MEASURED_GUARD {
        for &gate in &gates {
            add_troop_near(&mut plan, ground, kind, gate);
        }
    }
    plan
}

/// As near to the middle of the side as houses and water allow.
fn add_gate_near(plan: &mut Plan, start: Vec2, end: Vec2) {
    let middle = start.midpoint(end);
    let along = (end - start).normalize_or_zero() * GATE_LENGTH;
    let tries = (0..20).flat_map(|step| [step as f32, -(step as f32)]);
    let place = tries
        .filter_map(|step| plan.gate_place(middle + along * step, 1.0).ok())
        .next();
    if let Some(place) = place {
        let _ = plan.add_gate(place);
    }
}

fn add_troop_near(plan: &mut Plan, ground: &Ground, kind: TroopKind, place: Vec2) {
    let buildings = ground.city().buildings.iter().enumerate();
    let distance = |house: usize| {
        ground.house(house).map_or(f32::INFINITY, |building| {
            building.footprint.middle().distance_squared(place)
        })
    };
    let nearest = buildings
        .map(|(house, _)| house)
        .filter(|&house| plan.check_troop(kind, house).is_ok())
        .min_by(|&a, &b| distance(a).total_cmp(&distance(b)));
    if let Some(house) = nearest {
        let _ = plan.add_troop(kind, house);
    }
}

/// Looks almost straight down, so that the whole arena is seen between the text and the panel.
/// `window` is in points.
pub fn look_over_arena(camera: &mut Camera, arena: Arena, window: Vec2) {
    let panel = (window.y * PANEL_PART).max(SMALLEST_PANEL);
    let free = (window.y - panel - TOP_TEXT).max(window.y / 2.0);
    // The free part and its middle in camera coordinates, from -1 to 1 with `y` up.
    let wanted = 2.0 * free / window.y;
    let middle = 1.0 - 2.0 * (TOP_TEXT + free / 2.0) / window.y;

    camera.lean(f32::NEG_INFINITY);
    camera.lean(START_TILT);
    camera.look_at(arena.center);
    for _ in 0..3 {
        let (low, high) = seen_bounds(camera, arena);
        let size = high - low;
        camera.zoom((size.y / wanted).max(size.x / 2.0));
    }
    // The near half looks larger, so the middle of what is seen is not the middle of the arena.
    let (low, high) = seen_bounds(camera, arena);
    camera.drag(low.midpoint(high), Vec2::new(0.0, middle));
}

/// The corners of the arena on the screen, in camera coordinates.
fn seen_bounds(camera: &Camera, arena: Arena) -> (Vec2, Vec2) {
    let to_screen = camera.view_projection();
    let on_screen = |side: Vec2| {
        let place: Vec3 = (arena.center + side * arena.radius).extend(0.0);
        to_screen.project_point3(place).truncate()
    };
    let low = Vec2::new(on_screen(Vec2::NEG_X).x, on_screen(Vec2::NEG_Y).y);
    let high = Vec2::new(on_screen(Vec2::X).x, on_screen(Vec2::Y).y);
    (low, high)
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Vec2 = Vec2::new(1440.0, 900.0);

    #[test]
    fn the_arena_of_every_wave_fits_the_city_and_houses_all_its_residents() {
        let city: Arc<CityMap> = Arc::new(ron::from_str(crate::NIZHNY_CENTER).unwrap());

        for wave in &WAVES {
            let ground = ground(city.clone(), wave.surface);
            let arena = ground.arena();
            let room = city.size / 2.0 - arena.center.abs();

            assert!(room.min_element() >= arena.radius, "{}", wave.surface);
            let residents = wave.residents();
            assert_eq!(ground.settle(residents, 1).len(), residents);
        }
    }

    #[test]
    fn the_arena_of_every_wave_is_seen_above_the_panel() {
        let windows = [WINDOW, Vec2::new(640.0, 400.0)];
        for (window, wave) in windows
            .iter()
            .flat_map(|&w| WAVES.iter().map(move |v| (w, v)))
        {
            let mut camera = Camera::new(Vec2::splat(7700.0));
            camera.set_aspect(window.x, window.y);
            let arena = Arena::with_surface(ARENA_CENTER, wave.surface);

            look_over_arena(&mut camera, arena, window);

            let height_of = |side: Vec2| {
                let place = (arena.center + side * arena.radius).extend(0.0);
                let y = camera.view_projection().project_point3(place).y;
                (1.0 - y) / 2.0 * window.y
            };
            let panel = (window.y * PANEL_PART).max(SMALLEST_PANEL);
            assert!(height_of(Vec2::Y) > 40.0, "{window} {}", wave.surface);
            assert!(
                height_of(Vec2::NEG_Y) < window.y - panel + 1.0,
                "{window} {}",
                wave.surface
            );
            assert!(height_of(Vec2::NEG_Y) - height_of(Vec2::Y) > (window.y - panel) / 2.0);
        }
    }
}

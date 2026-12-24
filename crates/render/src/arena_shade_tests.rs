//! The part of the city outside the arena is grey.

use glam::{Vec2, Vec3};
use sim::arena::Arena;
use sim::city::CityMap;

use crate::renderer::Renderer;
use crate::test_scene::*;

/// Green ground with a house inside the arena and one outside it.
fn green_city() -> CityMap {
    let mut city = city(vec![
        block(Vec2::new(-30.0, -10.0), Vec2::new(-10.0, 10.0), 10.0),
        block(Vec2::new(60.0, -10.0), Vec2::new(80.0, 10.0), 10.0),
    ]);
    city.greenery = vec![block(Vec2::splat(-200.0), Vec2::splat(200.0), 0.0).footprint];
    city
}

/// Colours of the ground and the roof inside, then of the ground and the roof outside.
fn colors(arena: Option<Arena>) -> [[u8; 3]; 4] {
    let camera = camera(300.0, 0.0);
    let mut renderer = Renderer::new(&green_city()).unwrap();
    if let Some(arena) = arena {
        renderer.set_arena(arena);
    }
    let picture = snapshot(&mut renderer, &camera);
    [
        Vec3::new(0.0, 30.0, 0.0),
        Vec3::new(-20.0, 0.0, 10.0),
        Vec3::new(70.0, 30.0, 0.0),
        Vec3::new(70.0, 0.0, 10.0),
    ]
    .map(|place| color_of(&picture, &camera, place))
}

fn is_grey([red, green, blue]: [u8; 3]) -> bool {
    red.abs_diff(green) <= 2 && green.abs_diff(blue) <= 2
}

#[test]
fn a_place_outside_the_arena_is_grey_and_dark_and_inside_is_not() {
    let whole = colors(None);
    let cut = colors(Some(Arena {
        center: Vec2::ZERO,
        radius: 45.0,
    }));

    assert_eq!(cut[0], whole[0]);
    assert_eq!(cut[1], whole[1]);
    assert!(is_grey(cut[2]) && cut[2][1] < whole[2][1]);
    assert!(is_grey(cut[3]) && cut[3][1] < whole[3][1]);
}

#[test]
fn an_arena_that_is_everywhere_changes_nothing() {
    assert_eq!(colors(Some(Arena::everywhere())), colors(None));
}

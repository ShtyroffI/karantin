//! Draws the city into a BMP picture without a window.
//!
//! `cargo run --release -p render --example snapshot -- MAP OUTPUT PEOPLE STEPS [EAST NORTH DISTANCE HEADING TILT]`
//!
//! STEPS is how long the city lives before the picture, 20 steps are one second.
//! The outbreak starts after ten seconds.

use std::error::Error;
use std::sync::Arc;
use std::{env, fs};

use glam::Vec2;
use render::{Camera, Dot, DotLook, PixelSize, Renderer, Snapshot};
use sim::arena::Arena;
use sim::city::CityMap;
use sim::crowd::Crowd;
use sim::defences::Defences;
use sim::ground::Ground;
use sim::person::Health;

const SIZE: PixelSize = PixelSize {
    width: 2560,
    height: 1600,
};

const SEED: u64 = 1;
/// People live in this circle around the centre of the map, in square metres, as in the free mode.
const ARENA_SURFACE: f32 = 16_000_000.0;

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [map, output, people, steps, view @ ..] = arguments.as_slice() else {
        return Err("expected a map file, an output file, a number of people and steps".into());
    };
    let city: Arc<CityMap> = Arc::new(ron::from_str(&fs::read_to_string(map)?)?);
    let camera = camera(&city, view)?;
    let arena = Arena::with_surface(Vec2::ZERO, ARENA_SURFACE);
    let ground = Arc::new(Ground::new(city.clone(), arena));
    let residents = ground.settle(people.parse()?, SEED);
    let mut crowd = Crowd::new(ground, &residents, &Defences::default(), SEED);
    for _ in 0..steps.parse()? {
        crowd.step();
    }
    let dots: Vec<Dot> = crowd
        .people()
        .iter()
        .filter_map(|person| {
            let look = look(person.health)?;
            Some(Dot::new(person.position, person.position, look))
        })
        .collect();
    let mut renderer = Renderer::new(&city)?;
    renderer.set_dots(&dots)?;

    fs::write(output, bmp(&renderer.snapshot(SIZE, &camera, 1.0)?)?)?;
    Ok(())
}

/// The dead are not drawn.
fn look(health: Health) -> Option<DotLook> {
    match health {
        Health::Healthy => Some(DotLook::Healthy),
        Health::Bitten => Some(DotLook::Bitten),
        Health::Zombie => Some(DotLook::Zombie),
        Health::Dead => None,
    }
}

fn camera(city: &CityMap, view: &[String]) -> Result<Camera, Box<dyn Error>> {
    let mut camera = Camera::new(city.size);
    camera.set_aspect(SIZE.width as f32, SIZE.height as f32);
    if view.is_empty() {
        return Ok(camera);
    }
    let numbers = view
        .iter()
        .map(|number| number.parse())
        .collect::<Result<Vec<f32>, _>>()?;
    let &[east, north, distance, heading, tilt] = numbers.as_slice() else {
        return Err("a view needs five numbers".into());
    };
    camera.look_at(Vec2::new(east, north));
    camera.zoom(distance / camera.distance());
    camera.turn(heading.to_radians());
    camera.lean(f32::NEG_INFINITY);
    camera.lean(tilt.to_radians());
    Ok(camera)
}

fn bmp(picture: &Snapshot) -> Result<Vec<u8>, Box<dyn Error>> {
    const HEADER: u32 = 54;
    let size = u32::try_from(picture.pixels.len())?;
    let width = i32::try_from(picture.size.width)?;
    let height = i32::try_from(picture.size.height)?;

    let mut file = Vec::with_capacity(picture.pixels.len() + HEADER as usize);
    file.extend(b"BM");
    file.extend(
        [HEADER + size, 0, HEADER, 40]
            .map(u32::to_le_bytes)
            .concat(),
    );
    // A negative height means that rows go from top to bottom.
    file.extend([width, -height].map(i32::to_le_bytes).concat());
    file.extend([1_u16, 32].map(u16::to_le_bytes).concat());
    file.extend([0, size, 0, 0, 0, 0].map(u32::to_le_bytes).concat());
    file.extend(&picture.pixels);
    Ok(file)
}

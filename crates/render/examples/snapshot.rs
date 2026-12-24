//! Draws the city into a BMP picture without a window.
//!
//! `cargo run --release -p render --example snapshot -- MAP OUTPUT [EAST NORTH DISTANCE HEADING TILT]`

use std::error::Error;
use std::{env, fs};

use glam::Vec2;
use render::{Camera, PixelSize, Renderer, Snapshot};
use sim::city::CityMap;

const SIZE: PixelSize = PixelSize {
    width: 2560,
    height: 1600,
};

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [map, output, view @ ..] = arguments.as_slice() else {
        return Err("expected a map file and an output file".into());
    };
    let city: CityMap = ron::from_str(&fs::read_to_string(map)?)?;
    let camera = camera(&city, view)?;
    let mut renderer = Renderer::new(&city)?;

    fs::write(output, bmp(&renderer.snapshot(SIZE, &camera)?)?)?;
    Ok(())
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

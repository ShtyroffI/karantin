//! Ground that the troops reach, worked out once on a grid and shown as tint and outline.

use std::ffi::c_void;
use std::num::NonZeroUsize;
use std::ops::RangeInclusive;
use std::ptr::NonNull;
use std::thread;

use glam::{Vec2, Vec4};
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::*;
use sim::city::{Area, Building};
use sim::defences::edges;
use sim::troops::TroopKind;

use crate::color;
use crate::error::RenderError;
use crate::pipeline::Layer;
use crate::renderer::Encoder;
use crate::targets::{PixelSize, texture_descriptor};

const FIRST_TEXTURE: usize = 0;
const LAST_TEXTURE: usize = 1;
const RANGE_STYLE: usize = 2;
const CORNERS_OF_A_QUAD: usize = 6;
const KINDS: usize = TroopKind::ALL.len();
/// Channels of the first texture. The last kind has a texture of its own.
const FIRST_KINDS: usize = KINDS - 1;

/// Side of a cell, metres.
const CELL: f32 = 4.0;
/// Metres kept on both sides of a border. Must match `RANGE_DEPTH` in `shaders.metal`.
const DEPTH: f32 = 16.0;
/// How far beyond the range cells are still worked out. A jump in the field would be seen as
/// a border.
const MARGIN: f32 = DEPTH + CELL;
const FILL_OPACITY: f32 = 0.14;
const OUTLINE_OPACITY: f32 = 0.9;
const OUTLINE_POINTS: f32 = 1.5;

/// What one troop reaches.
#[derive(Clone, Debug, PartialEq)]
pub struct Reach {
    pub kind: TroopKind,
    /// Index in `CityMap::buildings`.
    pub house: usize,
    /// Metres from the outer walls of the house.
    pub range: RangeInclusive<f32>,
}

/// A reach with what is needed to skip most cells quickly.
struct Spot<'a> {
    kind: usize,
    footprint: &'a Area,
    nearest: f32,
    farthest: f32,
    /// A circle around the outline.
    center: Vec2,
    radius: f32,
}

impl<'a> Spot<'a> {
    /// `None` for houses that do not exist and ranges that hold nothing.
    fn new(reach: &Reach, buildings: &'a [Building]) -> Option<Self> {
        let footprint = &buildings.get(reach.house)?.footprint;
        let (nearest, farthest) = (*reach.range.start(), *reach.range.end());
        if reach.range.is_empty() || !farthest.is_finite() {
            return None;
        }
        let (south_west, north_east) = footprint.bounds();
        let center = (south_west + north_east) / 2.0;
        let corners = footprint.outline().iter();
        Some(Self {
            kind: TroopKind::ALL.iter().position(|&kind| kind == reach.kind)?,
            footprint,
            nearest,
            farthest,
            center,
            radius: corners.fold(0.0, |radius, corner| radius.max(center.distance(*corner))),
        })
    }

    /// Radius of the circle around the centre outside which no cell is touched.
    fn outer(&self) -> f32 {
        self.radius + self.farthest + MARGIN
    }

    /// How many metres inside the range the point is, negative outside, cut to `DEPTH`.
    /// `None` when it is so far outside that the cell need not change.
    fn inside(&self, point: Vec2) -> Option<f32> {
        // The distance to the outline lies between these two.
        let from_center = point.distance(self.center);
        let (low, high) = (from_center - self.radius, from_center + self.radius);
        let has_hole = self.nearest > 0.0;
        if self.farthest - low <= -DEPTH || has_hole && high - self.nearest <= -DEPTH {
            return None;
        }
        if self.farthest - high >= DEPTH && (!has_hole || low - self.nearest >= DEPTH) {
            return Some(DEPTH);
        }
        let distance = self.distance(point);
        let mut inside = self.farthest - distance;
        if has_hole {
            inside = inside.min(distance - self.nearest);
        }
        Some(inside.clamp(-DEPTH, DEPTH))
    }

    fn distance(&self, point: Vec2) -> f32 {
        if self.nearest <= 0.0 && self.is_under(point) {
            return 0.0;
        }
        edges(self.footprint.outline())
            .map(|edge| edge.distance(point))
            .fold(f32::INFINITY, f32::min)
    }

    /// Inside the outer outline, courtyards included.
    fn is_under(&self, point: Vec2) -> bool {
        let crossings = edges(self.footprint.outline()).filter(|edge| {
            let (start, end) = (edge.start, edge.end);
            (start.y > point.y) != (end.y > point.y)
                && point.x < start.x + (point.y - start.y) / (end.y - start.y) * (end.x - start.x)
        });
        crossings.count() % 2 == 1
    }
}

/// For every cell and kind the largest "metres inside" of its troops, as a byte.
/// Zero is outside by `DEPTH` or more.
struct Field {
    south_west: Vec2,
    columns: usize,
    rows: usize,
    /// Rows from south to north, cells from west to east.
    cells: Vec<[u8; KINDS]>,
}

impl Field {
    /// `None` when nothing reaches anywhere on the map. The map ends `half_map` from its middle.
    fn new(all: &[Reach], buildings: &[Building], half_map: Vec2) -> Option<Self> {
        let spots: Vec<Spot> = all
            .iter()
            .filter_map(|reach| Spot::new(reach, buildings))
            .collect();
        let (low, high) =
            spots
                .iter()
                .fold((Vec2::INFINITY, Vec2::NEG_INFINITY), |(low, high), spot| {
                    (
                        low.min(spot.center - spot.outer()),
                        high.max(spot.center + spot.outer()),
                    )
                });
        // The balance may hold any range, and the grid must fit into the memory.
        let (low, high) = (low.max(-half_map), high.min(half_map));
        if !low.cmplt(high).all() {
            return None;
        }
        let size = ((high - low) / CELL).ceil();
        let (columns, rows) = (size.x as usize, size.y as usize);
        let mut field = Self {
            south_west: low,
            columns,
            rows,
            cells: vec![[0; KINDS]; columns * rows],
        };
        field.fill(&spots);
        Some(field)
    }

    /// Bands of rows are filled side by side: a large defence has too much to do for one core.
    fn fill(&mut self, spots: &[Spot]) {
        let threads = thread::available_parallelism().map_or(1, NonZeroUsize::get);
        let band_rows = self.rows.div_ceil(threads);
        let (south_west, columns) = (self.south_west, self.columns);
        thread::scope(|scope| {
            let bands = self.cells.chunks_mut(band_rows * columns);
            for (index, cells) in bands.enumerate() {
                let north_of_start = (index * band_rows) as f32 * CELL;
                let mut band = Band {
                    south_west: south_west + Vec2::new(0.0, north_of_start),
                    columns,
                    cells,
                };
                scope.spawn(move || spots.iter().for_each(|spot| band.add(spot)));
            }
        });
    }
}

/// Some rows of a field.
struct Band<'a> {
    south_west: Vec2,
    columns: usize,
    cells: &'a mut [[u8; KINDS]],
}

impl Band<'_> {
    fn add(&mut self, spot: &Spot) {
        let outer = spot.outer();
        let rows = self.cells.len() / self.columns;
        let first_row = cell_of(spot.center.y - outer - self.south_west.y, rows);
        let last_row = cell_of(spot.center.y + outer - self.south_west.y, rows);
        for row in first_row..=last_row {
            let north = self.south_west.y + (row as f32 + 0.5) * CELL;
            let half = (outer * outer - (north - spot.center.y).powi(2))
                .max(0.0)
                .sqrt();
            let west = spot.center.x - half - self.south_west.x;
            let east = spot.center.x + half - self.south_west.x;
            for column in cell_of(west, self.columns)..=cell_of(east, self.columns) {
                let value = &mut self.cells[row * self.columns + column][spot.kind];
                if *value == u8::MAX {
                    continue;
                }
                let east_of_start = (column as f32 + 0.5) * CELL;
                let point = Vec2::new(self.south_west.x + east_of_start, north);
                if let Some(inside) = spot.inside(point) {
                    *value = (*value).max(byte_of(inside));
                }
            }
        }
    }
}

/// The row or column at so many metres from the start of the grid, kept inside it.
fn cell_of(metres: f32, count: usize) -> usize {
    ((metres / CELL).max(0.0) as usize).min(count - 1)
}

fn byte_of(inside: f32) -> u8 {
    ((inside + DEPTH) / (2.0 * DEPTH) * f32::from(u8::MAX)).round() as u8
}

/// Must match `RangeStyle` in `shaders.metal`.
#[repr(C)]
struct RangeStyle {
    south_west: Vec2,
    /// Width and height of the whole grid in metres.
    extent: Vec2,
    /// Of each kind. The last number is the opacity of the outline.
    colors: [Vec4; KINDS],
    fill_opacity: f32,
    outline_points: f32,
}

type Texture = Retained<ProtocolObject<dyn MTLTexture>>;

/// Ranges in video memory.
pub struct LoadedRanges {
    first: Texture,
    last: Texture,
    style: RangeStyle,
}

impl LoadedRanges {
    /// Every kind in its own colour. `None` when nothing reaches anywhere.
    pub fn in_kind_colors(
        device: &ProtocolObject<dyn MTLDevice>,
        all: &[Reach],
        buildings: &[Building],
        half_map: Vec2,
    ) -> Result<Option<Self>, RenderError> {
        let colors = TroopKind::ALL.map(|kind| color::range(kind).extend(OUTLINE_OPACITY));
        Self::new(device, all, buildings, half_map, colors)
    }

    /// The range under the cursor, in one colour whatever the kind.
    pub fn hovered(
        device: &ProtocolObject<dyn MTLDevice>,
        one: &Reach,
        buildings: &[Building],
        half_map: Vec2,
    ) -> Result<Option<Self>, RenderError> {
        let colors = [color::HOVERED_RANGE; KINDS];
        Self::new(
            device,
            std::slice::from_ref(one),
            buildings,
            half_map,
            colors,
        )
    }

    fn new(
        device: &ProtocolObject<dyn MTLDevice>,
        all: &[Reach],
        buildings: &[Building],
        half_map: Vec2,
        colors: [Vec4; KINDS],
    ) -> Result<Option<Self>, RenderError> {
        let Some(field) = Field::new(all, buildings, half_map) else {
            return Ok(None);
        };
        let size = PixelSize {
            width: field.columns,
            height: field.rows,
        };
        let first: Vec<[u8; FIRST_KINDS]> = field
            .cells
            .iter()
            .map(|cell| std::array::from_fn(|kind| cell[kind]))
            .collect();
        let last: Vec<u8> = field.cells.iter().map(|cell| cell[FIRST_KINDS]).collect();
        Ok(Some(Self {
            first: texture(device, MTLPixelFormat::RGBA8Unorm, size, &first)?,
            last: texture(device, MTLPixelFormat::R8Unorm, size, &last)?,
            style: RangeStyle {
                south_west: field.south_west,
                extent: Vec2::new(field.columns as f32, field.rows as f32) * CELL,
                colors,
                fill_opacity: FILL_OPACITY,
                outline_points: OUTLINE_POINTS,
            },
        }))
    }

    /// Draws one quad over the grid. The layer decides whether it is tint or outline.
    pub fn draw(&self, encoder: &Encoder, layer: &Layer) {
        layer.apply(encoder);
        let style = NonNull::from(&self.style).cast::<c_void>();
        // SAFETY: Metal copies the style during the call, its layout matches the shader, and
        // the vertex shader makes the corners of the quad by itself.
        unsafe {
            encoder.setVertexBytes_length_atIndex(style, size_of::<RangeStyle>(), RANGE_STYLE);
            encoder.setFragmentBytes_length_atIndex(style, size_of::<RangeStyle>(), RANGE_STYLE);
            encoder.setFragmentTexture_atIndex(Some(&self.first), FIRST_TEXTURE);
            encoder.setFragmentTexture_atIndex(Some(&self.last), LAST_TEXTURE);
            encoder.drawPrimitives_vertexStart_vertexCount(
                MTLPrimitiveType::Triangle,
                0,
                CORNERS_OF_A_QUAD,
            );
        }
    }
}

/// `cells` are rows of texels of the format, one entry each.
fn texture<T>(
    device: &ProtocolObject<dyn MTLDevice>,
    format: MTLPixelFormat,
    size: PixelSize,
    cells: &[T],
) -> Result<Texture, RenderError> {
    let descriptor = texture_descriptor(format, size);
    descriptor.setStorageMode(MTLStorageMode::Shared);
    let texture = device
        .newTextureWithDescriptor(&descriptor)
        .ok_or(RenderError::OutOfVideoMemory("ranges"))?;
    let region = MTLRegion {
        origin: MTLOrigin { x: 0, y: 0, z: 0 },
        size: MTLSize {
            width: size.width,
            height: size.height,
            depth: 1,
        },
    };
    // SAFETY: `cells` holds one entry for every texel of the region.
    unsafe {
        texture.replaceRegion_mipmapLevel_withBytes_bytesPerRow(
            region,
            0,
            NonNull::from(cells).cast::<c_void>(),
            size.width * size_of::<T>(),
        );
    }
    Ok(texture)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::{Renderer, Snapshot};
    use crate::test_scene::*;
    use glam::Vec3;

    const HALF_MAP: Vec2 = Vec2::splat(1000.0);

    fn reach(kind: TroopKind, house: usize, range: RangeInclusive<f32>) -> Reach {
        Reach { kind, house, range }
    }

    /// Two small houses 60 m apart.
    fn two_houses() -> Vec<Building> {
        vec![
            block(Vec2::new(-35.0, -5.0), Vec2::new(-25.0, 5.0), 10.0),
            block(Vec2::new(25.0, -5.0), Vec2::new(35.0, 5.0), 10.0),
        ]
    }

    /// A house shaped like the letter L, 60 m along each leg.
    fn corner_house() -> Building {
        let corners = [(0, 0), (60, 0), (60, 15), (15, 15), (15, 60), (0, 60)];
        let outline = corners.map(|(east, north)| Vec2::new(east as f32, north as f32));
        Building {
            footprint: Area::new(outline.to_vec(), vec![]).unwrap(),
            height: 10.0,
        }
    }

    /// Mixes the four cells around the point, as the video chip does.
    fn metres_at(field: &Field, point: Vec2, kind: usize) -> f32 {
        let place = (point - field.south_west) / CELL - 0.5;
        let (west, south) = (place.x.floor(), place.y.floor());
        let cell = |column: f32, row: f32| {
            let column = column.clamp(0.0, field.columns as f32 - 1.0) as usize;
            let row = row.clamp(0.0, field.rows as f32 - 1.0) as usize;
            let byte = field.cells[row * field.columns + column][kind];
            f32::from(byte) / f32::from(u8::MAX) * 2.0 * DEPTH - DEPTH
        };
        let along = |row| {
            let (from, to) = (cell(west, row), cell(west + 1.0, row));
            from + (to - from) * (place.x - west)
        };
        let (from, to) = (along(south), along(south + 1.0));
        from + (to - from) * (place.y - south)
    }

    fn check_the_rule(range: RangeInclusive<f32>) {
        let buildings = vec![corner_house()];
        let outline = buildings[0].footprint.outline();
        let all = [reach(TroopKind::Mortar, 0, range.clone())];
        let field = Field::new(&all, &buildings, HALF_MAP).unwrap();
        let mut checked = [0, 0];
        for east in 0..200 {
            for north in 0..200 {
                let point = Vec2::new(east as f32, north as f32) * 2.3 - 200.0;
                let is_under = buildings[0].footprint.contains(point);
                let distance = if is_under && *range.start() == 0.0 {
                    0.0
                } else {
                    edges(outline)
                        .map(|edge| edge.distance(point))
                        .fold(f32::INFINITY, f32::min)
                };
                let borders = [*range.start(), *range.end()];
                let at_a_border = borders
                    .iter()
                    .any(|&border| border > 0.0 && (distance - border).abs() <= 0.5);
                if at_a_border {
                    continue;
                }
                let is_reached = range.contains(&distance);
                let shown = metres_at(&field, point, 1) > 0.0;
                assert_eq!(shown, is_reached, "{point} at {distance} m");
                checked[usize::from(is_reached)] += 1;
            }
        }
        assert!(checked.iter().all(|&count| count > 1000), "{checked:?}");
    }

    #[test]
    fn the_field_follows_the_walls_of_a_concave_house() {
        check_the_rule(0.0..=110.0);
    }

    #[test]
    fn the_field_of_a_mortar_is_a_ring() {
        check_the_rule(60.0..=140.0);
    }

    #[test]
    fn nothing_to_reach_makes_no_field() {
        let reversed = RangeInclusive::new(50.0, 10.0);
        let all = [
            reach(TroopKind::Sniper, 7, 0.0..=100.0),
            reach(TroopKind::Sniper, 0, reversed),
            reach(TroopKind::Sniper, 0, 0.0..=f32::INFINITY),
        ];

        assert!(Field::new(&all, &two_houses(), HALF_MAP).is_none());
        assert!(Field::new(&[], &two_houses(), HALF_MAP).is_none());
    }

    #[test]
    fn the_field_of_an_endless_range_ends_with_the_map() {
        let all = [reach(TroopKind::Sniper, 0, 0.0..=100_000.0)];

        let field = Field::new(&all, &two_houses(), HALF_MAP).unwrap();

        assert_eq!((field.columns, field.rows), (500, 500));
        assert!(field.cells.iter().all(|cell| cell[2] == u8::MAX));
    }

    /// The city with these ranges, seen from above.
    fn picture_of(all: &[Reach], hovered: Option<&Reach>) -> (Snapshot, crate::camera::Camera) {
        let camera = camera(400.0, 0.0);
        let mut renderer = renderer(two_houses());
        renderer.set_ranges(all).unwrap();
        renderer.set_hovered_range(hovered).unwrap();
        (snapshot(&mut renderer, &camera), camera)
    }

    fn ground(picture: &(Snapshot, crate::camera::Camera), east: f32, north: f32) -> [u8; 3] {
        color_of(&picture.0, &picture.1, Vec3::new(east, north, 0.0))
    }

    /// Whether anything differs within 3 m of the place.
    fn is_drawn_near(
        picture: &(Snapshot, crate::camera::Camera),
        bare: &(Snapshot, crate::camera::Camera),
        east: f32,
        north: f32,
    ) -> bool {
        (-3..=3).any(|step| {
            let north = north + step as f32;
            ground(picture, east, north) != ground(bare, east, north)
        })
    }

    #[test]
    fn a_range_is_tinted_and_outlined_in_the_colour_of_its_kind() {
        let bare = picture_of(&[], None);

        let shown = picture_of(&[reach(TroopKind::Depot, 0, 0.0..=40.0)], None);

        let [red, _, blue] = ground(&shown, -30.0, 25.0);
        assert!(red > blue + 20);
        assert_eq!(ground(&shown, 30.0, 25.0), ground(&bare, 30.0, 25.0));
        assert!(is_drawn_near(&shown, &bare, -30.0, 45.0));
    }

    #[test]
    fn spots_of_one_kind_merge_without_darkening_or_inner_outline() {
        let both = [
            reach(TroopKind::Garrison, 0, 0.0..=40.0),
            reach(TroopKind::Garrison, 1, 0.0..=40.0),
        ];

        let shown = picture_of(&both, None);

        let alone = ground(&shown, -30.0, 25.0);
        // In both spots, then where the border of the first one would run.
        assert_eq!(ground(&shown, 0.0, 10.0), alone);
        assert_eq!(ground(&shown, 10.0, 0.0), alone);
    }

    #[test]
    fn the_middle_of_a_mortar_ring_is_not_tinted() {
        let bare = picture_of(&[], None);

        let shown = picture_of(&[reach(TroopKind::Mortar, 0, 30.0..=60.0)], None);

        assert_eq!(ground(&shown, -30.0, 20.0), ground(&bare, -30.0, 20.0));
        assert_ne!(ground(&shown, -30.0, 50.0), ground(&bare, -30.0, 50.0));
    }

    #[test]
    fn the_hovered_range_is_only_an_outline() {
        let bare = picture_of(&[], None);

        let shown = picture_of(&[], Some(&reach(TroopKind::Turret, 0, 0.0..=40.0)));

        assert_eq!(ground(&shown, -30.0, 25.0), ground(&bare, -30.0, 25.0));
        assert!(is_drawn_near(&shown, &bare, -30.0, 45.0));
    }

    #[test]
    fn removed_ranges_leave_the_first_picture() {
        let camera = camera(400.0, 0.0);
        let mut renderer: Renderer = renderer(two_houses());
        let bare = snapshot(&mut renderer, &camera);
        let one = reach(TroopKind::Sniper, 1, 0.0..=40.0);

        renderer.set_ranges(std::slice::from_ref(&one)).unwrap();
        renderer.set_hovered_range(Some(&one)).unwrap();
        renderer.set_ranges(&[]).unwrap();
        renderer.set_hovered_range(None).unwrap();

        assert!(snapshot(&mut renderer, &camera).pixels == bare.pixels);
    }
}

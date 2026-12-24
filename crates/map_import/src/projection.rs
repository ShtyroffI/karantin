//! Equirectangular projection to metres around the centre of the map.

use glam::Vec2;

use crate::osm::LatLon;

const EARTH_RADIUS: f64 = 6_378_137.0;

#[derive(Clone, Copy, Debug)]
pub struct Bounds {
    south: f64,
    west: f64,
    north: f64,
    east: f64,
}

impl Bounds {
    pub fn new(south: f64, west: f64, north: f64, east: f64) -> Option<Self> {
        let latitudes = -90.0 <= south && south < north && north <= 90.0;
        let longitudes = -180.0 <= west && west < east && east <= 180.0;
        (latitudes && longitudes).then_some(Self {
            south,
            west,
            north,
            east,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Projection {
    centre: LatLon,
    lon_scale: f64,
    half_size: Vec2,
}

impl Projection {
    pub fn new(bounds: Bounds) -> Self {
        let centre = LatLon {
            lat: (bounds.south + bounds.north) / 2.0,
            lon: (bounds.west + bounds.east) / 2.0,
        };
        let mut projection = Self {
            centre,
            lon_scale: centre.lat.to_radians().cos(),
            half_size: Vec2::ZERO,
        };
        projection.half_size = projection.project(LatLon {
            lat: bounds.north,
            lon: bounds.east,
        });
        projection
    }

    pub fn project(&self, point: LatLon) -> Vec2 {
        let x = (point.lon - self.centre.lon).to_radians() * self.lon_scale * EARTH_RADIUS;
        let y = (point.lat - self.centre.lat).to_radians() * EARTH_RADIUS;
        Vec2::new(to_centimetres(x), to_centimetres(y))
    }

    /// Projects a line, leaving out the points without a position.
    pub fn project_line(&self, line: &[Option<LatLon>]) -> Vec<Vec2> {
        line.iter()
            .flatten()
            .map(|&point| self.project(point))
            .collect()
    }

    /// Half of the map size, rounded like every point so that clipped points stay inside.
    pub fn half_size(&self) -> Vec2 {
        self.half_size
    }
}

fn to_centimetres(metres: f64) -> f32 {
    ((metres * 100.0).round() / 100.0) as f32
}

/// Rounds a point computed in the projected plane.
pub fn round_point(point: Vec2) -> Vec2 {
    Vec2::new(
        to_centimetres(point.x.into()),
        to_centimetres(point.y.into()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn projection() -> Projection {
        Projection::new(Bounds::new(56.0, 43.0, 57.0, 45.0).unwrap())
    }

    fn at(lat: f64, lon: f64) -> Vec2 {
        projection().project(LatLon { lat, lon })
    }

    #[test]
    fn centre_is_zero() {
        assert_eq!(at(56.5, 44.0), Vec2::ZERO);
    }

    #[test]
    fn north_is_positive_y() {
        let north = at(56.6, 44.0);

        assert!(north.y > 0.0 && north.x == 0.0);
    }

    #[test]
    fn east_is_positive_x() {
        let east = at(56.5, 44.1);

        assert!(east.x > 0.0 && east.y == 0.0);
    }
}

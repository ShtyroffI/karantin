//! Houses painted in a colour of their own, drawn again over the houses of the city.

use sim::city::Building;
use sim::troops::TroopKind;

use crate::color;
use crate::mesh::Mesh;

/// Why a house is painted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HousePaint {
    /// Troops of this kind live in it.
    Troop(TroopKind),
    /// Under the cursor, may be used.
    Allowed,
    /// Under the cursor, may not be used.
    Forbidden,
}

/// Blocks exactly like the houses they cover. Numbers that are not houses are skipped.
pub fn painted_mesh(buildings: &[Building], paints: &[(usize, HousePaint)]) -> Mesh {
    let mut mesh = Mesh::default();
    for &(index, paint) in paints {
        if let Some(building) = buildings.get(index) {
            mesh.add_block(&building.footprint, building.height, color::paint(paint));
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_scene::*;
    use glam::{Vec2, Vec3};

    fn two_houses() -> Vec<Building> {
        vec![
            block(Vec2::new(-40.0, -10.0), Vec2::new(-20.0, 10.0), 10.0),
            block(Vec2::new(20.0, -10.0), Vec2::new(40.0, 10.0), 10.0),
        ]
    }

    /// Colours of the two roofs after these paints.
    fn roofs(paints: &[(usize, HousePaint)]) -> [[u8; 3]; 2] {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(two_houses());
        renderer.paint_houses(paints).unwrap();
        let picture = snapshot(&mut renderer, &camera);
        [-30.0, 30.0].map(|east| color_of(&picture, &camera, Vec3::new(east, 0.0, 10.0)))
    }

    #[test]
    fn only_the_chosen_house_is_painted() {
        let bare = roofs(&[]);

        let painted = roofs(&[(1, HousePaint::Troop(TroopKind::Turret))]);

        assert_eq!(painted[0], bare[0]);
        let [red, green, blue] = painted[1];
        assert!(blue > 230 && red < 110 && (110..170).contains(&green));
    }

    #[test]
    fn a_forbidden_house_is_red_and_an_allowed_one_is_light() {
        let [forbidden, allowed] = roofs(&[(0, HousePaint::Forbidden), (1, HousePaint::Allowed)]);

        assert!(forbidden[0] > 200 && forbidden[1] < 110 && forbidden[2] < 110);
        assert!(allowed.iter().all(|&channel| channel > 220));
    }

    #[test]
    fn new_paint_replaces_the_old_one() {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(two_houses());
        let bare = snapshot(&mut renderer, &camera);

        renderer
            .paint_houses(&[(0, HousePaint::Forbidden), (7, HousePaint::Allowed)])
            .unwrap();
        renderer.paint_houses(&[]).unwrap();

        assert!(snapshot(&mut renderer, &camera).pixels == bare.pixels);
    }
}

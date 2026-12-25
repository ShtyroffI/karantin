//! Houses painted in a colour of their own, drawn again over the houses of the city.

use sim::arena::Arena;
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

/// Every house where troops may live, with its middle inside the arena, in the colour of its
/// height.
pub fn heights_mesh(buildings: &[Building], arena: Arena) -> Mesh {
    let mut mesh = Mesh::default();
    let is_inside = |building: &&Building| arena.contains(building.footprint.middle());
    for building in buildings.iter().filter(is_inside) {
        let color = color::height(building.height);
        mesh.add_block(&building.footprint, building.height, color);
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

    /// Colours of the two roofs with heights shown in this arena.
    fn roofs_by_height(arena: Arena, paints: &[(usize, HousePaint)]) -> [[u8; 3]; 2] {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(two_houses());
        renderer.set_arena(arena);
        renderer.paint_houses(paints).unwrap();
        renderer.show_heights(true).unwrap();
        let picture = snapshot(&mut renderer, &camera);
        [-30.0, 30.0].map(|east| color_of(&picture, &camera, Vec3::new(east, 0.0, 10.0)))
    }

    #[test]
    fn a_house_is_coloured_by_its_height() {
        let [first, second] = roofs_by_height(Arena::everywhere(), &[]);

        let [red, green, blue] = first;
        assert!(blue > red + 60 && green > red + 30);
        assert_eq!(first, second);
    }

    #[test]
    fn only_houses_of_the_arena_show_their_height() {
        let arena = Arena {
            center: Vec2::new(-30.0, 0.0),
            radius: 20.0,
        };

        let [inside, outside] = roofs_by_height(arena, &[]);

        assert!(inside[2] > inside[0] + 60);
        assert!(outside[2].abs_diff(outside[0]) <= 2);
    }

    #[test]
    fn troops_keep_their_colour_over_heights() {
        let paints = [(1, HousePaint::Troop(TroopKind::Depot))];

        let [_, depot] = roofs_by_height(Arena::everywhere(), &paints);

        assert_eq!(depot, roofs(&paints)[1]);
    }

    #[test]
    fn hidden_heights_leave_the_picture_as_it_was() {
        let camera = camera(300.0, 0.0);
        let mut renderer = renderer(two_houses());
        let bare = snapshot(&mut renderer, &camera);

        renderer.show_heights(true).unwrap();
        renderer.show_heights(false).unwrap();

        assert!(snapshot(&mut renderer, &camera).pixels == bare.pixels);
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

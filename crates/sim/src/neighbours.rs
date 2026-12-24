//! Finds people standing close to each other without comparing everyone with everyone.

use glam::{IVec2, Vec2};

/// The map is divided into squares, and squares share this many lists. Must be a power of two.
const LISTS: usize = 1 << 15;

pub struct Neighbours {
    reach: f32,
    /// Where each list starts in `members`. The last number is the end of the last list.
    starts: Vec<u32>,
    members: Vec<Member>,
}

#[derive(Clone, Copy, Default)]
struct Member {
    index: u32,
    square: IVec2,
    position: Vec2,
}

impl Neighbours {
    pub fn new(reach: f32) -> Self {
        Self {
            reach,
            starts: vec![0; LISTS + 1],
            members: Vec::new(),
        }
    }

    /// Takes numbers of people and their positions. Must be called after they have moved.
    pub fn update(&mut self, people: impl Iterator<Item = (usize, Vec2)> + Clone) {
        self.starts.fill(0);
        for (_, position) in people.clone() {
            let list = list(self.square(position));
            self.starts[list] += 1;
        }
        let mut end = 0;
        for start in &mut self.starts {
            end += *start;
            *start = end;
        }
        // Every start now points to the end of its list and moves back with each member.
        self.members.resize(end as usize, Member::default());
        for (index, position) in people {
            let square = self.square(position);
            let place = &mut self.starts[list(square)];
            *place -= 1;
            self.members[*place as usize] = Member {
                index: index as u32,
                square,
                position,
            };
        }
    }

    /// Calls `visit` with the number and position of everyone closer than the reach,
    /// including the one who stands at `position`.
    pub fn for_each_near(&self, position: Vec2, mut visit: impl FnMut(usize, Vec2)) {
        let middle = self.square(position);
        for y in -1..=1 {
            for x in -1..=1 {
                let square = middle + IVec2::new(x, y);
                let list = list(square);
                let members = self.starts[list] as usize..self.starts[list + 1] as usize;
                for member in &self.members[members] {
                    let is_near =
                        member.position.distance_squared(position) < self.reach * self.reach;
                    // Different squares may share a list.
                    if member.square == square && is_near {
                        visit(member.index as usize, member.position);
                    }
                }
            }
        }
    }

    fn square(&self, position: Vec2) -> IVec2 {
        (position / self.reach).floor().as_ivec2()
    }
}

fn list(square: IVec2) -> usize {
    let mixed = square.x.wrapping_mul(73_856_093) ^ square.y.wrapping_mul(19_349_663);
    mixed as usize % LISTS
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::random::Random;

    #[test]
    fn finds_exactly_those_within_reach() {
        let mut random = Random::new(3);
        let mut coordinate = || random.between(-15.0, 15.0);
        let positions: Vec<Vec2> = (0..500)
            .map(|_| Vec2::new(coordinate(), coordinate()))
            .collect();
        let mut neighbours = Neighbours::new(2.0);
        neighbours.update(positions.iter().copied().enumerate());

        for &position in &positions {
            let mut found = Vec::new();
            neighbours.for_each_near(position, |index, _| found.push(index));
            found.sort();
            let expected: Vec<usize> = (0..positions.len())
                .filter(|&other| positions[other].distance(position) < 2.0)
                .collect();
            assert_eq!(found, expected);
        }
    }
}

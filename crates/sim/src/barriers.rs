//! Walls and gates of the player, which zombies break piece by piece.

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::sync::Arc;

use glam::Vec2;

use crate::defences::{Defences, Edge, GATE_LENGTH, ON_WALL, WornPiece};
use crate::knob::Knob;
pub use crate::walk_map::Barrier;
use crate::walk_map::WalkMap;

/// A wall falls in pieces of up to this length, in metres.
const PIECE_LENGTH: f32 = 6.0;
const THICKNESS: f32 = 2.0;
/// How long one zombie needs to break a piece, in seconds. Ten zombies need a tenth of it.
pub static WALL_STRENGTH: Knob = Knob::new(160.0);
/// The part of it that a gate has.
const GATE_STRENGTH: f32 = 0.75;

pub struct Piece {
    pub edge: Edge,
    pub kind: Barrier,
    /// The number of the wall it is a part of. Parts of one wall meet end to end, so they share
    /// cells without covering for each other.
    wall: usize,
    /// The part that is left, zero or less when the piece is broken.
    strength: f32,
    /// All cells under the piece, those held by other pieces too.
    cells: Vec<usize>,
}

impl Piece {
    /// From 1 for a whole piece to 0 for a broken one.
    pub fn strength(&self) -> f32 {
        self.strength.max(0.0)
    }

    fn is_standing(&self) -> bool {
        self.strength > 0.0
    }
}

pub struct Barriers {
    pieces: Vec<Piece>,
    /// The one standing piece that holds each cell with a barrier.
    piece_at: HashMap<usize, usize>,
}

impl Barriers {
    /// Builds all walls and gates on the map.
    pub fn new(map: &mut WalkMap, defences: &Defences) -> Self {
        let (gates, walls): (Vec<Piece>, Vec<Piece>) = planned(defences)
            .into_iter()
            .partition(|piece| piece.kind == Barrier::Gate);
        let mut barriers = Self {
            pieces: Vec::new(),
            piece_at: HashMap::new(),
        };
        // Gates go first, so that the ends of the walls beside them do not make them narrower.
        for piece in gates.into_iter().chain(walls) {
            barriers.build(map, piece);
        }
        barriers
    }

    pub fn pieces(&self) -> &[Piece] {
        &self.pieces
    }

    /// The pieces that are not whole any more.
    pub fn wear(&self) -> Vec<WornPiece> {
        let worn = self.pieces.iter().filter(|piece| piece.strength() < 1.0);
        worn.map(|piece| WornPiece {
            edge: piece.edge,
            kind: piece.kind,
            strength: piece.strength(),
        })
        .collect()
    }

    /// The piece that holds this cell now.
    pub fn piece_at(&self, cell: usize) -> Option<usize> {
        self.piece_at.get(&cell).copied()
    }

    /// One zombie works on a piece for some seconds. Tells whether the piece has just fallen.
    /// The map is copied if somebody else still reads it when a piece falls.
    pub fn hit(&mut self, map: &mut Arc<WalkMap>, piece: usize, seconds: f32) -> bool {
        let target = &mut self.pieces[piece];
        let was_standing = target.is_standing();
        target.strength -= seconds / strength_of(target.kind);
        let has_fallen = was_standing && !target.is_standing();
        if has_fallen {
            self.release_cells(Arc::make_mut(map), piece);
        }
        has_fallen
    }

    /// Each cell of a fallen piece goes to another wall over it, or opens when there is none.
    fn release_cells(&mut self, map: &mut WalkMap, fallen: usize) {
        let wall = self.pieces[fallen].wall;
        for &cell in &self.pieces[fallen].cells {
            if self.piece_at.get(&cell) != Some(&fallen) {
                continue;
            }
            // Gates were built first, so they are found before walls.
            let next = self.pieces.iter().position(|piece| {
                piece.wall != wall && piece.is_standing() && piece.cells.contains(&cell)
            });
            match next {
                Some(next) => self.piece_at.insert(cell, next),
                None => self.piece_at.remove(&cell),
            };
            map.set_barrier(cell, next.map(|next| self.pieces[next].kind));
        }
    }

    /// Cells inside houses and water need no barrier. A cell is held by the first piece on it.
    fn build(&mut self, map: &mut WalkMap, mut piece: Piece) {
        if !piece.is_standing() {
            self.pieces.push(piece);
            return;
        }
        let grid = *map.grid();
        let path = [piece.edge.start, piece.edge.end];
        grid.for_cells_on_path(&path, THICKNESS, |cell| {
            if !map.is_open(cell) {
                return;
            }
            piece.cells.push(cell);
            if let Entry::Vacant(holder) = self.piece_at.entry(cell) {
                holder.insert(self.pieces.len());
                map.set_barrier(cell, Some(piece.kind));
            }
        });
        self.pieces.push(piece);
    }
}

/// All walls and gates cut into pieces, as worn as they are: a piece is as weak as the weakest
/// worn one whose middle lies on it.
pub fn planned(defences: &Defences) -> Vec<Piece> {
    let walls = defences.edges().enumerate();
    walls
        .flat_map(|(wall, edge)| {
            // Only those of this wall, or long walls would take long to look through.
            let worn: Vec<&WornPiece> = defences
                .wear
                .walls
                .iter()
                .filter(|worn| worn.lies_on(edge))
                .collect();
            let parts = pieces(edge, &defences.gates).into_iter();
            parts.map(move |piece| {
                let on_it = worn.iter().filter(|worn| worn.lies_on(piece.edge));
                let left = on_it.fold(1.0, |left, worn| worn.strength.min(left));
                Piece {
                    wall,
                    strength: left,
                    ..piece
                }
            })
        })
        .collect()
}

/// In seconds of work of one zombie.
fn strength_of(kind: Barrier) -> f32 {
    match kind {
        Barrier::Wall => WALL_STRENGTH.get(),
        Barrier::Gate => WALL_STRENGTH.get() * GATE_STRENGTH,
    }
}

/// Cuts an edge into gates and short pieces of wall between them.
fn pieces(edge: Edge, gates: &[Vec2]) -> Vec<Piece> {
    let mut middles: Vec<f32> = gates
        .iter()
        .filter(|&&gate| edge.distance(gate) < ON_WALL)
        .map(|&gate| edge.nearest(gate))
        .collect();
    middles.sort_by(f32::total_cmp);

    let mut pieces = Vec::new();
    let mut built = 0.0;
    for middle in middles {
        let start = (middle - GATE_LENGTH / 2.0).max(built);
        let end = (middle + GATE_LENGTH / 2.0).min(edge.length());
        add_wall(&mut pieces, edge, built, start);
        if end > start {
            pieces.push(piece(edge, start, end, Barrier::Gate));
            built = end;
        }
    }
    add_wall(&mut pieces, edge, built, edge.length());
    pieces
}

fn add_wall(pieces: &mut Vec<Piece>, edge: Edge, start: f32, end: f32) {
    let count = ((end - start) / PIECE_LENGTH).ceil() as u32;
    let length = (end - start) / count as f32;
    pieces.extend((0..count).map(|index| {
        let start = start + index as f32 * length;
        piece(edge, start, start + length, Barrier::Wall)
    }));
}

fn piece(edge: Edge, start: f32, end: f32, kind: Barrier) -> Piece {
    Piece {
        edge: Edge {
            start: edge.at(start),
            end: edge.at(end),
        },
        kind,
        wall: 0,
        strength: 1.0,
        cells: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arena::Arena;
    use crate::city::tests_support::{block, empty_city};
    use crate::city::{Building, CityMap};
    use crate::defences::Wear;
    use crate::walk_map::Walker;

    fn length(pieces: &[Piece], kind: Barrier) -> f32 {
        let of_kind = pieces.iter().filter(|piece| piece.kind == kind);
        of_kind.map(|piece| piece.edge.length()).sum()
    }

    /// A zone with one gate in the west and a house on its eastern edge.
    fn fortified() -> (Arc<WalkMap>, Barriers) {
        let city = CityMap {
            buildings: vec![Building {
                footprint: block(30.0, -20.0, 50.0, 20.0),
                height: 10.0,
            }],
            ..empty_city(200.0)
        };
        let mut map = WalkMap::new(&city, Arena::everywhere());
        let defences = Defences {
            zones: vec![block(-40.0, -40.0, 40.0, 40.0)],
            gates: vec![Vec2::new(-40.0, 0.0)],
            ..Defences::default()
        };
        let barriers = Barriers::new(&mut map, &defences);
        (Arc::new(map), barriers)
    }

    #[test]
    fn a_gate_takes_its_place_in_the_wall() {
        let edge = Edge {
            start: Vec2::ZERO,
            end: Vec2::new(50.0, 0.0),
        };
        let cut = pieces(edge, &[Vec2::new(20.0, 0.0), Vec2::new(20.0, 30.0)]);

        assert!((length(&cut, Barrier::Gate) - GATE_LENGTH).abs() < 0.01);
        assert!((length(&cut, Barrier::Wall) - 42.0).abs() < 0.01);
        assert!(cut.iter().all(|piece| piece.edge.length() <= GATE_LENGTH));
    }

    #[test]
    fn a_gate_at_a_corner_is_shorter_and_two_gates_do_not_overlap() {
        let edge = Edge {
            start: Vec2::ZERO,
            end: Vec2::new(12.0, 0.0),
        };
        let corner = pieces(edge, &[Vec2::ZERO]);
        assert!((length(&corner, Barrier::Gate) - GATE_LENGTH / 2.0).abs() < 0.01);

        let close = pieces(edge, &[Vec2::new(4.0, 0.0), Vec2::new(6.0, 0.0)]);
        let whole = length(&close, Barrier::Gate) + length(&close, Barrier::Wall);
        assert!((whole - 12.0).abs() < 0.01);
    }

    #[test]
    fn only_the_gate_is_a_way_in_and_only_for_the_healthy() {
        let (map, _) = fortified();
        let crosses = |walker, from: (f32, f32), to: (f32, f32)| {
            map.is_way_open(walker, from.into(), to.into())
        };

        assert!(crosses(Walker::Healthy, (-50.0, 0.0), (-30.0, 0.0)));
        assert!(!crosses(Walker::Infected, (-50.0, 0.0), (-30.0, 0.0)));
        for shift in (-40..40).map(|shift| shift as f32) {
            assert!(!crosses(Walker::Healthy, (shift, -50.0), (shift, -30.0)));
        }
    }

    #[test]
    fn a_piece_falls_after_enough_work_and_opens_the_way() {
        let (mut map, mut barriers) = fortified();
        let cell = map.grid().cell_at(Vec2::new(0.0, 40.0)).unwrap();
        let piece = barriers.piece_at(cell).unwrap();

        assert!(!barriers.hit(&mut map, piece, WALL_STRENGTH.get() * 0.75));
        assert!((barriers.pieces()[piece].strength() - 0.25).abs() < 0.01);
        assert!(barriers.hit(&mut map, piece, WALL_STRENGTH.get()));
        assert!(!barriers.hit(&mut map, piece, 1.0), "it falls only once");
        assert_eq!(barriers.piece_at(cell), None);
        assert!(map.is_open_for(Walker::Infected, cell));
    }

    #[test]
    fn walls_on_one_line_must_both_fall_before_the_infected_get_through() {
        let mut map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let wall = Edge {
            start: Vec2::new(-3.0, 0.0),
            end: Vec2::new(3.0, 0.0),
        };
        let defences = Defences {
            walls: vec![wall, wall],
            ..Defences::default()
        };
        let mut barriers = Barriers::new(&mut map, &defences);
        let mut map = Arc::new(map);
        let cell = map.grid().cell_at(Vec2::ZERO).unwrap();
        let (south, north) = (Vec2::new(0.0, -10.0), Vec2::new(0.0, 10.0));

        for _ in 0..2 {
            assert!(!map.is_way_open(Walker::Infected, south, north));
            let piece = barriers.piece_at(cell).unwrap();
            assert!(barriers.hit(&mut map, piece, f32::INFINITY));
        }
        assert!(map.is_way_open(Walker::Infected, south, north));
        assert_eq!(barriers.piece_at(cell), None);
    }

    #[test]
    fn a_wall_across_a_gate_holds_the_cells_after_the_gate_has_fallen() {
        let mut map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let defences = Defences {
            zones: vec![block(-40.0, -40.0, 40.0, 40.0)],
            walls: vec![Edge {
                // Off the middle of the gate, or the wall would get a gate too.
                start: Vec2::new(-43.0, 2.0),
                end: Vec2::new(-37.0, 2.0),
            }],
            gates: vec![Vec2::new(-40.0, 0.0)],
            ..Defences::default()
        };
        let mut barriers = Barriers::new(&mut map, &defences);
        let mut map = Arc::new(map);
        let cell = map.grid().cell_at(Vec2::new(-40.0, 0.0)).unwrap();
        let gate = barriers.piece_at(cell).unwrap();
        assert_eq!(map.barrier(cell), Some(Barrier::Gate));

        barriers.hit(&mut map, gate, f32::INFINITY);
        let wall = barriers.piece_at(cell).unwrap();
        assert_eq!(map.barrier(cell), Some(Barrier::Wall));
        assert!(!map.is_open_for(Walker::Infected, cell));

        barriers.hit(&mut map, wall, f32::INFINITY);
        assert!(map.is_open_for(Walker::Infected, cell));
    }

    #[test]
    fn a_house_on_the_edge_needs_no_wall() {
        let (map, barriers) = fortified();
        let cell = map.grid().cell_at(Vec2::new(40.0, 0.0)).unwrap();

        assert!(!map.is_open(cell));
        assert_eq!(barriers.piece_at(cell), None);
    }

    #[test]
    fn worn_and_fallen_pieces_come_back_so_even_after_a_gate_is_added() {
        let wall = Edge {
            start: Vec2::new(-30.0, 0.0),
            end: Vec2::new(30.0, 0.0),
        };
        let worn = |from: f32, strength| WornPiece {
            edge: Edge {
                start: Vec2::new(from, 0.0),
                end: Vec2::new(from + 6.0, 0.0),
            },
            kind: Barrier::Wall,
            strength,
        };
        let defences = Defences {
            walls: vec![wall],
            // Cuts the wall anew between the two worn places.
            gates: vec![Vec2::new(1.0, 0.0)],
            wear: Wear {
                walls: vec![worn(-24.0, 0.0), worn(18.0, 0.25)],
                troops: vec![],
            },
            ..Defences::default()
        };
        let mut map = WalkMap::new(&empty_city(200.0), Arena::everywhere());
        let barriers = Barriers::new(&mut map, &defences);
        let cell = |x| map.grid().cell_at(Vec2::new(x, 0.0)).unwrap();

        assert!(map.is_open_for(Walker::Infected, cell(-21.0)), "fallen");
        assert_eq!(barriers.piece_at(cell(-21.0)), None);
        let weak = barriers.piece_at(cell(23.0)).unwrap();
        assert!((barriers.pieces()[weak].strength() - 0.25).abs() < 0.01);
        let strengths: Vec<f32> = barriers.wear().iter().map(|piece| piece.strength).collect();
        assert_eq!(strengths, [0.0, 0.25]);
        for worn in barriers.wear() {
            let was = defences.wear.walls.iter().any(|old| old.lies_on(worn.edge));
            assert!(was, "{worn:?}");
        }
    }
}

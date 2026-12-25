//! What the player builds while the city stands still.

use std::sync::Arc;

use glam::{Vec2, Vec3};
use sim::barriers::Barrier;
use sim::city::Area;
use sim::defences::{Defences, Edge, GATE_LENGTH, ON_WALL, edges};
use sim::ground::Ground;
use sim::troops::TroopKind;

use crate::prices::troop_price;
use crate::refusal::Refusal;
use crate::waves::START_MONEY;
use crate::worth::{is_of_gate, worth};

/// All zones together may cover this part of the arena.
pub const LARGEST_COVERAGE: f32 = 0.3;

/// Every change keeps the rules: whatever breaks them is refused and changes nothing.
pub struct Plan {
    ground: Arc<Ground>,
    residents: Vec<Vec3>,
    defences: Defences,
    /// All the money of the player, what is spent on the defences too.
    funds: u32,
}

impl Plan {
    pub fn new(ground: Arc<Ground>, residents: Vec<Vec3>) -> Self {
        Self {
            ground,
            residents,
            defences: Defences::default(),
            funds: START_MONEY.get() as u32,
        }
    }

    /// A plan where these defences stand already and the player has this money besides.
    pub fn with_money(
        ground: Arc<Ground>,
        residents: Vec<Vec3>,
        defences: Defences,
        money: u32,
    ) -> Self {
        Self {
            funds: money.saturating_add(worth(&ground, &defences)),
            ground,
            residents,
            defences,
        }
    }

    pub(crate) fn ground(&self) -> &Ground {
        &self.ground
    }

    pub fn defences(&self) -> &Defences {
        &self.defences
    }

    pub fn residents(&self) -> &[Vec3] {
        &self.residents
    }

    pub fn money(&self) -> u32 {
        self.funds
            .saturating_sub(worth(&self.ground, &self.defences))
    }

    /// Part of the arena covered by the zones, from 0 to 1.
    pub fn coverage(&self) -> f32 {
        self.ground.coverage(&self.defences.zones)
    }

    /// Tells whether residents cannot get into one of the zones.
    pub fn lacks_gates(&self) -> bool {
        let has_gate = |zone: &Area| {
            let is_on_its_wall =
                |gate: &Vec2| edges(zone.outline()).any(|edge| edge.distance(*gate) < ON_WALL);
            self.defences.gates.iter().any(is_on_its_wall)
        };
        !self.defences.zones.iter().all(has_gate)
    }

    /// Tells whether a zone with these corners may go on to the next one.
    pub fn check_corner(&self, corners: &[Vec2], next: Vec2) -> Result<(), Refusal> {
        if !self.ground.arena().contains(next) {
            return Err(Refusal::OutsideArena);
        }
        let Some(&last) = corners.last() else {
            return Ok(());
        };
        let new_edge = Edge {
            start: last,
            end: next,
        };
        let mut drawn = corners.windows(2).map(|pair| Edge {
            start: pair[0],
            end: pair[1],
        });
        if drawn.any(|edge| edge.crosses(new_edge)) {
            return Err(Refusal::CrossedEdges);
        }
        Ok(())
    }

    /// The money left after building a zone with these corners, closed back to the first one.
    pub fn check_zone(&self, corners: &[Vec2]) -> Result<u32, Refusal> {
        self.with_zone(corners)
            .and_then(|defences| self.check(&defences))
    }

    /// What a click at `next` would meet while a zone is drawn: one more corner there, or, at
    /// the first corner, the closing of the zone.
    pub fn check_next_corner(&self, drawn: &[Vec2], next: Vec2) -> Result<(), Refusal> {
        if drawn.first() == Some(&next) {
            return self.check_zone(drawn).map(drop);
        }
        match self.check_zone(&[drawn, &[next]].concat()) {
            // Not a zone yet, but its walls have to be paid for.
            Err(Refusal::NotAZone) => self.check_walls(&walls_with_corner(drawn, next)).map(drop),
            answer => answer.map(drop),
        }
    }

    pub fn add_zone(&mut self, corners: &[Vec2]) -> Result<(), Refusal> {
        let defences = self.with_zone(corners)?;
        self.change(defences)
    }

    /// The money left after building this wall.
    pub fn check_wall(&self, wall: Edge) -> Result<u32, Refusal> {
        self.with_wall(wall)
            .and_then(|defences| self.check(&defences))
    }

    /// The money left after building all these walls.
    fn check_walls(&self, walls: &[Edge]) -> Result<u32, Refusal> {
        let mut defences = self.defences.clone();
        defences.walls.extend_from_slice(walls);
        self.check(&defences)
    }

    pub fn add_wall(&mut self, wall: Edge) -> Result<(), Refusal> {
        let defences = self.with_wall(wall)?;
        self.change(defences)
    }

    /// Where a gate would stand for a cursor within `reach` metres of a wall.
    pub fn gate_place(&self, cursor: Vec2, reach: f32) -> Result<Vec2, Refusal> {
        let place = self
            .defences
            .nearest_wall_point(cursor, reach)
            .filter(|&place| self.ground.is_open(place))
            .ok_or(Refusal::NoWall)?;
        let mut gates = self.defences.gates.iter();
        if gates.any(|gate| gate.distance(place) < GATE_LENGTH) {
            return Err(Refusal::GateTaken);
        }
        // Such a gate would be born damaged, though it costs the full price.
        if self.is_damaged_under_gate(place) {
            return Err(Refusal::DamagedWall);
        }
        Ok(place)
    }

    fn is_damaged_under_gate(&self, place: Vec2) -> bool {
        // A little less than half a gate, so that a piece that only meets its end does not count.
        let reach = GATE_LENGTH / 2.0 - 0.05;
        self.defences.edges().any(|edge| {
            edge.distance(place) < ON_WALL
                && self.defences.wear.walls.iter().any(|worn| {
                    worn.kind == Barrier::Wall
                        && worn.lies_on(edge)
                        && worn.edge.distance(place) < reach
                })
        })
    }

    /// `place` must come from `gate_place`.
    pub fn add_gate(&mut self, place: Vec2) -> Result<(), Refusal> {
        let mut defences = self.defences.clone();
        defences.gates.push(place);
        self.change(defences)
    }

    /// The price of a troop in this house.
    pub fn check_troop(&self, kind: TroopKind, house: usize) -> Result<u32, Refusal> {
        let price = troop_price(&self.ground, kind, house)?;
        if self.troop_in(house).is_some() {
            Err(Refusal::HouseTaken)
        } else if price > self.money() {
            Err(Refusal::NoMoney)
        } else {
            Ok(price)
        }
    }

    pub fn add_troop(&mut self, kind: TroopKind, house: usize) -> Result<(), Refusal> {
        self.check_troop(kind, house)?;
        self.defences.troops.push((kind, house));
        Ok(())
    }

    pub fn troop_in(&self, house: usize) -> Option<TroopKind> {
        let mut troops = self.defences.troops.iter();
        troops
            .find(|&&(_, taken)| taken == house)
            .map(|&(kind, _)| kind)
    }

    pub fn sell_troop(&mut self, house: usize) -> bool {
        let before = self.defences.troops.len();
        self.defences.troops.retain(|&(_, taken)| taken != house);
        self.defences.wear.troops.retain(|&(of, _)| of != house);
        self.defences.troops.len() < before
    }

    /// Sells the gate or the wall within `reach` metres of a point. A zone goes with all its
    /// walls, and gates go with their walls. `false` when nothing is there.
    pub fn sell_at(&mut self, point: Vec2, reach: f32) -> bool {
        let defences = &mut self.defences;
        let gates = defences.gates.len();
        let nearest_gate = (0..gates)
            .min_by(|&a, &b| {
                let distance = |gate: usize| defences.gates[gate].distance(point);
                distance(a).total_cmp(&distance(b))
            })
            .filter(|&gate| defences.gates[gate].distance(point) <= reach);
        if let Some(gate) = nearest_gate {
            defences.gates.remove(gate);
            self.drop_lost_wear();
            return true;
        }
        let Some(on_wall) = defences.nearest_wall_point(point, reach) else {
            return false;
        };
        let is_sold = |edge: Edge| edge.distance(on_wall) < ON_WALL;
        if let Some(wall) = defences.walls.iter().position(|&wall| is_sold(wall)) {
            defences.walls.remove(wall);
        } else {
            let has_sold_edge = |zone: &Area| edges(zone.outline()).any(is_sold);
            let zone = defences.zones.iter().position(has_sold_edge);
            zone.map(|zone| defences.zones.remove(zone));
        }
        self.remove_lost_gates();
        self.drop_lost_wear();
        true
    }

    pub fn sell_everything(&mut self) {
        self.defences = Defences::default();
    }

    fn remove_lost_gates(&mut self) {
        let gates = std::mem::take(&mut self.defences.gates);
        let is_on_wall = |gate: &Vec2| {
            self.defences
                .edges()
                .any(|edge| edge.distance(*gate) < ON_WALL)
        };
        self.defences.gates = gates.into_iter().filter(is_on_wall).collect();
    }

    /// Damage goes with the wall or the gate that had it.
    fn drop_lost_wear(&mut self) {
        let mut worn = std::mem::take(&mut self.defences.wear.walls);
        worn.retain(|worn| {
            let is_on_wall = self.defences.edges().any(|edge| worn.lies_on(edge));
            let mut gates = self.defences.gates.iter();
            is_on_wall && (worn.kind == Barrier::Wall || gates.any(|&gate| is_of_gate(worn, gate)))
        });
        self.defences.wear.walls = worn;
    }

    fn with_zone(&self, corners: &[Vec2]) -> Result<Defences, Refusal> {
        for (index, &corner) in corners.iter().enumerate() {
            self.check_corner(&corners[..index], corner)?;
        }
        if let Some(&first) = corners.first() {
            self.check_corner(corners, first)?;
        }
        let zone = Area::new(corners.to_vec(), vec![]).ok_or(Refusal::NotAZone)?;
        let mut defences = self.defences.clone();
        defences.zones.push(zone);
        Ok(defences)
    }

    fn with_wall(&self, wall: Edge) -> Result<Defences, Refusal> {
        let arena = self.ground.arena();
        if !arena.contains(wall.start) || !arena.contains(wall.end) {
            return Err(Refusal::OutsideArena);
        }
        let mut defences = self.defences.clone();
        defences.walls.push(wall);
        Ok(defences)
    }

    /// What it costs to have these defences instead.
    pub(crate) fn price_of(&self, defences: &Defences) -> u32 {
        worth(&self.ground, defences).saturating_sub(worth(&self.ground, &self.defences))
    }

    pub(crate) fn change(&mut self, defences: Defences) -> Result<(), Refusal> {
        self.check(&defences)?;
        self.defences = defences;
        Ok(())
    }

    /// The money left after building all this.
    fn check(&self, defences: &Defences) -> Result<u32, Refusal> {
        let has_new_zone = defences.zones.len() > self.defences.zones.len();
        if has_new_zone && self.ground.coverage(&defences.zones) > LARGEST_COVERAGE {
            return Err(Refusal::ZonesTooLarge);
        }
        self.funds
            .checked_sub(worth(&self.ground, defences))
            .ok_or(Refusal::NoMoney)
    }
}

/// The walls of a drawn zone if it gets one more corner and is then closed. Two corners have only
/// one wall between them.
pub fn walls_with_corner(drawn: &[Vec2], next: Vec2) -> Vec<Edge> {
    let mut points = [drawn, &[next]].concat();
    if drawn.len() > 1 {
        points.extend(drawn.first());
    }
    points
        .windows(2)
        .map(|pair| Edge {
            start: pair[0],
            end: pair[1],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    mod money;

    use super::*;
    use sim::arena::Arena;
    use sim::city::{Building, CityMap};

    /// Enough for every plan here, whatever the game starts with.
    const BUDGET: u32 = 3000;
    const LARGE: usize = 0;
    const SMALL: usize = 1;
    const FAR: usize = 2;

    fn block(west: f32, south: f32, east: f32, north: f32) -> Vec<Vec2> {
        [(west, south), (east, south), (east, north), (west, north)]
            .map(Vec2::from)
            .to_vec()
    }

    fn house(corners: Vec<Vec2>) -> Building {
        Building {
            footprint: Area::new(corners, vec![]).unwrap(),
            height: 10.0,
        }
    }

    fn plan() -> Plan {
        let city = CityMap {
            name: "Test".into(),
            size: Vec2::splat(2000.0),
            buildings: vec![
                house(block(0.0, 0.0, 20.0, 20.0)),
                house(block(50.0, 0.0, 55.0, 5.0)),
                house(block(900.0, 900.0, 930.0, 930.0)),
            ],
            walls: vec![],
            roads: vec![],
            water: vec![],
            greenery: vec![],
        };
        let arena = Arena::with_surface(Vec2::ZERO, 1_000_000.0);
        let residents = vec![Vec3::new(-50.0, -50.0, 0.0)];
        let ground = Arc::new(Ground::new(Arc::new(city), arena));
        Plan::with_money(ground, residents, Defences::default(), BUDGET)
    }

    #[test]
    fn a_zone_costs_its_wall_and_a_house_on_the_edge_is_free() {
        let mut plan = plan();
        plan.add_zone(&block(-100.0, -100.0, 100.0, 100.0)).unwrap();
        assert_eq!(plan.money(), BUDGET - 800);

        plan.sell_everything();
        plan.add_zone(&block(-100.0, -100.0, 10.0, 100.0)).unwrap();
        let price = BUDGET - plan.money();
        assert!((598..=602).contains(&price), "{price}");
    }

    #[test]
    fn a_zone_must_be_small_inside_the_arena_and_not_crossed() {
        let mut plan = plan();
        let crossed = [(0.0, 0.0), (100.0, 100.0), (100.0, 0.0), (0.0, 100.0)].map(Vec2::from);

        assert_eq!(plan.add_zone(&crossed), Err(Refusal::CrossedEdges));
        assert_eq!(
            plan.add_zone(&block(0.0, 0.0, 600.0, 50.0)),
            Err(Refusal::OutsideArena)
        );
        assert_eq!(
            plan.add_zone(&block(-300.0, -300.0, 300.0, 300.0)),
            Err(Refusal::ZonesTooLarge)
        );
        assert_eq!(
            plan.add_zone(&[Vec2::ZERO, Vec2::X]),
            Err(Refusal::NotAZone)
        );
        assert_eq!(plan.defences(), &Defences::default());
    }

    #[test]
    fn a_checked_zone_is_answered_as_an_added_one_and_nothing_is_built() {
        let mut plan = plan();
        let small = block(-100.0, -100.0, 100.0, 100.0);
        let large = block(-300.0, -300.0, 300.0, 300.0);

        assert_eq!(plan.check_zone(&small), Ok(BUDGET - 800));
        assert_eq!(plan.check_zone(&large), Err(Refusal::ZonesTooLarge));
        assert_eq!(plan.check_zone(&small[..2]), Err(Refusal::NotAZone));
        assert_eq!(plan.defences(), &Defences::default());

        plan.add_zone(&small).unwrap();
        assert_eq!(plan.money(), BUDGET - 800);
    }

    #[test]
    fn the_next_corner_is_answered_as_the_click_would_be() {
        let mut plan = plan();
        let drawn = [Vec2::new(-400.0, -100.0), Vec2::new(400.0, -100.0)];

        assert_eq!(plan.check_next_corner(&drawn[..1], drawn[1]), Ok(()));
        assert_eq!(
            plan.check_next_corner(&drawn, drawn[0]),
            Err(Refusal::NotAZone)
        );

        let wall = Edge {
            start: drawn[0],
            end: drawn[1],
        };
        for _ in 0..3 {
            plan.add_wall(wall).unwrap();
        }
        assert_eq!(
            plan.check_next_corner(&drawn[..1], drawn[1]),
            Err(Refusal::NoMoney)
        );
    }

    #[test]
    fn money_never_goes_below_zero() {
        let mut plan = plan();
        let wall = Edge {
            start: Vec2::new(-400.0, -100.0),
            end: Vec2::new(400.0, -100.0),
        };
        for _ in 0..3 {
            plan.add_wall(wall).unwrap();
        }

        assert_eq!(plan.money(), BUDGET - 2400);
        assert_eq!(plan.add_wall(wall), Err(Refusal::NoMoney));
        plan.add_wall(Edge {
            end: Vec2::new(100.0, -100.0),
            ..wall
        })
        .unwrap();
        assert_eq!(
            plan.add_troop(TroopKind::Garrison, LARGE),
            Err(Refusal::NoMoney)
        );
    }

    #[test]
    fn a_troop_needs_a_free_and_large_house_in_the_arena() {
        let mut plan = plan();

        plan.add_troop(TroopKind::Garrison, LARGE).unwrap();
        assert_eq!(plan.money(), BUDGET - 8 * 15);
        assert_eq!(
            plan.add_troop(TroopKind::Sniper, LARGE),
            Err(Refusal::HouseTaken)
        );
        assert_eq!(
            plan.add_troop(TroopKind::Sniper, SMALL),
            Err(Refusal::HouseTooSmall)
        );
        assert_eq!(
            plan.add_troop(TroopKind::Sniper, FAR),
            Err(Refusal::OutsideArena)
        );
        assert!(plan.sell_troop(LARGE));
        assert!(!plan.sell_troop(LARGE));
        assert_eq!(plan.money(), BUDGET);
    }

    #[test]
    fn a_depot_is_bought_refused_and_sold_like_a_troop() {
        let mut plan = plan();

        assert_eq!(
            plan.add_troop(TroopKind::Depot, SMALL),
            Err(Refusal::HouseTooSmall)
        );
        assert_eq!(
            plan.add_troop(TroopKind::Depot, FAR),
            Err(Refusal::OutsideArena)
        );
        plan.add_troop(TroopKind::Depot, LARGE).unwrap();
        assert_eq!(plan.money(), BUDGET - 150);
        assert_eq!(
            plan.add_troop(TroopKind::Garrison, LARGE),
            Err(Refusal::HouseTaken)
        );
        assert!(plan.sell_troop(LARGE));
        assert_eq!(plan.money(), BUDGET);
    }

    #[test]
    fn a_depot_needs_money() {
        let mut plan = plan();
        let wall = Edge {
            start: Vec2::new(-400.0, -100.0),
            end: Vec2::new(400.0, -100.0),
        };
        for _ in 0..3 {
            plan.add_wall(wall).unwrap();
        }
        plan.add_wall(Edge {
            end: Vec2::new(100.0, -100.0),
            ..wall
        })
        .unwrap();

        assert_eq!(
            plan.add_troop(TroopKind::Depot, LARGE),
            Err(Refusal::NoMoney)
        );
    }

    #[test]
    fn a_gate_stands_on_a_wall_and_is_sold_with_it() {
        let mut plan = plan();
        assert_eq!(
            plan.gate_place(Vec2::new(-95.0, 0.0), 10.0),
            Err(Refusal::NoWall)
        );
        plan.add_zone(&block(-100.0, -100.0, 100.0, 100.0)).unwrap();
        assert!(plan.lacks_gates());

        let place = plan.gate_place(Vec2::new(-95.0, 0.0), 10.0).unwrap();
        assert_eq!(place, Vec2::new(-100.0, 0.0));
        plan.add_gate(place).unwrap();
        assert!(!plan.lacks_gates());
        assert_eq!(plan.money(), BUDGET - 820);

        assert!(plan.sell_at(Vec2::new(100.0, 50.0), 5.0));
        assert_eq!(plan.defences(), &Defences::default());
        assert!(!plan.sell_at(Vec2::new(100.0, 50.0), 5.0));
    }

    #[test]
    fn a_gate_in_one_zone_does_not_serve_another() {
        let mut plan = plan();
        plan.add_zone(&block(-100.0, -100.0, 0.0, 0.0)).unwrap();
        plan.add_zone(&block(100.0, 100.0, 200.0, 200.0)).unwrap();

        plan.add_gate(Vec2::new(-100.0, -50.0)).unwrap();
        assert!(plan.lacks_gates());

        plan.add_gate(Vec2::new(100.0, 150.0)).unwrap();
        assert!(!plan.lacks_gates());
    }

    #[test]
    fn gates_do_not_stand_on_each_other() {
        let mut plan = plan();
        plan.add_zone(&block(-100.0, -100.0, 100.0, 100.0)).unwrap();
        plan.add_gate(Vec2::new(-100.0, 0.0)).unwrap();

        let next_to_it = plan.gate_place(Vec2::new(-100.0, GATE_LENGTH - 1.0), 5.0);
        assert_eq!(next_to_it, Err(Refusal::GateTaken));
        assert!(
            plan.gate_place(Vec2::new(-100.0, GATE_LENGTH + 1.0), 5.0)
                .is_ok()
        );
    }

    #[test]
    fn a_gate_is_sold_before_its_wall() {
        let mut plan = plan();
        plan.add_zone(&block(-100.0, -100.0, 100.0, 100.0)).unwrap();
        plan.add_gate(Vec2::new(-100.0, 0.0)).unwrap();

        assert!(plan.sell_at(Vec2::new(-102.0, 1.0), 5.0));
        assert_eq!(plan.defences().gates.len(), 0);
        assert_eq!(plan.defences().zones.len(), 1);
    }
}

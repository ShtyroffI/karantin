//! Soldiers that shoot at zombies from houses.

use std::ops::RangeInclusive;

use glam::{Vec2, Vec3};

use crate::defences::edges;
use crate::ground::Ground;
use crate::person::{Health, Person};
use crate::random::Random;
use crate::skyline::Skyline;
use crate::walk_map::WalkMap;

/// Houses smaller than this are too small for soldiers, in square metres.
pub const SMALLEST_HOUSE: f32 = 50.0;
const HOUSE_PER_FIGHTER: f32 = 50.0;
const FIGHTERS: RangeInclusive<u32> = 2..=20;

/// Height of a window and of a zombie's chest above the ground, in metres.
const WINDOW: f32 = 3.0;
const CHEST: f32 = 1.0;
/// How high above the roof a sniper holds the rifle, in metres.
const ABOVE_ROOF: f32 = 1.5;
/// Zombies closer than this to a house storm it, in metres.
const DOORSTEP: f32 = 3.0;
/// Whoever is closer than this to a house is always seen from it, in metres. Otherwise the walls
/// of the house next door would hide those who stand at the door.
const POINT_BLANK: f32 = 5.0;
/// The nearest zombies are looked at one by one, and a house may hide them all.
const MOST_LOOKS: usize = 120;

pub const BLAST_RADIUS: f32 = 8.0;
/// Zombies compared by a mortar before a shot. It aims at the one in the thickest crowd.
const AIMS: usize = 24;
/// A mortar does not fire where one resident stands beside fewer zombies than this.
const ZOMBIES_PER_RESIDENT: i32 = 4;
/// Single zombies are not worth a shell.
const SMALLEST_CROWD: i32 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TroopKind {
    Garrison,
    Mortar,
    Sniper,
    Turret,
}

impl TroopKind {
    pub const ALL: [Self; 4] = [Self::Garrison, Self::Mortar, Self::Sniper, Self::Turret];

    /// How far from the house it shoots, in metres.
    pub fn range(self) -> RangeInclusive<f32> {
        match self {
            Self::Garrison => 0.0..=80.0,
            Self::Mortar => 100.0..=500.0,
            Self::Sniper => 0.0..=250.0,
            Self::Turret => 0.0..=60.0,
        }
    }

    /// Only a garrison is larger in a larger house. `surface` in square metres.
    pub fn fighters(self, surface: f32) -> u32 {
        match self {
            Self::Garrison => {
                let fighters = (surface / HOUSE_PER_FIGHTER) as u32;
                fighters.clamp(*FIGHTERS.start(), *FIGHTERS.end())
            }
            Self::Mortar | Self::Sniper | Self::Turret => 1,
        }
    }

    /// Shots of one fighter per second.
    fn fire_rate(self) -> f32 {
        match self {
            Self::Garrison => 0.45,
            Self::Mortar => 0.2,
            Self::Sniper => 1.0 / 1.5,
            Self::Turret => 10.0,
        }
    }

    /// Part of the shots that hit.
    fn accuracy(self) -> f32 {
        match self {
            Self::Garrison => 0.45,
            Self::Turret => 0.4,
            Self::Mortar | Self::Sniper => 1.0,
        }
    }

    /// How long one zombie needs to storm the house, in seconds.
    fn strength(self, fighters: u32) -> f32 {
        match self {
            Self::Garrison => 60.0 + 12.0 * fighters as f32,
            Self::Turret => 50.0,
            Self::Mortar | Self::Sniper => 80.0,
        }
    }
}

/// Something to see and to hear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BattleEvent {
    Shot {
        from: Vec3,
        to: Vec3,
    },
    /// A shell has fallen here.
    Blast {
        center: Vec2,
    },
}

pub struct Troop {
    pub kind: TroopKind,
    /// The number of the house.
    pub house: usize,
    pub fighters: u32,
    /// Seconds of storm left for one zombie.
    strength: f32,
    /// Shots that are ready. Parts of a shot add up.
    ready_shots: f32,
    walls: Vec<Vec2>,
    middle: Vec2,
    /// From the middle to the farthest corner, in metres.
    reach: f32,
    muzzle_height: f32,
    doorstep: Vec<usize>,
}

impl Troop {
    /// `None` when there is no such house or it is too small.
    pub(crate) fn new(ground: &Ground, kind: TroopKind, house: usize) -> Option<Self> {
        let building = ground.house(house)?;
        let footprint = &building.footprint;
        let fighters = kind.fighters(footprint.surface());
        let middle = footprint.middle();
        let distances = footprint
            .outline()
            .iter()
            .map(|corner| corner.distance(middle));
        (footprint.surface() >= SMALLEST_HOUSE).then(|| Self {
            kind,
            house,
            fighters,
            strength: kind.strength(fighters),
            ready_shots: 0.0,
            walls: footprint.outline().to_vec(),
            middle,
            reach: distances.fold(0.0, f32::max),
            muzzle_height: match kind {
                TroopKind::Sniper => building.height + ABOVE_ROOF,
                TroopKind::Garrison | TroopKind::Mortar | TroopKind::Turret => WINDOW,
            },
            doorstep: doorstep(ground.map(), footprint.outline()),
        })
    }

    /// From 1 for a fresh troop to 0 for a lost one.
    pub fn strength(&self) -> f32 {
        (self.strength / self.kind.strength(self.fighters)).max(0.0)
    }

    /// Cells from which zombies storm the house.
    pub(crate) fn doorstep(&self) -> &[usize] {
        &self.doorstep
    }

    /// One zombie storms the house for some seconds.
    pub(crate) fn hit(&mut self, seconds: f32) {
        self.strength -= seconds;
    }

    /// The nearest point of the outer walls.
    fn nearest_wall(&self, point: Vec2) -> Vec2 {
        edges(&self.walls)
            .map(|edge| edge.at(edge.nearest(point)))
            .min_by(|a, b| {
                let distance = |wall: &Vec2| wall.distance_squared(point);
                distance(a).total_cmp(&distance(b))
            })
            .unwrap_or(self.middle)
    }

    /// Takes the shots that have become ready in this many seconds.
    fn take_shots(&mut self, seconds: f32) -> u32 {
        self.ready_shots += self.kind.fire_rate() * self.fighters as f32 * seconds;
        let shots = self.ready_shots.floor();
        self.ready_shots -= shots;
        shots as u32
    }

    /// Keeps a shot for the moment when somebody comes.
    fn wait(&mut self) {
        self.ready_shots = 1.0;
    }

    /// Zombies within range, the nearest first, with their distances.
    fn zombies_in_range(&self, people: &[Person]) -> Vec<(usize, f32)> {
        let range = self.kind.range();
        let farthest = range.end() + self.reach;
        let mut zombies: Vec<(usize, f32)> = people
            .iter()
            .enumerate()
            .filter(|(_, person)| person.health == Health::Zombie)
            .map(|(index, person)| (index, person.ground()))
            .filter(|(_, place)| place.distance_squared(self.middle) <= farthest * farthest)
            .map(|(index, place)| (index, self.nearest_wall(place).distance(place)))
            .filter(|(_, distance)| range.contains(distance))
            .collect();
        zombies.sort_by(|a, b| a.1.total_cmp(&b.1));
        zombies
    }
}

struct Shell {
    target: Vec2,
    /// Steps until it falls.
    falls_in: u32,
}

/// All troops of the player and their shells in the air.
#[derive(Default)]
pub(crate) struct Army {
    troops: Vec<Troop>,
    shells: Vec<Shell>,
}

/// Steps between the shot of a mortar and the explosion.
const SHELL_FLIGHT: u32 = 10;

impl Army {
    pub fn troops(&self) -> &[Troop] {
        &self.troops
    }

    /// Only one troop fits in a house.
    pub fn deploy(&mut self, troop: Troop) -> bool {
        let is_free = self.troops.iter().all(|other| other.house != troop.house);
        if is_free {
            self.troops.push(troop);
        }
        is_free
    }

    pub fn hit(&mut self, troop: usize, seconds: f32) {
        self.troops[troop].hit(seconds);
    }

    /// Removes the troops whose houses were taken. Tells whether there were any.
    pub fn bury(&mut self) -> bool {
        let before = self.troops.len();
        self.troops.retain(|troop| troop.strength > 0.0);
        self.troops.len() < before
    }

    /// Everyone shoots for some seconds, and the shells in the air fly on.
    pub fn fight(
        &mut self,
        seconds: f32,
        people: &mut [Person],
        skyline: &Skyline,
        random: &mut Random,
    ) -> Vec<BattleEvent> {
        let mut events = self.land_shells(people);
        for troop in &mut self.troops {
            let shots = troop.take_shots(seconds);
            if shots == 0 {
                continue;
            }
            if troop.kind == TroopKind::Mortar {
                match aim(troop, people, random) {
                    Some(target) => self.shells.push(Shell {
                        target,
                        falls_in: SHELL_FLIGHT,
                    }),
                    None => troop.wait(),
                }
            } else {
                shoot(troop, shots, people, skyline, random, &mut events);
            }
        }
        events
    }

    fn land_shells(&mut self, people: &mut [Person]) -> Vec<BattleEvent> {
        for shell in &mut self.shells {
            shell.falls_in -= 1;
        }
        let (flying, fallen) = std::mem::take(&mut self.shells)
            .into_iter()
            .partition(|shell| shell.falls_in > 0);
        self.shells = flying;
        let fallen: Vec<Shell> = fallen;
        fallen
            .into_iter()
            .map(|shell| {
                explode(shell.target, people);
                BattleEvent::Blast {
                    center: shell.target,
                }
            })
            .collect()
    }
}

/// An explosion kills everyone around, healthy or not.
fn explode(center: Vec2, people: &mut [Person]) {
    let is_near = |person: &&mut Person| person.ground().distance(center) <= BLAST_RADIUS;
    for person in people.iter_mut().filter(is_near) {
        person.health = Health::Dead;
    }
}

/// Fires at the nearest zombies in sight. Bullets never hit people.
fn shoot(
    troop: &mut Troop,
    shots: u32,
    people: &mut [Person],
    skyline: &Skyline,
    random: &mut Random,
    events: &mut Vec<BattleEvent>,
) {
    let zombies = troop.zombies_in_range(people);
    let line_to = |index: usize| {
        let target = people[index].position + Vec3::Z * CHEST;
        let muzzle = troop.nearest_wall(target.truncate());
        (muzzle.extend(troop.muzzle_height), target)
    };
    let mut targets = zombies
        .iter()
        .take(MOST_LOOKS)
        .map(|&(index, distance)| (index, distance, line_to(index)))
        .filter(|&(_, distance, (from, to))| {
            distance <= POINT_BLANK || skyline.is_clear(from, to, troop.house)
        })
        .map(|(index, _, line)| (index, line));

    let mut killed = Vec::new();
    let mut target = targets.next();
    if target.is_none() {
        troop.wait();
        return;
    }
    for _ in 0..shots {
        let Some((index, (from, to))) = target else {
            break;
        };
        events.push(BattleEvent::Shot { from, to });
        if random.fraction() < troop.kind.accuracy() {
            killed.push(index);
            target = targets.next();
        }
    }
    for index in killed {
        people[index].health = Health::Dead;
    }
}

/// The middle of the thickest crowd of zombies, unless too many residents stand there.
fn aim(troop: &Troop, people: &[Person], random: &mut Random) -> Option<Vec2> {
    let zombies = troop.zombies_in_range(people);
    if zombies.is_empty() {
        return None;
    }
    let candidates = (0..AIMS).map(|_| people[zombies[random.index(zombies.len())].0].ground());
    let (gain, target) = candidates
        .map(|place| (gain(place, people), place))
        .max_by_key(|&(gain, _)| gain)?;
    (gain >= SMALLEST_CROWD).then_some(target)
}

fn gain(place: Vec2, people: &[Person]) -> i32 {
    let is_near = |person: &&Person| person.ground().distance(place) <= BLAST_RADIUS;
    let worth = |person: &Person| match person.health {
        Health::Healthy => -ZOMBIES_PER_RESIDENT,
        Health::Bitten | Health::Zombie => 1,
        Health::Dead => 0,
    };
    people.iter().filter(is_near).map(worth).sum()
}

/// Open cells beside the outer walls.
fn doorstep(map: &WalkMap, walls: &[Vec2]) -> Vec<usize> {
    let mut cells = Vec::new();
    for edge in edges(walls) {
        let path = [edge.start, edge.end];
        map.grid()
            .for_cells_on_path(&path, DOORSTEP * 2.0, |cell| cells.push(cell));
    }
    cells.sort_unstable();
    cells.dedup();
    cells.retain(|&cell| map.is_open(cell));
    cells
}

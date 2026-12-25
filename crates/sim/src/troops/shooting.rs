//! Bullets of the shooters and shells of the mortars.

use glam::{Vec2, Vec3};

use super::{BattleEvent, Troop};
use crate::person::{Health, Person};
use crate::random::Random;
use crate::skyline::Skyline;

/// Height of a zombie's chest above the ground, in metres.
const CHEST: f32 = 1.0;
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
/// Steps between the shot of a mortar and the explosion.
const SHELL_FLIGHT: u32 = 10;

pub(super) struct Shell {
    target: Vec2,
    /// Steps until it falls.
    falls_in: u32,
}

/// Sends a shell into the thickest crowd. Returns the number of shots fired.
pub(super) fn launch(
    troop: &Troop,
    zombies: &[(usize, Vec2)],
    people: &[Person],
    random: &mut Random,
    shells: &mut Vec<Shell>,
) -> u32 {
    let Some(target) = aim(troop, zombies, people, random) else {
        return 0;
    };
    shells.push(Shell {
        target,
        falls_in: SHELL_FLIGHT,
    });
    1
}

pub(super) fn land_shells(shells: &mut Vec<Shell>, people: &mut [Person]) -> Vec<BattleEvent> {
    for shell in shells.iter_mut() {
        shell.falls_in -= 1;
    }
    let (flying, fallen): (Vec<Shell>, Vec<Shell>) = std::mem::take(shells)
        .into_iter()
        .partition(|shell| shell.falls_in > 0);
    *shells = flying;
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

/// An explosion kills everyone around, healthy or not.
fn explode(center: Vec2, people: &mut [Person]) {
    let is_near = |person: &&mut Person| person.ground().distance(center) <= BLAST_RADIUS;
    for person in people.iter_mut().filter(is_near) {
        person.health = Health::Dead;
    }
}

/// Fires at the nearest zombies in sight. Bullets never hit people. Returns the number of shots
/// fired.
pub(super) fn shoot(
    troop: &Troop,
    shots: u32,
    zombies: &[(usize, Vec2)],
    people: &mut [Person],
    skyline: &Skyline,
    random: &mut Random,
    events: &mut Vec<BattleEvent>,
) -> u32 {
    let zombies = troop.zombies_in_range(zombies, people);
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
    let mut fired = 0;
    while fired < shots {
        let Some((index, (from, to))) = target else {
            break;
        };
        events.push(BattleEvent::Shot { from, to });
        fired += 1;
        if random.fraction() < troop.kind.accuracy().get() {
            killed.push(index);
            target = targets.next();
        }
    }
    for index in killed {
        people[index].health = Health::Dead;
    }
    fired
}

/// The middle of the thickest crowd of zombies, unless too many residents stand there.
fn aim(
    troop: &Troop,
    zombies: &[(usize, Vec2)],
    people: &[Person],
    random: &mut Random,
) -> Option<Vec2> {
    let zombies = troop.zombies_in_range(zombies, people);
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

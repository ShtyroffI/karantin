//! Runs the city in its own thread, so that the picture never waits for the rules.
//!
//! The thread always prepares one moment ahead. The window shows it when its time comes and asks
//! for the next one.

use std::error::Error;
use std::fmt;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use glam::Vec3;
use render::{BarrierLook, BarrierShape, Dot, DotLook};
use sim::barriers::{Barrier, Piece};
use sim::crowd::Crowd;
use sim::person::{Health, Person};
use sim::troops::{BattleEvent, Troop, TroopKind};

use crate::battle::{BattleReport, Stationed};

/// The city after some steps.
pub struct Moment {
    /// The living. They move from their places of the moment before.
    pub dots: Vec<Dot>,
    pub report: BattleReport,
    /// Shots and blasts of these steps.
    pub events: Vec<BattleEvent>,
    pub step_times: Vec<Duration>,
}

enum Order {
    MakeMoment { steps: u32 },
    Deploy { kind: TroopKind, house: usize },
}

pub struct World {
    orders: Sender<Order>,
    moments: Receiver<Moment>,
}

#[derive(Debug)]
pub struct WorldStopped;

impl fmt::Display for WorldStopped {
    fn fmt(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("the city has stopped because of an error in its rules")
    }
}

impl Error for WorldStopped {}

impl World {
    /// Makes the crowd in the new thread, because that takes a while, and starts to prepare the
    /// first moment at once.
    pub fn start(make_crowd: impl FnOnce() -> Crowd + Send + 'static) -> Self {
        let (orders, inbox) = channel();
        let (outbox, moments) = channel();
        thread::spawn(move || run(make_crowd(), &inbox, &outbox));
        let world = Self { orders, moments };
        world.prepare(1);
        world
    }

    /// Takes the prepared moment and starts to prepare the next one, `steps` later.
    /// `None` when it is not ready yet.
    pub fn next_moment(&self, steps: u32) -> Result<Option<Moment>, WorldStopped> {
        match self.moments.try_recv() {
            Ok(moment) => {
                self.prepare(steps);
                Ok(Some(moment))
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(WorldStopped),
        }
    }

    /// Puts soldiers into a house.
    pub fn deploy(&self, kind: TroopKind, house: usize) {
        self.send(Order::Deploy { kind, house });
    }

    fn prepare(&self, steps: u32) {
        self.send(Order::MakeMoment { steps });
    }

    fn send(&self, order: Order) {
        // A stopped thread is reported by `next_moment`.
        let _ = self.orders.send(order);
    }
}

/// Ends when the window is gone or the game starts again.
fn run(mut crowd: Crowd, orders: &Receiver<Order>, moments: &Sender<Moment>) {
    let mut deployed = 0;
    while let Ok(order) = orders.recv() {
        match order {
            Order::Deploy { kind, house } => {
                // The player has been refused already where soldiers cannot go.
                crowd.deploy(kind, house);
                deployed += 1;
            }
            Order::MakeMoment { steps } => {
                if moments
                    .send(make_moment(&mut crowd, steps, deployed))
                    .is_err()
                {
                    return;
                }
            }
        }
    }
}

fn make_moment(crowd: &mut Crowd, steps: u32, deployed: usize) -> Moment {
    let before: Vec<Vec3> = crowd
        .people()
        .iter()
        .map(|person| person.position)
        .collect();
    let step = |_| {
        let start = Instant::now();
        crowd.step();
        start.elapsed()
    };
    let step_times = (0..steps).map(step).collect();
    let dot = |(person, from): (&Person, Vec3)| {
        look(person.health).map(|look| Dot::new(from, person.position, look))
    };
    let troops = crowd.troops().iter();
    Moment {
        dots: crowd.people().iter().zip(before).filter_map(dot).collect(),
        report: BattleReport {
            census: crowd.census(),
            troops: troops.map(stationed).collect(),
            barriers: crowd.barriers().iter().map(shape).collect(),
            deployed,
            aftermath: crowd.aftermath(),
        },
        events: crowd.take_events(),
        step_times,
    }
}

fn stationed(troop: &Troop) -> Stationed {
    Stationed {
        kind: troop.kind,
        house: troop.house,
        supply: Some(troop.supply()),
        strength: troop.strength(),
    }
}

/// The dead are not drawn.
fn look(health: Health) -> Option<DotLook> {
    match health {
        Health::Healthy => Some(DotLook::Healthy),
        Health::Bitten => Some(DotLook::Bitten),
        Health::Zombie => Some(DotLook::Zombie),
        Health::Dead => None,
    }
}

pub fn shape(piece: &Piece) -> BarrierShape {
    BarrierShape {
        start: piece.edge.start,
        end: piece.edge.end,
        kind: match piece.kind {
            Barrier::Wall => BarrierLook::Wall,
            Barrier::Gate => BarrierLook::Gate,
        },
        strength: piece.strength(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_city;

    fn world() -> World {
        let ground = test_city::ground();
        World::start(move || {
            let residents = ground.settle(10, 1);
            Crowd::new(ground, &residents, &Default::default(), 1)
        })
    }

    fn wait_for_moment(world: &World, steps: u32) -> Moment {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(10) {
            if let Some(moment) = world.next_moment(steps).unwrap() {
                return moment;
            }
            thread::sleep(Duration::from_millis(1));
        }
        panic!("the world made no moment");
    }

    #[test]
    fn a_moment_has_as_many_steps_as_were_asked_for_before() {
        let world = world();

        assert_eq!(wait_for_moment(&world, 4).step_times.len(), 1);
        assert_eq!(wait_for_moment(&world, 2).step_times.len(), 4);
        assert_eq!(wait_for_moment(&world, 1).step_times.len(), 2);
    }

    #[test]
    fn a_moment_tells_how_many_orders_it_has_seen() {
        let world = world();
        assert_eq!(wait_for_moment(&world, 1).report.deployed, 0);

        world.deploy(TroopKind::Sniper, test_city::LARGE);
        let start = Instant::now();
        let report = loop {
            let report = wait_for_moment(&world, 1).report;
            if report.deployed == 1 || start.elapsed() > Duration::from_secs(10) {
                break report;
            }
        };

        let [troop] = report.troops[..] else {
            panic!("expected one troop: {:?}", report.troops);
        };
        assert_eq!(
            (troop.kind, troop.house),
            (TroopKind::Sniper, test_city::LARGE)
        );
        assert!(troop.supply.is_some());
    }
}

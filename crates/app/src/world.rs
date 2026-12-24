//! Runs the city in its own thread, so that the picture never waits for the rules.
//!
//! The thread always prepares one moment ahead. The window shows it when its time comes and asks
//! for the next one.

use std::error::Error;
use std::fmt;
use std::sync::mpsc::{Receiver, Sender, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use glam::{Vec2, Vec3};
use render::{Dot, DotLook};
use sim::crowd::{Census, Crowd};
use sim::person::{Health, Person};

/// The city after some steps.
pub struct Moment {
    /// They move from the places of the moment before.
    pub dots: Vec<Dot>,
    pub census: Census,
    pub step_times: Vec<Duration>,
}

enum Order {
    MakeMoment { steps: u32 },
    Call(Vec2),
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
    /// Starts to prepare the first moment at once.
    pub fn start(crowd: Crowd) -> Self {
        let (orders, inbox) = channel();
        let (outbox, moments) = channel();
        thread::spawn(move || run(crowd, &inbox, &outbox));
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

    /// Calls residents to a point of the map.
    pub fn call(&self, point: Vec2) {
        self.send(Order::Call(point));
    }

    fn prepare(&self, steps: u32) {
        self.send(Order::MakeMoment { steps });
    }

    fn send(&self, order: Order) {
        // A stopped thread is reported by `next_moment`.
        let _ = self.orders.send(order);
    }
}

/// Ends when the window is gone.
fn run(mut crowd: Crowd, orders: &Receiver<Order>, moments: &Sender<Moment>) {
    while let Ok(order) = orders.recv() {
        match order {
            Order::Call(point) => crowd.call(point),
            Order::MakeMoment { steps } => {
                if moments.send(make_moment(&mut crowd, steps)).is_err() {
                    return;
                }
            }
        }
    }
}

fn make_moment(crowd: &mut Crowd, steps: u32) -> Moment {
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
    let dot =
        |(person, from): (&Person, Vec3)| Dot::new(from, person.position, look(person.health));
    Moment {
        dots: crowd.people().iter().zip(before).map(dot).collect(),
        census: crowd.census(),
        step_times,
    }
}

fn look(health: Health) -> DotLook {
    match health {
        Health::Healthy => DotLook::Healthy,
        Health::Bitten => DotLook::Bitten,
        Health::Zombie => DotLook::Zombie,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sim::city::CityMap;

    fn world() -> World {
        let city = CityMap {
            name: "Test".into(),
            size: Vec2::splat(100.0),
            buildings: vec![],
            walls: vec![],
            roads: vec![],
            water: vec![],
            greenery: vec![],
        };
        World::start(Crowd::new(&city, 10, 1))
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
        world.call(Vec2::ZERO);

        assert_eq!(wait_for_moment(&world, 4).step_times.len(), 1);
        assert_eq!(wait_for_moment(&world, 2).step_times.len(), 4);
        assert_eq!(wait_for_moment(&world, 1).step_times.len(), 2);
    }
}

use sim::troops::TroopKind;

/// What the player holds and puts on the map with a click.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Tool {
    Troop(TroopKind),
    Zone,
    Wall,
    Gate,
}

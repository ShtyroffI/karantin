/// Why something cannot be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NoMoney,
    /// The zones would cover too much of the arena.
    ZonesTooLarge,
    OutsideArena,
    /// The edge of a zone would cross itself.
    CrossedEdges,
    /// The corners do not make a zone.
    NotAZone,
    /// A gate needs a wall here.
    NoWall,
    /// Another gate is already here.
    GateTaken,
    /// A gate would take a part of a damaged stretch of wall.
    DamagedWall,
    NoHouse,
    HouseTooSmall,
    HouseTaken,
}

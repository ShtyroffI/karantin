//! Rules for the player: money, what may be built where, and who wins.

mod outcome;
mod plan;
mod prices;
mod refusal;
mod tool;

pub use outcome::Outcome;
pub use plan::{LARGEST_COVERAGE, Plan, walls_with_corner};
pub use prices::{BUDGET, Prices, troop_price, wall_price};
pub use refusal::Refusal;
pub use tool::Tool;

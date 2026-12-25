//! Rules for the player: money, what may be built where, and who wins.

mod outcome;
mod plan;
pub mod prices;
mod refusal;
mod repair;
mod tool;
mod waves;
mod worth;

pub use outcome::Outcome;
pub use plan::{LARGEST_COVERAGE, Plan, walls_with_corner};
pub use prices::{Prices, troop_price, wall_price};
pub use refusal::Refusal;
pub use repair::WornWall;
pub use tool::Tool;
pub use waves::{BUDGET, PER_SURVIVOR, START_MONEY, WAVES, Wave};

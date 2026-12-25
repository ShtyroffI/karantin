//! What the player is told about repairs and refills.

use super::with_shortage;
use crate::hud;
use crate::pointer::Pointer;
use crate::session::Session;
use crate::words;

/// How worn the wall is, and what a click would pay to mend it.
pub fn tip(session: &Session, pointer: &Pointer) -> Option<String> {
    let wall = session.repair_offer(pointer)?;
    Some(with_shortage(session, words::worn_wall(wall), wall.price))
}

/// The button of an action with this price, if there is anything to do.
pub fn offer(session: &Session, price: u32) -> Option<hud::Price> {
    (price > 0).then(|| hud::Price {
        text: format!("${price}"),
        is_affordable: price <= session.money(),
    })
}

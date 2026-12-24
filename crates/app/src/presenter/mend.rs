//! What the player is told about repairs and refills.

use super::{state_tip, told_troop, with_shortage};
use crate::hud;
use crate::pointer::Pointer;
use crate::session::{Mend, Session};
use crate::words;

/// What a troop has, or how worn a wall is, and what a click would pay to mend it.
pub fn tip(session: &Session, pointer: &Pointer) -> Option<String> {
    let troop = pointer
        .house
        .and_then(|house| told_troop(session, house))
        .map(|troop| state_tip(session, troop));
    match (troop, session.mend_under(pointer)) {
        (Some(tip), Some(Mend::Refill { price, .. })) => {
            let tip = format!("{tip}, пополнить ${price}");
            Some(with_shortage(session, tip, price))
        }
        (None, Some(Mend::Repair(wall))) => {
            Some(with_shortage(session, words::worn_wall(wall), wall.price))
        }
        (tip, _) => tip,
    }
}

/// The button of an action with this price, if there is anything to do.
pub fn offer(session: &Session, price: u32) -> Option<hud::Price> {
    (price > 0).then(|| hud::Price {
        text: format!("${price}"),
        is_affordable: price <= session.money(),
    })
}

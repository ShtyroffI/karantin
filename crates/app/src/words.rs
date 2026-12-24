//! Russian words for what the game tells the player.

use game::Refusal;
use sim::troops::TroopKind;

pub fn troop_name(kind: TroopKind) -> &'static str {
    match kind {
        TroopKind::Garrison => "Гарнизон",
        TroopKind::Mortar => "Миномёт",
        TroopKind::Sniper => "Снайпер",
        TroopKind::Turret => "Турель",
    }
}

/// «1 боец», «2 бойца», «5 бойцов».
pub fn fighters(count: u32) -> String {
    let word = plural(count, ["боец", "бойца", "бойцов"]);
    format!("{count} {word}")
}

/// Chooses the form of a noun for a number: for 1, for 2 and for 5.
fn plural(count: u32, [one, few, many]: [&str; 3]) -> &str {
    let is_teen = (11..=14).contains(&(count % 100));
    match count % 10 {
        1 if !is_teen => one,
        2..=4 if !is_teen => few,
        _ => many,
    }
}

pub fn refusal(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::NoMoney => "Не хватает денег",
        Refusal::ZonesTooLarge => "Зоны займут больше 30% участка",
        Refusal::OutsideArena => "За пределами участка",
        Refusal::CrossedEdges => "Стены зоны пересекаются",
        Refusal::NotAZone => "Для зоны нужны хотя бы три угла",
        Refusal::NoWall => "Здесь нет стены",
        Refusal::GateTaken => "Здесь уже есть ворота",
        Refusal::NoHouse => "Здесь нет дома",
        Refusal::HouseTooSmall => "Дом слишком мал",
        Refusal::HouseTaken => "Дом занят",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fighters_are_counted_in_russian() {
        let counted = [1, 2, 4, 5, 11, 12, 20].map(fighters);

        assert_eq!(
            counted,
            [
                "1 боец",
                "2 бойца",
                "4 бойца",
                "5 бойцов",
                "11 бойцов",
                "12 бойцов",
                "20 бойцов"
            ]
        );
        assert_eq!(plural(21, ["a", "b", "c"]), "a");
    }
}

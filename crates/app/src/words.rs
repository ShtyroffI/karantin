//! Russian words for what the game tells the player.

use game::{Refusal, WAVES, WornWall};
use sim::troops::TroopKind;

pub fn troop_name(kind: TroopKind) -> &'static str {
    match kind {
        TroopKind::Garrison => "Гарнизон",
        TroopKind::Mortar => "Миномёт",
        TroopKind::Sniper => "Снайпер",
        TroopKind::Turret => "Турель",
        TroopKind::Depot => "Склад",
    }
}

/// «Гарнизон, 7 бойцов»: only the garrison has more than one fighter.
pub fn troop_title(kind: TroopKind, fighters_in_house: u32) -> String {
    let name = troop_name(kind);
    if kind == TroopKind::Garrison {
        format!("{name}, {}", fighters(fighters_in_house))
    } else {
        name.to_string()
    }
}

/// How far a troop in a house of this height reaches, and what of it is due to the height.
pub fn range(kind: TroopKind, house_height: f32) -> String {
    let range = kind.range(house_height);
    let (nearest, farthest) = (*range.start(), *range.end());
    let bonus = kind.height_bonus(house_height).round();
    if nearest > 0.0 {
        format!("{nearest:.0}-{farthest:.0} м")
    } else if bonus > 0.0 {
        format!("{farthest:.0} м, высота +{bonus:.0}")
    } else {
        format!("{farthest:.0} м")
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

/// «Волна 2 из 3».
pub fn wave(number: usize) -> String {
    format!("Волна {number} из {}", WAVES.len())
}

/// Never 100%, because the wall is worn.
pub fn worn_wall(wall: WornWall) -> String {
    let percent = (wall.strength * 100.0).round().min(99.0);
    format!("Стена, прочность {percent}%, починить ${}", wall.price)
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
        Refusal::DamagedWall => "Сначала почините стену",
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

    #[test]
    fn a_range_tells_what_the_height_adds() {
        let farthest = TroopKind::Garrison.farthest().get();

        assert_eq!(
            range(TroopKind::Garrison, 10.0),
            format!("{} м, высота +8", farthest + 8.0)
        );
        assert_eq!(range(TroopKind::Garrison, 4.0), format!("{farthest} м"));
        assert_eq!(range(TroopKind::Mortar, 29.0), "100-500 м");
        assert_eq!(range(TroopKind::Depot, 29.0), "150 м");
    }
}

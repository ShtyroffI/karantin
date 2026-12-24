//! Russian words for what the game tells the player.

use game::{Refusal, WAVES, WornWall};
use sim::troops::{Supply, TroopKind};

pub fn troop_name(kind: TroopKind) -> &'static str {
    match kind {
        TroopKind::Garrison => "Гарнизон",
        TroopKind::Mortar => "Миномёт",
        TroopKind::Sniper => "Снайпер",
        TroopKind::Turret => "Турель",
        TroopKind::Depot => "Склад",
    }
}

/// What a troop in a house is and has left: «Гарнизон, 7 бойцов, патроны 60%».
pub fn troop_state(kind: TroopKind, fighters_in_house: u32, supply: Supply) -> String {
    if kind == TroopKind::Depot {
        return depot_state(supply);
    }
    let mut parts = vec![troop_name(kind).to_string()];
    if kind == TroopKind::Garrison {
        parts.push(fighters(fighters_in_house));
    }
    if supply.left == 0 {
        parts.push("без патронов".to_string());
    } else {
        if supply.is_reloading {
            parts.push("перезаряжается".to_string());
        }
        parts.push(format!("патроны {}%", percent_left(supply)));
    }
    parts.join(", ")
}

/// Adds how far a shooter in a house of this height reaches. A depot does not shoot.
pub fn with_range(tip: String, kind: TroopKind, house_height: f32) -> String {
    if kind == TroopKind::Depot {
        return tip;
    }
    let range = kind.range(house_height);
    let (nearest, farthest) = (*range.start(), *range.end());
    if nearest > 0.0 {
        format!("{tip}, бьёт на {nearest:.0}-{farthest:.0} м")
    } else {
        format!("{tip}, бьёт на {farthest:.0} м")
    }
}

fn depot_state(Supply { left, full, .. }: Supply) -> String {
    let name = troop_name(TroopKind::Depot);
    if left == 0 {
        format!("{name} пуст")
    } else {
        format!("{name}, ящиков {left} из {full}")
    }
}

/// Rounded down, so that 100 means full, but never 0 while something is left.
fn percent_left(Supply { left, full, .. }: Supply) -> u64 {
    let percent = u64::from(left) * 100 / u64::from(full.max(1));
    percent.max(u64::from(left > 0))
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

    fn supply(left: u32, full: u32) -> Supply {
        Supply {
            left,
            full,
            is_reloading: false,
        }
    }

    #[test]
    fn a_shooter_tells_its_ammunition_in_percent() {
        let garrison = |supply| troop_state(TroopKind::Garrison, 7, supply);
        let reloading = Supply {
            is_reloading: true,
            ..supply(3, 5)
        };

        assert_eq!(garrison(supply(3, 5)), "Гарнизон, 7 бойцов, патроны 60%");
        assert_eq!(
            garrison(reloading),
            "Гарнизон, 7 бойцов, перезаряжается, патроны 60%"
        );
        assert_eq!(
            troop_state(TroopKind::Turret, 1, supply(0, 400)),
            "Турель, без патронов"
        );
    }

    #[test]
    fn a_percent_is_zero_only_when_empty_and_a_hundred_only_when_full() {
        let shown = [(1, 400), (399, 400), (400, 400)]
            .map(|(left, full)| troop_state(TroopKind::Sniper, 1, supply(left, full)));

        assert_eq!(
            shown,
            [
                "Снайпер, патроны 1%",
                "Снайпер, патроны 99%",
                "Снайпер, патроны 100%"
            ]
        );
    }

    #[test]
    fn a_shooter_tells_how_far_it_reaches_from_its_house() {
        let told = |kind| with_range("Войско".to_string(), kind, 29.0);
        let farthest = TroopKind::Garrison.range(29.0).end().round();

        assert_eq!(
            told(TroopKind::Garrison),
            format!("Войско, бьёт на {farthest} м")
        );
        assert_eq!(told(TroopKind::Mortar), "Войско, бьёт на 100-500 м");
        assert_eq!(told(TroopKind::Depot), "Войско");
    }

    #[test]
    fn a_depot_tells_its_crates() {
        let depot = |supply| troop_state(TroopKind::Depot, 1, supply);

        assert_eq!(depot(supply(23, 40)), "Склад, ящиков 23 из 40");
        assert_eq!(depot(supply(0, 40)), "Склад пуст");
    }
}

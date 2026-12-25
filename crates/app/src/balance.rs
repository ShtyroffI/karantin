//! The file with the numbers of the balance, read once when the game starts.

use std::error::Error;
use std::fs;
use std::io::ErrorKind;

use game::{PER_SURVIVOR, START_MONEY, WAVES, prices};
use sim::barriers::WALL_STRENGTH;
use sim::crowd::{FIRST_INFECTED, SLOWEST_TURN, ZOMBIE_HASTE};
use sim::knob::Knob;
use sim::troops::TroopKind;

/// Looked for in the folder where the game is started.
const FILE: &str = "balance.txt";
/// Money and shots counted with larger numbers would not fit.
const HIGHEST: f32 = 100_000.0;

/// Without the file the game keeps its own numbers.
pub fn load() -> Result<(), Box<dyn Error>> {
    match fs::read_to_string(FILE) {
        Ok(text) => {
            for (knob, value) in parse(&text).map_err(|error| format!("{FILE}, {error}"))? {
                knob.start_with(value);
            }
            Ok(())
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("{FILE}: {error}").into()),
    }
}

/// Lines of `name = number`. The rest of a line after `#` is for people.
fn parse(text: &str) -> Result<Vec<(&'static Knob, f32)>, String> {
    let names = names();
    let mut values = Vec::new();
    for (index, line) in text.lines().enumerate() {
        let content = line.split('#').next().unwrap_or_default().trim();
        if content.is_empty() {
            continue;
        }
        let refuse = |why: &str| format!("строка {}: {why}: {content}", index + 1);
        let (name, value) = content
            .split_once('=')
            .ok_or_else(|| refuse("нужно «имя = число»"))?;
        let entry = names
            .iter()
            .find(|entry| entry.name == name.trim())
            .ok_or_else(|| refuse("такого имени нет"))?;
        let value: f32 = value
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| refuse("это не число"))?;
        let lowest = entry.lowest;
        if !(lowest..=HIGHEST).contains(&value) {
            return Err(refuse(&format!("нужно число от {lowest} до {HIGHEST}")));
        }
        if entry.is_whole && value.fract() != 0.0 {
            return Err(refuse("нужно целое число"));
        }
        values.push((entry.knob, value));
    }
    Ok(values)
}

/// A number that may stand in the file.
struct Entry {
    name: String,
    knob: &'static Knob,
    /// The game still works with it.
    lowest: f32,
    /// Money, people and shots are not counted in parts.
    is_whole: bool,
}

fn names() -> Vec<Entry> {
    let mut names = Vec::new();
    let mut add = |name: String, knob, lowest, is_whole| {
        names.push(Entry {
            name,
            knob,
            lowest,
            is_whole,
        });
    };
    let troops = [
        ("гарнизон", TroopKind::Garrison),
        ("турель", TroopKind::Turret),
        ("снайпер", TroopKind::Sniper),
        ("миномёт", TroopKind::Mortar),
        ("склад", TroopKind::Depot),
    ];
    for (troop, kind) in troops {
        let of = |name: &str| format!("{troop}.{name}");
        let nearest = *kind.range(0.0).start();
        add(of("цена"), prices::of_fighter(kind), 0.0, true);
        add(of("дальность"), kind.farthest(), nearest + 1.0, false);
        if kind == TroopKind::Depot {
            add(of("ящиков"), kind.supply(), 1.0, true);
            continue;
        }
        add(of("меткость"), kind.accuracy(), 0.0, false);
        let rate = kind.shots_per_second();
        add(of("выстрелов_в_секунду"), rate, 0.0, false);
        add(of("патронов"), kind.supply(), 1.0, true);
        if let Some((shots, reload)) = kind.magazine() {
            add(of("магазин"), shots, 1.0, true);
            add(of("перезарядка"), reload, 0.0, false);
        }
    }
    let others = [
        ("стена.цена_метра", &prices::METRE_OF_WALL, 0.0, true),
        ("стена.держит_секунд", &WALL_STRENGTH, 1.0, false),
        ("ворота.цена", &prices::GATE, 0.0, true),
        ("зомби.скорость", &ZOMBIE_HASTE, 0.0, false),
        ("зомби.превращение", &SLOWEST_TURN, 0.0, false),
        ("зомби.в_начале_вспышки", &FIRST_INFECTED, 1.0, true),
        ("деньги.на_старте", &START_MONEY, 0.0, true),
        ("деньги.за_выжившего", &PER_SURVIVOR, 0.0, true),
    ];
    for (name, knob, lowest, is_whole) in others {
        add(name.to_string(), knob, lowest, is_whole);
    }
    for (wave, number) in WAVES.iter().zip(1..) {
        let of = |name: &str| format!("волна{number}.{name}");
        add(of("жителей"), &wave.residents, 1.0, true);
        if let Some(reward) = &wave.reward {
            add(of("награда"), reward, 0.0, true);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_the_project_holds_every_number_of_the_game() {
        let values = parse(include_str!("../../../balance.txt")).unwrap();

        for Entry { name, knob, .. } in names() {
            let in_file = values.iter().find(|(known, _)| std::ptr::eq(*known, knob));
            let (_, value) = in_file.unwrap_or_else(|| panic!("{name} is not in the file"));
            assert_eq!(*value, knob.get(), "{name}");
        }
    }

    #[test]
    fn a_line_may_have_a_comma_and_a_remark() {
        let values = parse("# only a remark\n\n гарнизон.меткость = 0,7 # 70%\n").unwrap();

        assert_eq!(values.len(), 1);
        assert_eq!(values[0].1, 0.7);
    }

    #[test]
    fn a_wrong_line_is_named() {
        let error = |text| parse(text).err().unwrap();

        assert!(error("\nгарнизон.меткасть = 1").starts_with("строка 2: такого имени нет"));
        assert!(error("гарнизон.меткость = много").contains("это не число"));
        assert!(error("гарнизон.меткость").contains("нужно «имя = число»"));
        assert!(error("гарнизон.магазин = 0").contains("от 1 до 100000"));
        assert!(error("стена.держит_секунд = NaN").contains("от 1 до"));
        assert!(error("стена.цена_метра = 0.5").contains("целое"));
        assert!(error("миномёт.дальность = 80").contains("от 101 до"));
        assert!(error("гарнизон.цена = 1e30").contains("от 0 до"));
    }
}

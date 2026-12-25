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
        let (_, knob, lowest) = names
            .iter()
            .find(|(known, ..)| known == name.trim())
            .ok_or_else(|| refuse("такого имени нет"))?;
        let value: f32 = value
            .trim()
            .replace(',', ".")
            .parse()
            .map_err(|_| refuse("это не число"))?;
        if !(*lowest..=HIGHEST).contains(&value) {
            return Err(refuse(&format!("нужно число от {lowest} до {HIGHEST}")));
        }
        values.push((*knob, value));
    }
    Ok(values)
}

/// Names in the file, and the lowest number with which the game still works.
fn names() -> Vec<(String, &'static Knob, f32)> {
    let mut names: Vec<(String, &'static Knob, f32)> = Vec::new();
    let troops = [
        ("гарнизон", TroopKind::Garrison),
        ("турель", TroopKind::Turret),
        ("снайпер", TroopKind::Sniper),
        ("миномёт", TroopKind::Mortar),
        ("склад", TroopKind::Depot),
    ];
    for (troop, kind) in troops {
        let mut add = |name: &str, knob, lowest| {
            names.push((format!("{troop}.{name}"), knob, lowest));
        };
        add("цена", prices::of_fighter(kind), 0.0);
        add("дальность", kind.farthest(), 1.0);
        if kind == TroopKind::Depot {
            add("ящиков", kind.supply(), 1.0);
            continue;
        }
        add("меткость", kind.accuracy(), 0.0);
        add("выстрелов_в_секунду", kind.shots_per_second(), 0.0);
        add("патронов", kind.supply(), 1.0);
        if let Some((shots, reload)) = kind.magazine() {
            add("магазин", shots, 1.0);
            add("перезарядка", reload, 0.0);
        }
    }
    let mut add = |name: &str, knob, lowest| names.push((name.to_string(), knob, lowest));
    add("стена.цена_метра", &prices::METRE_OF_WALL, 0.0);
    add("стена.держит_секунд", &WALL_STRENGTH, 1.0);
    add("ворота.цена", &prices::GATE, 0.0);
    add("зомби.скорость", &ZOMBIE_HASTE, 0.0);
    add("зомби.превращение", &SLOWEST_TURN, 0.0);
    add("зомби.в_начале_вспышки", &FIRST_INFECTED, 1.0);
    add("деньги.на_старте", &START_MONEY, 0.0);
    add("деньги.за_выжившего", &PER_SURVIVOR, 0.0);
    for (wave, number) in WAVES.iter().zip(1..) {
        add(&format!("волна{number}.жителей"), &wave.residents, 1.0);
        if let Some(reward) = &wave.reward {
            add(&format!("волна{number}.награда"), reward, 0.0);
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

        for (name, knob, _) in names() {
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
        assert!(error("гарнизон.цена = 1e30").contains("от 0 до"));
    }
}

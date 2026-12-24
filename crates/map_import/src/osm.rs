//! The subset of Overpass `out geom` JSON that the importer reads.

use std::collections::{HashMap, HashSet};

use serde::Deserialize;

#[derive(Debug, Deserialize)]
struct Document {
    elements: Vec<Element>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ElementKind {
    Node,
    Way,
    Relation,
}

#[derive(Debug, Deserialize)]
pub struct Element {
    #[serde(rename = "type")]
    pub kind: ElementKind,
    pub id: u64,
    #[serde(default)]
    pub tags: HashMap<String, String>,
    /// Overpass writes `null` for points it has no position for.
    #[serde(default)]
    pub geometry: Vec<Option<LatLon>>,
    #[serde(default)]
    pub members: Vec<Member>,
}

#[derive(Debug, Deserialize)]
pub struct Member {
    #[serde(rename = "type")]
    pub kind: ElementKind,
    /// The id of the element that is the member.
    #[serde(default, rename = "ref")]
    pub id: u64,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub geometry: Vec<Option<LatLon>>,
}

#[derive(Clone, Copy, Debug, Deserialize)]
pub struct LatLon {
    pub lat: f64,
    pub lon: f64,
}

impl Element {
    pub fn tag(&self, key: &str) -> Option<&str> {
        self.tags.get(key).map(String::as_str)
    }
}

pub fn parse(text: &str) -> Result<Vec<Element>, serde_json::Error> {
    serde_json::from_str::<Document>(text).map(|document| document.elements)
}

/// Joins the files, keeping the first occurrence of every element.
pub fn merge(files: Vec<Vec<Element>>) -> Vec<Element> {
    let mut seen = HashSet::new();
    files
        .into_iter()
        .flatten()
        .filter(|element| seen.insert((element.kind, element.id)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_elements_are_merged_by_type_and_id() {
        let first = parse(r#"{"elements":[{"type":"way","id":1}]}"#).unwrap();
        let second = parse(r#"{"elements":[{"type":"way","id":1},{"type":"relation","id":1}]}"#);

        assert_eq!(merge(vec![first, second.unwrap()]).len(), 2);
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(parse("{").is_err());
        assert!(parse(r#"{"elements":[{"type":"way"}]}"#).is_err());
    }
}

#[cfg(test)]
pub mod tests_support {
    use super::*;

    /// A way with the given tags and `(lat, lon)` points.
    pub fn way(tags: &[(&str, &str)], points: &[(f64, f64)]) -> Element {
        Element {
            kind: ElementKind::Way,
            id: 1,
            tags: owned(tags),
            geometry: geometry(points),
            members: Vec::new(),
        }
    }

    /// A relation whose members are ways, each with a role and `(lat, lon)` points.
    pub fn relation(tags: &[(&str, &str)], members: &[(&str, &[(f64, f64)])]) -> Element {
        Element {
            kind: ElementKind::Relation,
            id: 1,
            tags: owned(tags),
            geometry: Vec::new(),
            members: members
                .iter()
                .map(|&(role, points)| Member {
                    kind: ElementKind::Way,
                    id: 0,
                    role: role.to_owned(),
                    geometry: geometry(points),
                })
                .collect(),
        }
    }

    fn owned(tags: &[(&str, &str)]) -> HashMap<String, String> {
        tags.iter()
            .map(|&(key, value)| (key.to_owned(), value.to_owned()))
            .collect()
    }

    fn geometry(points: &[(f64, f64)]) -> Vec<Option<LatLon>> {
        points
            .iter()
            .map(|&(lat, lon)| Some(LatLon { lat, lon }))
            .collect()
    }
}

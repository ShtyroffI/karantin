//! Reading of tag values.

/// A finite, positive length such as "12", "12.5" or "12 m".
pub fn metres(value: &str) -> Option<f32> {
    let value = value.trim();
    let number = value.strip_suffix('m').unwrap_or(value).trim_end();
    positive(number)
}

pub fn positive(value: &str) -> Option<f32> {
    value
        .trim()
        .parse()
        .ok()
        .filter(|n: &f32| n.is_finite() && *n > 0.0)
}

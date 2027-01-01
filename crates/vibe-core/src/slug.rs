//! The id of a title: two titles with the same id name the same thing.

/// The letters and digits of `title` in lower case, its words joined by `-`.
pub fn slug(title: &str) -> String {
    title
        .split(|c: char| !c.is_alphanumeric())
        .filter(|part| !part.is_empty())
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}

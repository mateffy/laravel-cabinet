use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use crate::{Error, Result};

/// The longest folder path, in bytes. It fits an index on every database.
pub(crate) const MAX_PATH: usize = 512;
/// The longest name of a folder or an entry, in bytes.
pub(crate) const MAX_NAME: usize = 255;

/// The path of a folder, such as `contacts/42/images`. The root is the empty path.
///
/// A path has no leading or trailing slash, and no empty, `.`, or `..` segments. Segments have no
/// control characters or backslashes. Paths compare by bytes, so `Images` and `images` differ.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct FolderPath(String);

impl FolderPath {
    /// The root folder.
    pub fn root() -> Self {
        Self(String::new())
    }

    /// Parses a path. Leading and trailing slashes are removed; anything else that isn't
    /// allowed is an error.
    pub fn parse(path: &str) -> Result<Self> {
        let trimmed = path.trim_matches('/');
        if trimmed.is_empty() {
            return Ok(Self::root());
        }
        if trimmed.len() > MAX_PATH {
            return Err(Error::invalid_path(path, "it is longer than 512 bytes"));
        }
        for segment in trimmed.split('/') {
            if let Some(reason) = segment_problem(segment) {
                return Err(Error::invalid_path(path, reason));
            }
        }
        Ok(Self(trimmed.to_owned()))
    }

    /// The path of the folder `segment` inside this one. `segment` is one name; slashes and
    /// characters that aren't allowed become `_`, so this never fails for a valid parent.
    #[must_use]
    pub fn child(&self, segment: impl fmt::Display) -> Self {
        let segment = sanitize(&segment.to_string());
        if self.0.is_empty() {
            Self(segment)
        } else {
            Self(format!("{}/{segment}", self.0))
        }
    }

    /// The path of `relative` inside this folder. `relative` may have several segments.
    pub fn join(&self, relative: &str) -> Result<Self> {
        let relative = Self::parse(relative)?;
        if relative.is_root() {
            return Ok(self.clone());
        }
        if self.is_root() {
            return Ok(relative);
        }
        Self::parse(&format!("{}/{}", self.0, relative.0))
    }

    /// The folder that holds this one. The root has none.
    pub fn parent(&self) -> Option<Self> {
        if self.is_root() {
            return None;
        }
        Some(match self.0.rsplit_once('/') {
            Some((parent, _)) => Self(parent.to_owned()),
            None => Self::root(),
        })
    }

    /// The last segment, or `""` for the root.
    pub fn name(&self) -> &str {
        self.0.rsplit('/').next().unwrap_or("")
    }

    /// Whether this is the root.
    pub fn is_root(&self) -> bool {
        self.0.is_empty()
    }

    /// The path as text, without leading or trailing slashes.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// The segments, from the top.
    pub fn segments(&self) -> impl Iterator<Item = &str> {
        self.0.split('/').filter(|segment| !segment.is_empty())
    }

    /// Whether a segment starts with `@`. Such segments are reserved for feeds: users and code
    /// can't make folders or add entries there.
    pub fn is_reserved(&self) -> bool {
        self.segments().any(|segment| segment.starts_with('@'))
    }

    /// The path, or an error when it is [reserved](Self::is_reserved).
    pub(crate) fn writable(&self) -> Result<&Self> {
        if self.is_reserved() {
            return Err(Error::invalid_path(self.as_str(), RESERVED));
        }
        Ok(self)
    }

    /// Whether this folder is `ancestor` or lies inside it.
    pub fn is_within(&self, ancestor: &Self) -> bool {
        ancestor.is_root() || self == ancestor || self.0.starts_with(&format!("{}/", ancestor.0))
    }

    /// This folder and every folder above it, up to the root, which is left out.
    pub fn ancestors(&self) -> Vec<Self> {
        let mut paths = Vec::new();
        let mut current = Some(self.clone());
        while let Some(path) = current {
            if path.is_root() {
                break;
            }
            current = path.parent();
            paths.push(path);
        }
        paths
    }

    /// This path with `from` at its start replaced by `to`. `self` must be within `from`.
    pub(crate) fn rebase(&self, from: &Self, to: &Self) -> Result<Self> {
        if self == from {
            return Ok(to.clone());
        }
        let rest = if from.is_root() {
            self.0.as_str()
        } else {
            &self.0[from.0.len() + 1..]
        };
        to.join(rest)
    }
}

/// Why a path with a segment that starts with `@` can't take new folders or entries.
pub(crate) const RESERVED: &str = "a segment that starts with `@` is reserved";

/// Why `segment` can't be a folder or entry name, if it can't.
pub(crate) fn segment_problem(segment: &str) -> Option<&'static str> {
    if segment.is_empty() {
        Some("it has an empty segment")
    } else if segment == "." || segment == ".." {
        Some("it has a `.` or `..` segment")
    } else if segment.len() > MAX_NAME {
        Some("a segment is longer than 255 bytes")
    } else if segment.chars().any(|c| c.is_control() || c == '\\') {
        Some("it has a control character or a backslash")
    } else if segment.trim() != segment {
        Some("a segment starts or ends with a space")
    } else {
        None
    }
}

/// Checks the name of a folder or an entry: one segment, without slashes.
pub(crate) fn check_name(name: &str) -> Result<String> {
    let name = name.trim();
    if name.contains('/') {
        return Err(Error::invalid_path(name, "a name can't contain `/`"));
    }
    if let Some(reason) = segment_problem(name) {
        return Err(Error::invalid_path(name, reason));
    }
    Ok(name.to_owned())
}

/// Checks the name of a new folder: a name, and not reserved.
pub(crate) fn check_folder_name(name: &str) -> Result<String> {
    let name = check_name(name)?;
    if name.starts_with('@') {
        return Err(Error::invalid_path(name, RESERVED));
    }
    Ok(name)
}

fn sanitize(segment: &str) -> String {
    let cleaned: String = segment
        .trim()
        .chars()
        .map(|c| {
            if c == '/' || c == '\\' || c.is_control() {
                '_'
            } else {
                c
            }
        })
        .collect();
    match cleaned.as_str() {
        "" => "_".to_owned(),
        "." | ".." => cleaned.replace('.', "_"),
        _ if cleaned.len() > MAX_NAME => {
            let mut end = MAX_NAME;
            while !cleaned.is_char_boundary(end) {
                end -= 1;
            }
            cleaned[..end].to_owned()
        }
        _ => cleaned,
    }
}

impl fmt::Display for FolderPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for FolderPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FolderPath({:?})", self.0)
    }
}

impl AsRef<str> for FolderPath {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Serialize for FolderPath {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for FolderPath {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(serde::de::Error::custom)
    }
}

impl std::str::FromStr for FolderPath {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        Self::parse(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_normalizes() {
        assert_eq!(FolderPath::parse("/contacts/42/").unwrap().as_str(), "contacts/42");
        assert!(FolderPath::parse("").unwrap().is_root());
        assert!(FolderPath::parse("a//b").is_err());
        assert!(FolderPath::parse("a/../b").is_err());
        assert!(FolderPath::parse("a/\u{0}b").is_err());
        assert!(FolderPath::parse("a\\b").is_err());
        assert!(FolderPath::parse(&"x".repeat(600)).is_err());
    }

    #[test]
    fn children_never_fail() {
        let root = FolderPath::root();
        assert_eq!(root.child("a/b").as_str(), "a_b");
        assert_eq!(root.child("..").as_str(), "__");
        assert_eq!(root.child("").as_str(), "_");
        assert_eq!(root.child(42).child("images").as_str(), "42/images");
    }

    #[test]
    fn walks_up() {
        let path = FolderPath::parse("a/b/c").unwrap();
        assert_eq!(path.parent().unwrap().as_str(), "a/b");
        assert_eq!(path.name(), "c");
        let ancestors: Vec<_> = path.ancestors().iter().map(|p| p.as_str().to_owned()).collect();
        assert_eq!(ancestors, ["a/b/c", "a/b", "a"]);
        assert!(path.is_within(&FolderPath::parse("a").unwrap()));
        assert!(
            !FolderPath::parse("ab")
                .unwrap()
                .is_within(&FolderPath::parse("a").unwrap())
        );
    }

    #[test]
    fn rebases() {
        let path = FolderPath::parse("a/b/c").unwrap();
        let moved = path
            .rebase(&FolderPath::parse("a/b").unwrap(), &FolderPath::parse("x").unwrap())
            .unwrap();
        assert_eq!(moved.as_str(), "x/c");
        assert_eq!(
            path.rebase(&FolderPath::root(), &FolderPath::parse("x").unwrap())
                .unwrap()
                .as_str(),
            "x/a/b/c"
        );
        assert_eq!(
            path.rebase(&path, &FolderPath::parse("x").unwrap()).unwrap().as_str(),
            "x"
        );
    }

    #[test]
    fn joins_and_walks_to_the_root() {
        let path = FolderPath::parse("a/b").unwrap();
        assert_eq!(path.join("").unwrap(), path);
        assert_eq!(FolderPath::root().join("a/b").unwrap().as_str(), "a/b");
        assert_eq!(path.join("c/d").unwrap().as_str(), "a/b/c/d");
        assert!(FolderPath::root().parent().is_none());
    }

    #[test]
    fn a_long_name_is_cut_at_a_character_boundary() {
        let name = format!("{}é", "a".repeat(MAX_NAME - 1));
        assert_eq!(sanitize(&name), "a".repeat(MAX_NAME - 1));
    }

    #[test]
    fn a_path_round_trips_through_text_and_json() {
        let path = FolderPath::parse("contacts/42").unwrap();
        assert_eq!(path.to_string(), "contacts/42");
        assert_eq!(format!("{path:?}"), "FolderPath(\"contacts/42\")");
        assert_eq!(path.as_ref(), "contacts/42");
        assert_eq!(serde_json::to_string(&path).unwrap(), "\"contacts/42\"");
        assert_eq!(serde_json::from_str::<FolderPath>("\"contacts/42\"").unwrap(), path);
        assert!(serde_json::from_str::<FolderPath>("\"a//b\"").is_err());
        assert_eq!("contacts/42".parse::<FolderPath>().unwrap(), path);
        assert!("a//b".parse::<FolderPath>().is_err());
    }
}

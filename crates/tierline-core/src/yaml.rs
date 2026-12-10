//! YAML as `PyYAML`'s `safe_load` reads it (YAML 1.1 booleans, `<<` merge keys), and small readers over it: another
//! shape than the asked one reads as empty.

use std::collections::HashMap;

use yaml_rust2::parser::{MarkedEventReceiver, Parser, Tag};
use yaml_rust2::scanner::{Marker, TScalarStyle};
use yaml_rust2::yaml::Hash;
use yaml_rust2::{Event, Yaml};

/// A plain scalar that YAML 1.1 reads as a boolean.
fn boolean(text: &str) -> Option<bool> {
    match text {
        "yes" | "Yes" | "YES" | "true" | "True" | "TRUE" | "on" | "On" | "ON" => Some(true),
        "no" | "No" | "NO" | "false" | "False" | "FALSE" | "off" | "Off" | "OFF" => Some(false),
        _ => None,
    }
}

/// A mapping being read.
#[derive(Default)]
struct Mapping {
    own: Vec<(Yaml, Yaml)>,
    merged: Vec<Hash>,
    /// The key whose value comes next, and whether it is a plain `<<`.
    key: Option<(Yaml, bool)>,
}

impl Mapping {
    /// The keys written here win over merged ones; of merged ones the first wins.
    fn finish(self) -> Yaml {
        let mut out = Hash::new();
        for (key, value) in self.merged.into_iter().flatten() {
            if !out.contains_key(&key) {
                out.insert(key, value);
            }
        }
        for (key, value) in self.own {
            out.insert(key, value);
        }
        Yaml::Hash(out)
    }
}

enum Frame {
    List(Vec<Yaml>),
    Map(Mapping),
}

#[derive(Default)]
struct Loader {
    /// The open collections with their anchor ids.
    stack: Vec<(Frame, usize)>,
    anchors: HashMap<usize, Yaml>,
    document: Option<Yaml>,
}

impl Loader {
    fn expects_key(&self) -> bool {
        matches!(self.stack.last(), Some((Frame::Map(map), _)) if map.key.is_none())
    }

    fn add(&mut self, node: Yaml, anchor: usize, merge_key: bool) {
        if anchor != 0 {
            self.anchors.insert(anchor, node.clone());
        }
        match self.stack.last_mut() {
            None => self.document = Some(node),
            Some((Frame::List(list), _)) => list.push(node),
            Some((Frame::Map(map), _)) => match map.key.take() {
                None => map.key = Some((node, merge_key)),
                Some((key, false)) => map.own.push((key, node)),
                Some((key, true)) => match node {
                    Yaml::Hash(hash) => map.merged.push(hash),
                    Yaml::Array(list) => map
                        .merged
                        .extend(list.into_iter().filter_map(Yaml::into_hash)),
                    other => map.own.push((key, other)),
                },
            },
        }
    }

    fn scalar(&self, value: String, style: TScalarStyle, tag: Option<&Tag>) -> Yaml {
        if style != TScalarStyle::Plain || tag.is_some_and(|tag| tag.suffix == "str") {
            return Yaml::String(value);
        }
        // keys keep their text, so that `on:` stays `on`
        match boolean(&value) {
            Some(found) if !self.expects_key() => Yaml::Boolean(found),
            Some(_) => Yaml::String(value),
            None => Yaml::from_str(&value),
        }
    }
}

impl MarkedEventReceiver for Loader {
    fn on_event(&mut self, ev: Event, _mark: Marker) {
        match ev {
            Event::Scalar(value, style, anchor, tag) => {
                let merge_key = style == TScalarStyle::Plain && value == "<<";
                let node = self.scalar(value, style, tag.as_ref());
                self.add(node, anchor, merge_key);
            }
            Event::Alias(anchor) => {
                let node = self.anchors.get(&anchor).cloned().unwrap_or(Yaml::Null);
                self.add(node, 0, false);
            }
            Event::SequenceStart(anchor, _) => {
                self.stack.push((Frame::List(Vec::new()), anchor));
            }
            Event::MappingStart(anchor, _) => {
                self.stack.push((Frame::Map(Mapping::default()), anchor));
            }
            Event::SequenceEnd | Event::MappingEnd => {
                if let Some((frame, anchor)) = self.stack.pop() {
                    let node = match frame {
                        Frame::List(list) => Yaml::Array(list),
                        Frame::Map(map) => map.finish(),
                    };
                    self.add(node, anchor, false);
                }
            }
            _ => {}
        }
    }
}

/// The first document of a YAML text, `None` when it does not parse.
pub(crate) fn parse(text: &str) -> Option<Yaml> {
    let mut loader = Loader::default();
    Parser::new_from_str(text).load(&mut loader, false).ok()?;
    Some(loader.document.unwrap_or(Yaml::Null))
}

/// The value of `key` in a mapping.
pub(crate) fn get<'a>(value: &'a Yaml, key: &str) -> Option<&'a Yaml> {
    value.as_hash()?.get(&Yaml::String(key.to_owned()))
}

/// The items of a list, none for anything else.
pub(crate) fn items(value: Option<&Yaml>) -> &[Yaml] {
    value.and_then(Yaml::as_vec).map_or(&[], Vec::as_slice)
}

/// A scalar as text, empty for anything else.
pub(crate) fn text(value: Option<&Yaml>) -> String {
    match value {
        Some(Yaml::String(s) | Yaml::Real(s)) => s.clone(),
        Some(Yaml::Integer(n)) => n.to_string(),
        Some(Yaml::Boolean(b)) => b.to_string(),
        _ => String::new(),
    }
}

/// Whether a value counts as set: not null, not false, not empty.
pub(crate) fn truthy(value: Option<&Yaml>) -> bool {
    match value {
        Some(Yaml::Boolean(b)) => *b,
        Some(Yaml::Null) | None => false,
        Some(Yaml::Integer(n)) => *n != 0,
        Some(Yaml::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_yaml_1_1_booleans_are_booleans_as_values_only() {
        let data = parse("on: [push]\na: no\nb: 'no'\nc: On\n").unwrap();
        assert!(get(&data, "on").is_some());
        assert!(!truthy(get(&data, "a")));
        assert!(truthy(get(&data, "b")));
        assert_eq!(get(&data, "c"), Some(&Yaml::Boolean(true)));
    }

    #[test]
    fn merge_keys_are_expanded_and_own_keys_win() {
        let data = parse(
            "x: &x {a: 1, b: 1}\ny: &y {b: 2, c: 2}\nz:\n  c: 3\n  <<: [*x, *y]\nq: {'<<': *x}\n",
        )
        .unwrap();
        let z = get(&data, "z").unwrap();
        let read = |key| text(get(z, key));
        assert_eq!([read("a"), read("b"), read("c")], ["1", "1", "3"]);
        assert!(get(get(&data, "q").unwrap(), "<<").is_some());
    }
}

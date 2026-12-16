// kitbash is Copyright (C) 2026 by Eugene Flanagin. Licensed under the MIT License.
//! Minimal parser for Valve's text KeyValues format (libraryfolders.vdf, *.acf).

use std::collections::BTreeMap;

#[derive(Debug, Clone)]
pub enum Value {
    Str(String),
    Obj(BTreeMap<String, Value>),
}

impl Value {
    pub fn get(&self, key: &str) -> Option<&Value> {
        match self {
            Value::Obj(m) => m
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(key))
                .map(|(_, v)| v),
            Value::Str(_) => None,
        }
    }
    pub fn str(&self, key: &str) -> Option<&str> {
        match self.get(key)? {
            Value::Str(s) => Some(s),
            Value::Obj(_) => None,
        }
    }
    pub fn entries(&self) -> impl Iterator<Item = (&String, &Value)> {
        let m = match self {
            Value::Obj(m) => Some(m),
            Value::Str(_) => None,
        };
        m.into_iter().flat_map(|m| m.iter())
    }
}

fn tokens(src: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' => {
                let mut s = String::new();
                while let Some(c) = chars.next() {
                    match c {
                        '\\' => match chars.next() {
                            Some('n') => s.push('\n'),
                            Some('t') => s.push('\t'),
                            Some(o) => s.push(o),
                            None => {}
                        },
                        '"' => break,
                        o => s.push(o),
                    }
                }
                out.push(s);
            }
            '{' | '}' => out.push(c.to_string() + "\u{0}"),
            '/' if chars.peek() == Some(&'/') => {
                for c in chars.by_ref() {
                    if c == '\n' {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

/// Parse a document into an object of its top-level keys.
pub fn parse(src: &str) -> Value {
    let toks = tokens(src);
    let mut i = 0;
    Value::Obj(parse_obj(&toks, &mut i))
}

fn parse_obj(t: &[String], i: &mut usize) -> BTreeMap<String, Value> {
    let mut m = BTreeMap::new();
    while *i < t.len() {
        if t[*i] == "}\u{0}" {
            *i += 1;
            break;
        }
        let key = t[*i].clone();
        *i += 1;
        if *i >= t.len() {
            break;
        }
        if t[*i] == "{\u{0}" {
            *i += 1;
            m.insert(key, Value::Obj(parse_obj(t, i)));
        } else {
            m.insert(key, Value::Str(t[*i].clone()));
            *i += 1;
        }
    }
    m
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_libraryfolders() {
        let v = super::parse(
            "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"/a/b\"\n\t\t\"apps\" { \"10\" \"1\" }\n\t}\n}\n",
        );
        let lf = v.get("libraryfolders").unwrap();
        assert_eq!(lf.get("0").unwrap().str("path"), Some("/a/b"));
    }
}

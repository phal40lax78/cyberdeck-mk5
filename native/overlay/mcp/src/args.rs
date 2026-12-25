//! A tool call's arguments, checked. Each refusal is a sentence naming the
//! argument, which the call answers as an `isError` result:
//! a client's model reads it and corrects the call. A null argument is
//! the same as an absent one.

use serde_json::{Map, Value};

pub struct Args<'a> {
    map: Option<&'a Map<String, Value>>,
}

impl<'a> Args<'a> {
    /// The arguments of a call: an object (or none) whose every key is one
    /// of `allowed`.
    pub fn new(raw: Option<&'a Value>, allowed: &[&str]) -> Result<Args<'a>, String> {
        let map = match raw {
            None | Some(Value::Null) => None,
            Some(Value::Object(m)) => Some(m),
            Some(_) => return Err("arguments must be an object".into()),
        };
        if let Some(m) = map
            && let Some(k) = m.keys().find(|k| !allowed.contains(&k.as_str()))
        {
            let takes = if allowed.is_empty() {
                "no arguments".to_string()
            } else {
                allowed.join(", ")
            };
            return Err(format!("unknown argument \"{k}\": this tool takes {takes}"));
        }
        Ok(Args { map })
    }

    fn get(&self, name: &str) -> Option<&'a Value> {
        self.map?.get(name).filter(|v| !v.is_null())
    }

    /// A string of 1 to `max` characters after trimming; it must be given.
    pub fn required_text(&self, name: &str, max: usize) -> Result<String, String> {
        let Some(v) = self.get(name) else {
            return Err(format!("{name} is required"));
        };
        let Some(s) = v.as_str() else {
            return Err(format!("{name} must be a string"));
        };
        let s = s.trim();
        if s.is_empty() || s.chars().count() > max {
            return Err(format!("{name} must be 1 to {max} characters"));
        }
        Ok(s.to_string())
    }

    /// One of `words`, exactly, or none.
    pub fn one_of(&self, name: &str, words: &[&str]) -> Result<Option<String>, String> {
        let Some(v) = self.get(name) else {
            return Ok(None);
        };
        match v.as_str() {
            Some(s) if words.contains(&s) => Ok(Some(s.to_string())),
            _ => Err(format!("{name} must be one of {}", words.join(", "))),
        }
    }

    /// An integer of `min` to `max`, else `default`.
    pub fn int(&self, name: &str, default: i64, min: i64, max: i64) -> Result<i64, String> {
        let Some(v) = self.get(name) else {
            return Ok(default);
        };
        match v.as_i64() {
            Some(n) if (min..=max).contains(&n) => Ok(n),
            _ => Err(format!("{name} must be an integer from {min} to {max}")),
        }
    }

    pub fn flag(&self, name: &str, default: bool) -> Result<bool, String> {
        match self.get(name) {
            None => Ok(default),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("{name} must be true or false")),
        }
    }
}

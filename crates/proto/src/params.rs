use std::borrow::Cow;

use smallvec::SmallVec;

type ParamPairs<'a> = SmallVec<[(&'a str, Cow<'a, str>); 16]>;

#[derive(Debug, Clone, PartialEq)]
pub enum Val {
    Raw(String),
    Json(serde_json::Value),
}

impl Val {
    #[must_use]
    pub fn render(&self) -> String {
        self.render_cow().into_owned()
    }

    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::Raw(s) => Some(s),
            Self::Json(_) => None,
        }
    }

    fn render_cow(&self) -> Cow<'_, str> {
        match self {
            Self::Raw(s) => Cow::Borrowed(s.as_str()),
            Self::Json(v) => Cow::Owned(v.to_string()),
        }
    }
}

impl From<&str> for Val {
    fn from(v: &str) -> Self {
        Self::Raw(v.to_owned())
    }
}
impl From<&String> for Val {
    fn from(v: &String) -> Self {
        Self::Raw(v.clone())
    }
}
impl From<String> for Val {
    fn from(v: String) -> Self {
        Self::Raw(v)
    }
}
impl From<bool> for Val {
    fn from(v: bool) -> Self {
        Self::Raw(v.to_string())
    }
}
impl From<serde_json::Value> for Val {
    fn from(v: serde_json::Value) -> Self {
        Self::Json(v)
    }
}

macro_rules! val_from_int {
    ($($t:ty),*) => {$(
        impl From<$t> for Val {
            fn from(v: $t) -> Self { Self::Raw(v.to_string()) }
        }
    )*};
}
val_from_int!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize);

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Params {
    entries: Vec<(String, Val)>,
}

impl Params {
    #[must_use]
    pub const fn new() -> Self {
        Self { entries: Vec::new() }
    }

    pub fn set(&mut self, key: impl Into<String>, val: impl Into<Val>) -> &mut Self {
        let key = key.into();
        let val = val.into();
        match self.entries.iter_mut().find(|(k, _)| *k == key) {
            Some(slot) => slot.1 = val,
            None => self.entries.push((key, val)),
        }
        self
    }

    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Val> {
        self.entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    #[must_use]
    pub fn get_str(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Val::as_str)
    }

    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.get(key).is_some()
    }

    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Val)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }

    #[must_use]
    pub fn sorted_kv(&self) -> String {
        let mut chunks: SmallVec<[String; 16]> = self
            .entries
            .iter()
            .map(|(k, v)| {
                let value = v.render_cow();
                let mut s = String::with_capacity(k.len() + 1 + value.len());
                s.push_str(k);
                s.push('=');
                s.push_str(&value);
                s
            })
            .collect();
        chunks.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let mut out = String::with_capacity(chunks.iter().map(String::len).sum());
        for chunk in &chunks {
            out.push_str(chunk);
        }
        out
    }

    #[must_use]
    pub fn sorted_kv_by_key(&self) -> String {
        let mut pairs: ParamPairs<'_> = self.entries.iter().map(|(k, v)| (k.as_str(), v.render_cow())).collect();
        pairs.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
        let mut out = String::with_capacity(pairs.iter().map(|(k, v)| k.len() + 1 + v.len()).sum());
        for (key, value) in &pairs {
            out.push_str(key);
            out.push('=');
            out.push_str(value);
        }
        out
    }

    #[must_use]
    pub fn sorted_values(&self) -> String {
        let mut values: SmallVec<[Cow<'_, str>; 16]> = self.entries.iter().map(|(_, v)| v.render_cow()).collect();
        values.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
        let mut out = String::with_capacity(values.iter().map(|v| v.len()).sum());
        for value in &values {
            out.push_str(value);
        }
        out
    }

    #[must_use]
    pub fn to_pairs(&self) -> Vec<(String, String)> {
        self.entries.iter().map(|(k, v)| (k.clone(), v.render())).collect()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::float_cmp)]

    use super::*;

    #[test]
    fn renders_scalars_like_js_template() {
        let mut p = Params::new();
        p.set("a", "x").set("n", 12_i64).set("f", false);
        assert_eq!(p.get("a").unwrap().render(), "x");
        assert_eq!(p.get("n").unwrap().render(), "12");
        assert_eq!(p.get("f").unwrap().render(), "false");
    }

    #[test]
    fn renders_objects_as_compact_json() {
        let mut p = Params::new();
        p.set("o", serde_json::json!({"k": 1, "s": "v"}));
        assert_eq!(p.get("o").unwrap().render(), r#"{"k":1,"s":"v"}"#);
    }

    #[test]
    fn set_overwrites_in_place() {
        let mut p = Params::new();
        p.set("a", "1").set("b", "2").set("a", "3");
        assert_eq!(p.len(), 2);
        assert_eq!(p.sorted_kv(), "a=3b=2");
    }

    #[test]
    fn sorts_whole_kv_string_not_key() {
        let mut p = Params::new();
        p.set("bb", "1").set("b", "2");
        assert_eq!(p.sorted_kv(), "b=2bb=1");
    }

    #[test]
    fn android_sorts_keys_before_joining_while_web_does_not() {
        let mut p = Params::new();
        p.set("hash", "1").set("hash2", "2");
        assert_eq!(p.sorted_kv(), "hash2=2hash=1");
        assert_eq!(p.sorted_kv_by_key(), "hash=1hash2=2");
        let mut q = Params::new();
        q.set("mid", "m").set("appid", "a").set("plat", "p");
        assert_eq!(q.sorted_kv(), q.sorted_kv_by_key());
    }

    #[test]
    fn the_two_sort_rules_really_differ_for_prefix_keys() {
        let mut p = Params::new();
        p.set("hash", "1").set("hash2", "2");
        assert_ne!(p.sorted_kv(), p.sorted_kv_by_key());
        let mut q = Params::new();
        q.set("hash", "1").set("hashx", "2");
        assert_eq!(q.sorted_kv(), q.sorted_kv_by_key());
    }

    #[test]
    fn sorts_values_for_register_signature() {
        let mut p = Params::new();
        p.set("z", "bbb").set("a", "aaa").set("m", "ccc");
        assert_eq!(p.sorted_values(), "aaabbbccc");
    }
}

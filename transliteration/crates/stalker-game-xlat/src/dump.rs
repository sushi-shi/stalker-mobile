//! Candidate-side serialiser matching `OracleDump.java` byte for byte.
//!
//! Floats are emitted as raw IEEE bits, never as a decimal expansion: Java and
//! Rust format floats differently, and a formatting difference would masquerade
//! as a value difference.

use std::fmt::Write as _;

/// Accumulates `Class.field=value` lines, sorted by key like the Java side.
#[derive(Debug, Default)]
pub struct Dump {
    lines: Vec<(String, String)>,
}

impl Dump {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn raw(&mut self, key: &str, encoded: String) {
        self.lines.push((key.to_string(), encoded));
    }

    pub fn int(&mut self, key: &str, value: i32) {
        self.raw(key, value.to_string());
    }

    pub fn bytes(&mut self, key: &str, value: Option<&[i8]>) {
        self.raw(key, encode_slice(value, |v: &i8| v.to_string()));
    }

    pub fn shorts(&mut self, key: &str, value: Option<&[i16]>) {
        self.raw(key, encode_slice(value, |v: &i16| v.to_string()));
    }

    /// Renders sorted by key, matching Java's `Arrays.sort(fields, byName)`.
    pub fn render(mut self, header: &str) -> String {
        self.lines.sort_by(|left, right| left.0.cmp(&right.0));
        let mut out = String::new();
        let _ = writeln!(out, "{header}");
        for (key, value) in &self.lines {
            let _ = writeln!(out, "{key}={value}");
        }
        out
    }
}

fn encode_slice<T>(value: Option<&[T]>, encode: impl Fn(&T) -> String) -> String {
    match value {
        None => "null".to_string(),
        Some(items) => {
            let mut out = String::new();
            let _ = write!(out, "{}:", items.len());
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&encode(item));
            }
            out
        }
    }
}

//! OP.GG responde con un texto compacto en vez de JSON:
//!
//! ```text
//! class Mid: champion,play
//!
//! Respuesta(Data([Mid("Ahri",370067)]))
//! ```
//! Cada cabecera nombra los campos de una clase y el valor va por posición.
use serde_json::{Map, Value};
use std::collections::HashMap;

pub fn parse(text: &str) -> Option<Value> {
    let mut classes = HashMap::new();
    let mut rest = text.trim_start();
    while let Some(line) = rest.strip_prefix("class ") {
        let (head, tail) = line.split_once('\n')?;
        let (name, fields) = head.split_once(':')?;
        classes.insert(name.trim(), fields.split(',').map(str::trim).filter(|f| !f.is_empty()).collect::<Vec<_>>());
        rest = tail.trim_start();
    }
    let mut p = Parser { s: rest, classes, depth: 0 };
    let v = p.value()?;
    p.skip();
    p.s.is_empty().then_some(v)
}

struct Parser<'a> {
    s: &'a str,
    classes: HashMap<&'a str, Vec<&'a str>>,
    depth: u8,
}

impl<'a> Parser<'a> {
    fn skip(&mut self) {
        self.s = self.s.trim_start();
    }
    fn eat(&mut self, c: char) -> bool {
        self.skip();
        let found = self.s.strip_prefix(c);
        self.s = found.unwrap_or(self.s);
        found.is_some()
    }

    fn list(&mut self, end: char) -> Option<Vec<Value>> {
        let mut out = vec![];
        // Límite de anidado: un texto malicioso no debe agotar la pila.
        self.depth += 1;
        if self.depth > 32 {
            return None;
        }
        while !self.eat(end) {
            if !out.is_empty() && !self.eat(',') {
                return None;
            }
            out.push(self.value()?);
        }
        self.depth -= 1;
        Some(out)
    }

    fn value(&mut self) -> Option<Value> {
        self.skip();
        if self.eat('[') {
            return self.list(']').map(Value::Array);
        }
        if self.s.starts_with('"') {
            // Las cadenas usan los mismos escapes que JSON.
            let mut stream = serde_json::Deserializer::from_str(self.s).into_iter::<Value>();
            let v = stream.next()?.ok()?;
            self.s = &self.s[stream.byte_offset()..];
            return Some(v);
        }
        let end = self.s.find(|c: char| !(c.is_alphanumeric() || "_.+-".contains(c))).unwrap_or(self.s.len());
        let (word, rest) = self.s.split_at(end);
        self.s = rest;
        if self.s.starts_with('(') {
            self.eat('(');
            let values = self.list(')')?;
            let fields = self.classes.get(word)?;
            if fields.len() != values.len() {
                return None;
            }
            return Some(Value::Object(fields.iter().map(|f| f.to_string()).zip(values).collect::<Map<_, _>>()));
        }
        match word {
            "None" | "null" => Some(Value::Null),
            "True" | "true" => Some(true.into()),
            "False" | "false" => Some(false.into()),
            n => serde_json::from_str::<serde_json::Number>(n).ok().map(Value::Number),
        }
    }
}

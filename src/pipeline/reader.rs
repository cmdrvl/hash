use cmdrvl_core::exact_decimal::ExactDecimal;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, value::RawValue};
use std::fmt;
use std::io::{self, BufRead};

use crate::refusal::RefusalEnvelope;

const MAX_JSON_DEPTH: usize = 126;

#[derive(Debug, Clone)]
pub struct ParsedLine {
    pub line_number: usize,
    pub raw_record: RawRecord,
}

#[derive(Debug, Clone)]
pub struct RawRecord {
    entries: Vec<(String, RawJson)>,
}

#[derive(Debug, Clone)]
enum RawJson {
    Object(Vec<(String, RawJson)>),
    Array(Vec<RawJson>),
    Scalar(Box<RawValue>),
}

#[derive(Debug)]
struct RawParseError(String);

impl fmt::Display for RawParseError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for RawParseError {}

struct RawObject(Vec<(String, Box<RawValue>)>);

impl<'de> Deserialize<'de> for RawObject {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RawObjectVisitor;

        impl<'de> Visitor<'de> for RawObjectVisitor {
            type Value = RawObject;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object with raw values")
            }

            fn visit_map<A>(self, mut access: A) -> Result<Self::Value, A::Error>
            where
                A: MapAccess<'de>,
            {
                let mut entries = Vec::new();
                while let Some(key) = access.next_key::<String>()? {
                    entries.push((key, access.next_value::<Box<RawValue>>()?));
                }
                Ok(RawObject(entries))
            }
        }

        deserializer.deserialize_map(RawObjectVisitor)
    }
}

struct RawArray(Vec<Box<RawValue>>);

impl<'de> Deserialize<'de> for RawArray {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct RawArrayVisitor;

        impl<'de> Visitor<'de> for RawArrayVisitor {
            type Value = RawArray;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON array with raw values")
            }

            fn visit_seq<A>(self, mut access: A) -> Result<Self::Value, A::Error>
            where
                A: SeqAccess<'de>,
            {
                let mut values = Vec::new();
                while let Some(value) = access.next_element::<Box<RawValue>>()? {
                    values.push(value);
                }
                Ok(RawArray(values))
            }
        }

        deserializer.deserialize_seq(RawArrayVisitor)
    }
}

impl RawJson {
    fn from_raw(raw: Box<RawValue>, depth: usize) -> Result<Self, RawParseError> {
        let first = raw.get().trim_start().as_bytes().first().copied();
        match first {
            Some(b'{') => {
                if depth > MAX_JSON_DEPTH {
                    return Err(RawParseError(
                        "JSON nesting depth exceeds the supported limit".to_owned(),
                    ));
                }
                let RawObject(entries) = serde_json::from_str(raw.get())
                    .map_err(|error| RawParseError(error.to_string()))?;
                let entries = entries
                    .into_iter()
                    .map(|(key, value)| Ok((key, Self::from_raw(value, depth + 1)?)))
                    .collect::<Result<_, RawParseError>>()?;
                Ok(Self::Object(last_wins(entries)))
            }
            Some(b'[') => {
                if depth > MAX_JSON_DEPTH {
                    return Err(RawParseError(
                        "JSON nesting depth exceeds the supported limit".to_owned(),
                    ));
                }
                let RawArray(values) = serde_json::from_str(raw.get())
                    .map_err(|error| RawParseError(error.to_string()))?;
                let values = values
                    .into_iter()
                    .map(|value| Self::from_raw(value, depth + 1))
                    .collect::<Result<_, _>>()?;
                Ok(Self::Array(values))
            }
            _ => {
                validate_scalar(raw.get())?;
                Ok(Self::Scalar(raw))
            }
        }
    }

    fn generated(value: &Value) -> Self {
        let raw =
            serde_json::value::to_raw_value(value).unwrap_or_else(|_| RawValue::NULL.to_owned());
        Self::from_raw(raw, 0).unwrap_or_else(|_| Self::Scalar(RawValue::NULL.to_owned()))
    }

    fn render(&self, output: &mut String) -> Result<(), serde_json::Error> {
        match self {
            Self::Object(entries) => {
                output.push('{');
                let mut sorted = entries.iter().collect::<Vec<_>>();
                sorted.sort_by(|left, right| left.0.cmp(&right.0));
                for (index, (key, value)) in sorted.into_iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    output.push_str(&serde_json::to_string(key)?);
                    output.push(':');
                    value.render(output)?;
                }
                output.push('}');
            }
            Self::Array(values) => {
                output.push('[');
                for (index, value) in values.iter().enumerate() {
                    if index > 0 {
                        output.push(',');
                    }
                    value.render(output)?;
                }
                output.push(']');
            }
            Self::Scalar(raw) => {
                let token = raw.get().trim();
                match token.as_bytes().first().copied() {
                    Some(b'"') => {
                        let value = serde_json::from_str::<String>(token)?;
                        output.push_str(&serde_json::to_string(&value)?);
                    }
                    Some(b't') => output.push_str("true"),
                    Some(b'f') => output.push_str("false"),
                    Some(b'n') => output.push_str("null"),
                    _ => {
                        let decimal = ExactDecimal::parse(token).map_err(|error| {
                            serde_json::Error::io(io::Error::new(
                                io::ErrorKind::InvalidData,
                                error.to_string(),
                            ))
                        })?;
                        output.push_str(&decimal.to_normalized_string());
                    }
                }
            }
        }
        Ok(())
    }
}

fn validate_scalar(token: &str) -> Result<(), RawParseError> {
    match token.trim().as_bytes().first().copied() {
        Some(b'"') => serde_json::from_str::<String>(token)
            .map(|_| ())
            .map_err(|error| RawParseError(error.to_string())),
        Some(b't') if token.trim() == "true" => Ok(()),
        Some(b'f') if token.trim() == "false" => Ok(()),
        Some(b'n') if token.trim() == "null" => Ok(()),
        _ => ExactDecimal::parse(token.trim())
            .map(|_| ())
            .map_err(|error| RawParseError(error.to_string())),
    }
}

fn last_wins(entries: Vec<(String, RawJson)>) -> Vec<(String, RawJson)> {
    let mut seen = std::collections::BTreeSet::new();
    let mut retained = Vec::with_capacity(entries.len());
    for (key, value) in entries.into_iter().rev() {
        if seen.insert(key.clone()) {
            retained.push((key, value));
        }
    }
    retained.reverse();
    retained
}

impl RawRecord {
    fn parse(line: &str) -> Result<Self, RawParseError> {
        let raw = serde_json::from_str::<Box<RawValue>>(line)
            .map_err(|error| RawParseError(error.to_string()))?;
        match RawJson::from_raw(raw, 0)? {
            RawJson::Object(entries) => Ok(Self { entries }),
            RawJson::Array(_) | RawJson::Scalar(_) => {
                Err(RawParseError("record must be a JSON object".to_owned()))
            }
        }
    }

    pub fn render_line(&self) -> Result<String, serde_json::Error> {
        let mut output = String::new();
        RawJson::Object(self.entries.clone()).render(&mut output)?;
        output.push('\n');
        Ok(output)
    }

    fn replace_field(&mut self, key: &str, value: RawJson) {
        self.entries.retain(|(candidate, _)| candidate != key);
        self.entries.push((key.to_owned(), value));
    }

    fn take_field(&mut self, key: &str) -> Option<RawJson> {
        let mut value = None;
        self.entries.retain(|(candidate, candidate_value)| {
            if candidate == key {
                value = Some(candidate_value.clone());
                false
            } else {
                true
            }
        });
        value
    }

    fn field(&self, key: &str) -> Option<&RawJson> {
        self.entries
            .iter()
            .find_map(|(candidate, value)| (candidate == key).then_some(value))
    }

    pub fn string_field(&self, key: &str) -> Option<String> {
        let RawJson::Scalar(raw) = self.field(key)? else {
            return None;
        };
        serde_json::from_str(raw.get()).ok()
    }

    fn has_non_null_field(&self, key: &str) -> bool {
        match self.field(key) {
            Some(RawJson::Scalar(raw)) => raw.get().trim() != "null",
            Some(_) => true,
            None => false,
        }
    }

    pub(crate) fn is_skipped(&self) -> bool {
        matches!(self.field("_skipped"), Some(RawJson::Scalar(raw)) if raw.get().trim() == "true")
    }

    fn update_tool_versions(&mut self) {
        let mut entries = match self.take_field("tool_versions") {
            Some(RawJson::Object(entries)) => entries,
            _ => Vec::new(),
        };
        entries.retain(|(key, _)| key != "hash");
        entries.push((
            "hash".to_owned(),
            RawJson::generated(&Value::String(env!("CARGO_PKG_VERSION").to_owned())),
        ));
        self.replace_field("tool_versions", RawJson::Object(entries));
    }

    pub(crate) fn apply_hashed_raw(&mut self, bytes_hash: &str, algorithm: &str) {
        self.replace_field(
            "version",
            RawJson::generated(&Value::String("hash.v0".to_owned())),
        );
        self.replace_field(
            "bytes_hash",
            RawJson::generated(&Value::String(bytes_hash.to_owned())),
        );
        self.replace_field(
            "hash_algorithm",
            RawJson::generated(&Value::String(algorithm.to_owned())),
        );
        self.update_tool_versions();
    }

    pub(crate) fn apply_skipped_raw(&mut self) {
        self.replace_field(
            "version",
            RawJson::generated(&Value::String("hash.v0".to_owned())),
        );
        self.replace_field("bytes_hash", RawJson::generated(&Value::Null));
        self.replace_field("hash_algorithm", RawJson::generated(&Value::Null));
        self.update_tool_versions();
    }

    pub(crate) fn apply_io_failed_raw(&mut self, path: &str, io_error: &str) {
        self.replace_field(
            "version",
            RawJson::generated(&Value::String("hash.v0".to_owned())),
        );
        self.replace_field("bytes_hash", RawJson::generated(&Value::Null));
        self.replace_field("hash_algorithm", RawJson::generated(&Value::Null));

        let mut warnings = match self.take_field("_warnings") {
            Some(RawJson::Array(values)) => values,
            _ => Vec::new(),
        };
        warnings.push(RawJson::generated(&serde_json::json!({
            "tool": "hash",
            "code": "E_IO",
            "message": "Cannot read file",
            "detail": {
                "path": path,
                "error": io_error
            }
        })));
        self.replace_field("_skipped", RawJson::generated(&Value::Bool(true)));
        self.replace_field("_warnings", RawJson::Array(warnings));
        self.update_tool_versions();
    }

    pub fn apply_hashed(&mut self, _record: &Value, bytes_hash: &str, algorithm: &str) {
        self.apply_hashed_raw(bytes_hash, algorithm);
    }

    pub fn apply_skipped(&mut self, _record: &Value) {
        self.apply_skipped_raw();
    }

    pub fn apply_io_failed(&mut self, _record: &Value, path: &str, io_error: &str) {
        self.apply_io_failed_raw(path, io_error);
    }
}

pub fn read_line<R: BufRead>(reader: &mut R, buffer: &mut String) -> io::Result<usize> {
    buffer.clear();
    reader.read_line(buffer)
}

pub fn parse_json_line(line: &str, line_number: usize) -> Result<ParsedLine, Box<RefusalEnvelope>> {
    let raw_record = RawRecord::parse(line).map_err(|error| {
        Box::new(RefusalEnvelope::bad_input_parse_error(
            line_number,
            error.to_string(),
        ))
    })?;
    ensure_required_fields(&raw_record, line_number)?;

    Ok(ParsedLine {
        line_number,
        raw_record,
    })
}

fn ensure_required_fields(
    record: &RawRecord,
    line_number: usize,
) -> Result<(), Box<RefusalEnvelope>> {
    for required_field in ["path", "version"] {
        if !record.has_non_null_field(required_field) {
            return Err(Box::new(RefusalEnvelope::bad_input_missing_field(
                line_number,
                required_field,
            )));
        }
    }

    Ok(())
}

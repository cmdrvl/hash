use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
use serde_json::{Value, value::RawValue};
use std::fmt;
use std::io::{self, BufRead};

use crate::refusal::{RefusalCode, RefusalEnvelope};

#[derive(Debug, Clone)]
pub struct ParsedLine {
    pub line_number: usize,
    pub record: Value,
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
    fn from_raw(raw: Box<RawValue>) -> Result<Self, RawParseError> {
        let first = raw.get().trim_start().as_bytes().first().copied();
        match first {
            Some(b'{') => {
                let RawObject(entries) = serde_json::from_str(raw.get())
                    .map_err(|error| RawParseError(error.to_string()))?;
                let entries = entries
                    .into_iter()
                    .map(|(key, value)| Ok((key, Self::from_raw(value)?)))
                    .collect::<Result<_, RawParseError>>()?;
                Ok(Self::Object(entries))
            }
            Some(b'[') => {
                let RawArray(values) = serde_json::from_str(raw.get())
                    .map_err(|error| RawParseError(error.to_string()))?;
                let values = values
                    .into_iter()
                    .map(Self::from_raw)
                    .collect::<Result<_, _>>()?;
                Ok(Self::Array(values))
            }
            _ => Ok(Self::Scalar(raw)),
        }
    }

    fn generated(value: &Value) -> Self {
        Self::Scalar(
            serde_json::value::to_raw_value(value).unwrap_or_else(|_| RawValue::NULL.to_owned()),
        )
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
            Self::Scalar(raw) => output.push_str(raw.get()),
        }
        Ok(())
    }
}

impl RawRecord {
    fn parse(line: &str) -> Result<Self, RawParseError> {
        let raw = serde_json::from_str::<Box<RawValue>>(line)
            .map_err(|error| RawParseError(error.to_string()))?;
        match RawJson::from_raw(raw)? {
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

    fn update_tool_versions(&mut self, record: &Value) {
        let mut entries = match (
            record.get("tool_versions"),
            self.take_field("tool_versions"),
        ) {
            (Some(Value::Object(_)), Some(RawJson::Object(entries))) => entries,
            _ => Vec::new(),
        };
        entries.retain(|(key, _)| key != "hash");
        entries.push((
            "hash".to_owned(),
            RawJson::generated(&Value::String(env!("CARGO_PKG_VERSION").to_owned())),
        ));
        self.replace_field("tool_versions", RawJson::Object(entries));
    }

    pub fn apply_hashed(&mut self, record: &Value, bytes_hash: &str, algorithm: &str) {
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
        self.update_tool_versions(record);
    }

    pub fn apply_skipped(&mut self, record: &Value) {
        self.replace_field(
            "version",
            RawJson::generated(&Value::String("hash.v0".to_owned())),
        );
        self.replace_field("bytes_hash", RawJson::generated(&Value::Null));
        self.replace_field("hash_algorithm", RawJson::generated(&Value::Null));
        self.update_tool_versions(record);
    }

    pub fn apply_io_failed(&mut self, record: &Value, path: &str, io_error: &str) {
        self.replace_field(
            "version",
            RawJson::generated(&Value::String("hash.v0".to_owned())),
        );
        self.replace_field("bytes_hash", RawJson::generated(&Value::Null));
        self.replace_field("hash_algorithm", RawJson::generated(&Value::Null));

        let mut warnings = match (record.get("_warnings"), self.take_field("_warnings")) {
            (Some(Value::Array(_)), Some(RawJson::Array(values))) => values,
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
        self.update_tool_versions(record);
    }
}

pub fn read_line<R: BufRead>(reader: &mut R, buffer: &mut String) -> io::Result<usize> {
    buffer.clear();
    reader.read_line(buffer)
}

pub fn parse_json_line(line: &str, line_number: usize) -> Result<ParsedLine, Box<RefusalEnvelope>> {
    let record = serde_json::from_str::<Value>(line).map_err(|error| {
        Box::new(RefusalEnvelope::bad_input_parse_error(
            line_number,
            error.to_string(),
        ))
    })?;
    ensure_required_fields(&record, line_number)?;
    let raw_record = RawRecord::parse(line).map_err(|error| {
        Box::new(RefusalEnvelope::bad_input_parse_error(
            line_number,
            error.to_string(),
        ))
    })?;

    Ok(ParsedLine {
        line_number,
        record,
        raw_record,
    })
}

fn ensure_required_fields(record: &Value, line_number: usize) -> Result<(), Box<RefusalEnvelope>> {
    let Some(object) = record.as_object() else {
        return Err(Box::new(
            RefusalEnvelope::from_code(
                RefusalCode::BadInput,
                serde_json::json!({
                    "line": line_number,
                    "error": "record must be a JSON object"
                }),
            )
            .with_next_command("vacuum <ROOT> | hashbytes"),
        ));
    };

    for required_field in ["path", "version"] {
        if object
            .get(required_field)
            .is_none_or(serde_json::Value::is_null)
        {
            return Err(Box::new(RefusalEnvelope::bad_input_missing_field(
                line_number,
                required_field,
            )));
        }
    }

    Ok(())
}

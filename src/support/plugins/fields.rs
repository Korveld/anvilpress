//! Fields a plugin declares for people to fill in: its settings, its blocks' attributes, its admin pages' forms and its
//! panels in the editor.
//! A field has a type, a label and limits; values come from forms as text and are
//! checked here, on the server, before anything is stored or handed to the plugin.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Number, Value};

/// A plugin declares at most this many fields in one place...
pub const MAX_FIELDS: usize = 50;

const DEFAULT_STRING_LENGTH: usize = 255;
const DEFAULT_TEXT_LENGTH: usize = 10_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldType {
    /// One line of text...
    String,
    /// Several lines of text...
    Text,
    Number,
    Boolean,
    /// One of `options`...
    Select,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Field {
    /// Lowercase letters, digits and `_`, starting with a letter...
    pub key: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: FieldType,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub default: Option<Value>,
    #[serde(default)]
    pub required: bool,
    /// A string kept encrypted and never shown again once saved, such as an API key...
    #[serde(default)]
    pub secret: bool,
    #[serde(default)]
    pub max_length: Option<usize>,
    #[serde(default)]
    pub min: Option<f64>,
    #[serde(default)]
    pub max: Option<f64>,
    #[serde(default)]
    pub options: Vec<Choice>,
}

impl Field {
    /// Checks the declaration itself, when the manifest is read...
    pub fn check(&self) -> Result<(), String> {
        let key_is_plain = self.key.len() <= 64
            && self.key.starts_with(|first: char| first.is_ascii_lowercase())
            && self
                .key
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
        if !key_is_plain {
            return Err(format!(
                "{:?} isn't a field key: use lowercase letters, digits and _",
                self.key
            ));
        }
        if self.label.trim().is_empty() {
            return Err(format!("the field {} has no label", self.key));
        }
        if self.secret && self.kind != FieldType::String {
            return Err(format!("the field {} is secret, which only a string can be", self.key));
        }
        if self.secret && self.default.is_some() {
            return Err(format!("the secret field {} can't have a default", self.key));
        }
        if self.kind == FieldType::Select {
            if self.options.is_empty() {
                return Err(format!("the field {} offers no options", self.key));
            }
        } else if !self.options.is_empty() {
            return Err(format!("only a select field has options, not {}", self.key));
        }
        if let (Some(min), Some(max)) = (self.min, self.max)
            && min > max
        {
            return Err(format!("the field {} has a minimum above its maximum", self.key));
        }
        if let Some(default) = &self.default
            && self.check_value(default).is_err()
        {
            return Err(format!(
                "the default of the field {} isn't a value it accepts",
                self.key
            ));
        }

        Ok(())
    }

    fn max_length(&self) -> usize {
        self.max_length.unwrap_or(match self.kind {
            FieldType::Text => DEFAULT_TEXT_LENGTH,
            _ => DEFAULT_STRING_LENGTH,
        })
    }

    /// Reads what a form sent for this field (`None` when it sent nothing) into a value, or says what's wrong with
    /// it, as a person reads it...
    pub fn read(&self, input: Option<&str>) -> Result<Option<Value>, String> {
        let input = input.unwrap_or_default();
        let value = match self.kind {
            FieldType::Boolean => Some(Value::Bool(matches!(input, "1" | "true" | "on"))),
            _ if input.trim().is_empty() => None,
            FieldType::String | FieldType::Text | FieldType::Select => Some(Value::String(input.to_owned())),
            FieldType::Number => {
                let number: f64 = input
                    .trim()
                    .parse()
                    .ok()
                    .filter(|number: &f64| number.is_finite())
                    .ok_or_else(|| format!("{} must be a number.", self.label))?;
                Some(number_value(number))
            }
        };

        match &value {
            None if self.required => Err(format!("{} is required.", self.label)),
            None => Ok(None),
            Some(value) => self.check_value(value).map(|()| Some(value.clone())),
        }
    }

    /// Checks a value from JSON (a plugin block's attribute, as the editor sends it): none or empty takes the
    /// default, a required field must have one, and the rest must be of the field's kind...
    pub fn accept(&self, value: Option<&Value>) -> Result<Option<Value>, String> {
        let empty = match value {
            None | Some(Value::Null) => true,
            Some(Value::String(text)) => text.is_empty() && self.kind != FieldType::Boolean,
            Some(_) => false,
        };
        if empty {
            return match (&self.default, self.required) {
                (Some(default), _) => Ok(Some(default.clone())),
                (None, true) => Err(format!("{} is required.", self.label)),
                (None, false) => Ok(None),
            };
        }

        let value = value.cloned().unwrap_or_default();
        self.check_value(&value)?;
        Ok(Some(value))
    }

    /// Whether a plugin may put `value` in this field of a form: only its kind counts, since a form may show a value
    /// that has to change before it's sent...
    pub fn shows(&self, value: &Value) -> bool {
        match self.kind {
            FieldType::Boolean => value.is_boolean(),
            FieldType::Number => value.is_number(),
            FieldType::String | FieldType::Text | FieldType::Select => value.is_string(),
        }
    }

    fn check_value(&self, value: &Value) -> Result<(), String> {
        match (self.kind, value) {
            (FieldType::String | FieldType::Text, Value::String(text)) => {
                // PostgreSQL's JSON can't hold it...
                if text.contains('\0') {
                    return Err(format!("{} has a character that can't be saved.", self.label));
                }
                if text.chars().count() > self.max_length() {
                    return Err(format!(
                        "{} must be at most {} characters.",
                        self.label,
                        self.max_length()
                    ));
                }
                if self.kind == FieldType::String && text.contains(['\n', '\r']) {
                    return Err(format!("{} must be one line.", self.label));
                }
                Ok(())
            }
            (FieldType::Number, Value::Number(number)) => {
                let number = number.as_f64().unwrap_or(f64::NAN);
                if self.min.is_some_and(|min| number < min) {
                    return Err(format!("{} must be at least {}.", self.label, plain(self.min)));
                }
                if self.max.is_some_and(|max| number > max) {
                    return Err(format!("{} must be at most {}.", self.label, plain(self.max)));
                }
                Ok(())
            }
            (FieldType::Boolean, Value::Bool(_)) => Ok(()),
            (FieldType::Select, Value::String(chosen)) if self.options.iter().any(|choice| &choice.value == chosen) => {
                Ok(())
            }
            (FieldType::Select, _) => Err(format!("Choose one of the options for {}.", self.label)),
            _ => Err(format!("{} has a value of the wrong kind.", self.label)),
        }
    }
}

/// A field as a form shows it (`ui.plugin_field`)...
#[derive(Debug, Serialize)]
pub struct FormField<'a> {
    #[serde(flatten)]
    field: &'a Field,
    /// What it shows now; never a secret...
    value: Option<Value>,
    /// Whether a secret has a value saved...
    saved: bool,
    /// The options as the select shows them, over the field's own...
    choices: Vec<(&'a str, &'a str)>,
}

impl<'a> FormField<'a> {
    /// The field with `value`, or its default without one...
    pub fn new(field: &'a Field, value: Option<&Value>) -> Self {
        Self {
            field,
            value: value.or(field.default.as_ref()).filter(|_| !field.secret).cloned(),
            saved: field.secret && value.is_some(),
            choices: field
                .options
                .iter()
                .map(|choice| (choice.value.as_str(), choice.label.as_str()))
                .collect(),
        }
    }
}

/// A value as a form sends it back...
pub fn as_input(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Bool(on) => if *on { "1" } else { "0" }.to_owned(),
        other => other.to_string(),
    }
}

/// Reads what was sent for a group of fields, or says what's wrong by field. Forms send text; a value of another kind
/// comes from JSON and must be of the field's...
pub fn read_all(fields: &[Field], input: &Map<String, Value>) -> Result<Map<String, Value>, Vec<(String, String)>> {
    let mut values = Map::new();
    let mut errors = Vec::new();

    for field in fields {
        let read = match input.get(&field.key) {
            None | Some(Value::Null) => field.read(None),
            Some(Value::String(text)) => field.read(Some(text)),
            Some(value) => field.accept(Some(value)),
        };
        match read {
            Ok(Some(value)) => {
                values.insert(field.key.clone(), value);
            }
            Ok(None) => {}
            Err(message) => errors.push((field.key.clone(), message)),
        }
    }

    if errors.is_empty() { Ok(values) } else { Err(errors) }
}

/// Whole numbers stay whole, so a plugin reading `200` doesn't get `200.0`...
fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9e15 {
        Value::Number(Number::from(number as i64))
    } else {
        Number::from_f64(number).map_or(Value::Null, Value::Number)
    }
}

fn plain(limit: Option<f64>) -> String {
    number_value(limit.unwrap_or_default()).to_string()
}

/// Checks the declarations of a group of fields: each on its own, keys used once, not too many...
pub fn check_all(fields: &[Field]) -> Result<(), String> {
    if fields.len() > MAX_FIELDS {
        return Err(format!("at most {MAX_FIELDS} fields"));
    }
    for (index, field) in fields.iter().enumerate() {
        field.check()?;
        if fields[..index].iter().any(|other| other.key == field.key) {
            return Err(format!("the field {} is declared twice", field.key));
        }
    }

    Ok(())
}

/// The values a plugin reads: its defaults, then what was saved over them; fields no longer declared are left out...
pub fn effective(fields: &[Field], saved: &Map<String, Value>) -> Map<String, Value> {
    fields
        .iter()
        .filter_map(|field| {
            let value = saved.get(&field.key).or(field.default.as_ref())?;
            Some((field.key.clone(), value.clone()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn field(source: &str) -> Field {
        toml::from_str(source).unwrap()
    }

    #[test]
    fn form_values_are_read_by_type() {
        let text =
            field("key = \"greeting\"\nlabel = \"Greeting\"\ntype = \"string\"\nmax_length = 5\nrequired = true");
        assert_eq!(text.read(Some("Hi")).unwrap(), Some(json!("Hi")));
        assert_eq!(text.read(Some("")).unwrap_err(), "Greeting is required.");
        assert_eq!(
            text.read(Some("Hello!")).unwrap_err(),
            "Greeting must be at most 5 characters."
        );
        assert_eq!(text.read(Some("a\nb")).unwrap_err(), "Greeting must be one line.");

        let number = field("key = \"wpm\"\nlabel = \"Speed\"\ntype = \"number\"\nmin = 50\nmax = 1000");
        assert_eq!(number.read(Some("200")).unwrap(), Some(json!(200)));
        assert_eq!(number.read(Some(" 2.5e2 ")).unwrap(), Some(json!(250)));
        assert_eq!(number.read(Some("62.5")).unwrap(), Some(json!(62.5)));
        assert_eq!(number.read(Some("")).unwrap(), None);
        assert_eq!(number.read(Some("10")).unwrap_err(), "Speed must be at least 50.");
        assert_eq!(number.read(Some("inf")).unwrap_err(), "Speed must be a number.");
        assert_eq!(number.read(Some("many")).unwrap_err(), "Speed must be a number.");

        let flag = field("key = \"loud\"\nlabel = \"Loud\"\ntype = \"boolean\"");
        assert_eq!(flag.read(Some("1")).unwrap(), Some(json!(true)));
        assert_eq!(flag.read(Some("0")).unwrap(), Some(json!(false)));
        assert_eq!(flag.read(None).unwrap(), Some(json!(false)));

        let choice = field(
            "key = \"tone\"\nlabel = \"Tone\"\ntype = \"select\"\noptions = [{ value = \"warm\", label = \"Warm\" }]",
        );
        assert_eq!(choice.read(Some("warm")).unwrap(), Some(json!("warm")));
        assert_eq!(
            choice.read(Some("cold")).unwrap_err(),
            "Choose one of the options for Tone."
        );
    }

    #[test]
    fn declarations_are_checked() {
        let cases = [
            ("key = \"Bad\"\nlabel = \"x\"\ntype = \"string\"", "isn't a field key"),
            ("key = \"a\"\nlabel = \" \"\ntype = \"string\"", "has no label"),
            (
                "key = \"a\"\nlabel = \"A\"\ntype = \"number\"\nsecret = true",
                "only a string can be",
            ),
            (
                "key = \"a\"\nlabel = \"A\"\ntype = \"string\"\nsecret = true\ndefault = \"x\"",
                "can't have a default",
            ),
            ("key = \"a\"\nlabel = \"A\"\ntype = \"select\"", "offers no options"),
            (
                "key = \"a\"\nlabel = \"A\"\ntype = \"number\"\nmin = 5\nmax = 1",
                "minimum above its maximum",
            ),
            (
                "key = \"a\"\nlabel = \"A\"\ntype = \"number\"\ndefault = \"x\"",
                "isn't a value it accepts",
            ),
        ];
        for (source, expected) in cases {
            let error = field(source).check().unwrap_err();
            assert!(error.contains(expected), "{source}: {error}");
        }

        let twice = [
            field("key = \"a\"\nlabel = \"A\"\ntype = \"boolean\""),
            field("key = \"a\"\nlabel = \"B\"\ntype = \"boolean\""),
        ];
        assert!(check_all(&twice).unwrap_err().contains("declared twice"));
    }

    #[test]
    fn plugins_read_defaults_under_saved_values() {
        let fields = [
            field("key = \"greeting\"\nlabel = \"G\"\ntype = \"string\"\ndefault = \"Hello\""),
            field("key = \"tone\"\nlabel = \"T\"\ntype = \"string\""),
            field("key = \"wpm\"\nlabel = \"W\"\ntype = \"number\"\ndefault = 200"),
        ];
        let saved = json!({ "greeting": "Hi", "gone": 1 }).as_object().cloned().unwrap();

        assert_eq!(
            Value::Object(effective(&fields, &saved)),
            json!({ "greeting": "Hi", "wpm": 200 })
        );
    }
}

//! The `toml` value of a joined project document's value, for typed reading.

use dagnet_discovery::models::{ConfigDate, ConfigTime, ConfigValue};

fn date_text(date: &ConfigDate) -> String {
    format!("{:04}-{:02}-{:02}", date.year, date.month, date.day)
}

fn time_text(time: &ConfigTime) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:06}",
        time.hour, time.minute, time.second, time.microsecond
    )
}

fn offset_text(seconds: i32) -> String {
    let sign = if seconds < 0 { '-' } else { '+' };
    let minutes = seconds.unsigned_abs() / 60;
    format!("{sign}{:02}:{:02}", minutes / 60, minutes % 60)
}

fn datetime(text: String) -> Result<toml::Value, String> {
    text.parse::<toml::value::Datetime>()
        .map(toml::Value::Datetime)
        .map_err(|error| format!("invalid date or time {text}: {error}"))
}

/// `value` as `toml` reads it.
pub(crate) fn toml_value(value: &ConfigValue) -> Result<toml::Value, String> {
    Ok(match value {
        ConfigValue::Null => return Err("a TOML value cannot be empty".to_owned()),
        ConfigValue::Bool(flag) => toml::Value::Boolean(*flag),
        ConfigValue::Integer(number) => toml::Value::Integer(*number),
        ConfigValue::BigInteger(digits) => {
            return Err(format!("the integer {digits} is too large"));
        }
        ConfigValue::Float(number) => toml::Value::Float(*number),
        ConfigValue::String(text) => toml::Value::String(text.clone()),
        ConfigValue::Date(date) => datetime(date_text(date))?,
        ConfigValue::Time(time) => datetime(time_text(time))?,
        ConfigValue::DateTime(moment) => datetime(format!(
            "{}T{}{}",
            date_text(&moment.date),
            time_text(&moment.time),
            moment
                .utc_offset_seconds
                .map(offset_text)
                .unwrap_or_default()
        ))?,
        ConfigValue::List(items) => {
            toml::Value::Array(items.iter().map(toml_value).collect::<Result<_, _>>()?)
        }
        ConfigValue::Map(entries) => {
            let mut table = toml::Table::new();
            for (key, entry) in entries {
                let ConfigValue::String(name) = key else {
                    return Err("a TOML key must be text".to_owned());
                };
                table.insert(name.clone(), toml_value(entry)?);
            }
            toml::Value::Table(table)
        }
    })
}

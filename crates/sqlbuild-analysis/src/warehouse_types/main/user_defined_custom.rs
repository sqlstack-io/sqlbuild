//! A user-defined type read as the custom type SQLBuild compares and normalizes: its name unquoted.

use sqlbabel_syntax::expressions::types::models::DataType;

/// `data_type` as a custom type named as written, its name without quotes, when it is user-defined; `None` otherwise.
#[must_use]
pub fn user_defined_custom(data_type: &DataType) -> Option<DataType> {
    let DataType::UserDefined { name, arguments } = data_type else {
        return None;
    };
    let arguments: Vec<String> = arguments
        .iter()
        .map(|argument| match argument.quoted {
            true => format!("\"{}\"", argument.name),
            false => argument.name.clone(),
        })
        .collect();
    Some(DataType::Custom {
        name: match arguments.is_empty() {
            true => name.name.clone(),
            false => format!("{}({})", name.name, arguments.join(", ")),
        },
    })
}

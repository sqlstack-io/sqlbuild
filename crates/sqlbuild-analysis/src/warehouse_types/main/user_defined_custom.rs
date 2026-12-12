//! A user-defined type read as the custom type SQLBuild compares and normalizes, named as SQLBabel 0.58 named it.

use sqlbabel_syntax::expressions::types::models::DataType;

/// `data_type` as a custom type when it is user-defined, `None` otherwise.
///
/// A bare quoted name keeps its quotes; a name with arguments loses them, and so do its arguments.
#[must_use]
pub fn user_defined_custom(data_type: &DataType) -> Option<DataType> {
    let DataType::UserDefined { name, arguments } = data_type else {
        return None;
    };
    let arguments: Vec<&str> = arguments
        .iter()
        .map(|argument| argument.name.as_str())
        .collect();
    Some(DataType::Custom {
        name: match (arguments.is_empty(), name.quoted) {
            (true, true) => format!("\"{}\"", name.name),
            (true, false) => name.name.clone(),
            (false, _) => format!("{}({})", name.name, arguments.join(", ")),
        },
    })
}

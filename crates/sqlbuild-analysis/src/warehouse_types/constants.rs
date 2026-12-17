//! Constants of warehouse type parsing.

/// The tree key of a cast.
pub(crate) const CAST_KEY: &str = "cast";
/// The tree key of a cast's target type.
pub(crate) const CAST_TARGET_KEY: &str = "to";
/// The tree key naming a type's kind.
pub(crate) const DATA_TYPE_KEY: &str = "data_type";
/// The kind of a type SQLBabel keeps as written with its parameters in fields, such as Snowflake's `NUMBER(10, 2)`.
pub(crate) const NAMED_TYPE_TAG: &str = "named";
/// The kind of a type SQLBabel reads as a user-defined name, such as Snowflake's `"MY_TYPE"`.
pub(crate) const USER_DEFINED_TYPE_TAG: &str = "user_defined";

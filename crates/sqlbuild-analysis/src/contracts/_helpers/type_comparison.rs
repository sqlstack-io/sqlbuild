//! Python's `types_equal` over the native type system.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::analysis_route::main::analysis_route::analysis_route;
use crate::analysis_route::models::{AnalysisRoute, TypeMatch};
use crate::analysis_route::types::NativeDialect;
use crate::contracts::constants::UPPER_FOLDING_DIALECT;
use crate::contracts::models::{DeclaredColumn, InferredOutputColumn};

/// Whether two type strings normalize to the same comparison shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TypeComparison {
    Equal,
    Different,
    /// A native route cannot spell one of the types, or has no parser: no finding either way.
    NotCompared,
}

/// One request's type comparisons, normalizing each type string once as Python's cache does.
pub(crate) struct TypeComparer<'a> {
    dialect: &'a str,
    /// The dialect's route: a native module compares types itself, and no route compares none.
    route: AnalysisRoute,
    /// A native route's matches by declared type, inferred type and its nullability.
    native_matches: RefCell<HashMap<NativeMatchKey, TypeMatch>>,
}

type NativeMatchKey = (String, Option<String>, bool);

impl<'a> TypeComparer<'a> {
    /// `name` as the dialect compares it, so names the warehouse treats as one column share a key. A `declared` name resolves as written unquoted; an inferred one is already resolved, except on Snowflake, whose inferred names keep the authored case. Without a native module, exact except for Snowflake's upper case.
    pub(crate) fn name_key(&self, name: &str, declared: bool) -> String {
        let AnalysisRoute::Native(native) = self.route else {
            return match self.dialect == UPPER_FOLDING_DIALECT {
                true => name.to_uppercase(),
                false => name.to_owned(),
            };
        };
        let profile = native.profile();
        let resolved: String = match declared || self.dialect == UPPER_FOLDING_DIALECT {
            true => profile.resolved_identifier(name, false),
            false => name.to_owned(),
        };
        match profile.same_identifier("a", "A") {
            true => resolved.to_ascii_lowercase(),
            false => resolved,
        }
    }

    pub(crate) fn new(dialect: &'a str) -> Self {
        Self {
            dialect,
            route: analysis_route(Some(dialect)),
            native_matches: RefCell::new(HashMap::new()),
        }
    }

    /// Compare a declared type with an inferred one as the dialect's native module does for a model contract.
    pub(crate) fn types_equal(&self, declared: &str, inferred: &str) -> TypeComparison {
        match self.route {
            AnalysisRoute::Unavailable => TypeComparison::NotCompared,
            AnalysisRoute::Native(dialect) => {
                match self.native_match(dialect, declared, Some(inferred), false) {
                    TypeMatch::NotCompared { .. } => TypeComparison::NotCompared,
                    TypeMatch::Compared {
                        same_type: true, ..
                    } => TypeComparison::Equal,
                    TypeMatch::Compared { .. } => {
                        match (
                            dialect.normalize_type(declared),
                            dialect.normalize_type(inferred),
                        ) {
                            (Some(declared), Some(inferred))
                                if dialect.contract_same_type(&declared, &inferred) =>
                            {
                                TypeComparison::Equal
                            }
                            _ => TypeComparison::Different,
                        }
                    }
                }
            }
        }
    }

    /// Whether casting a value of `inferred` type to `declared` keeps it, so a casting build stores it.
    pub(crate) fn casts_losslessly(&self, declared: &str, inferred: &str) -> bool {
        let AnalysisRoute::Native(dialect) = self.route else {
            return false;
        };
        match (
            dialect.normalize_type(declared),
            dialect.normalize_type(inferred),
        ) {
            (Some(declared), Some(inferred)) => dialect.casts_losslessly(&declared, &inferred),
            _ => false,
        }
    }

    /// Whether a column that may be null meets a declaration that does not allow it.
    pub(crate) fn nullable_into_non_null(
        &self,
        declared: &DeclaredColumn,
        inferred: &InferredOutputColumn,
    ) -> bool {
        if declared.not_null && inferred.nullable {
            return true;
        }
        let (AnalysisRoute::Native(dialect), Some(declared_type)) =
            (self.route, declared.declared_type.as_deref())
        else {
            return false;
        };
        matches!(
            self.native_match(
                dialect,
                declared_type,
                inferred.inferred_type.as_deref(),
                inferred.nullable
            ),
            TypeMatch::Compared {
                nullable_into_non_null: true,
                ..
            } | TypeMatch::NotCompared {
                nullable_into_non_null: true
            }
        )
    }

    /// `dialect.type_match`, computed once per declared type, inferred type and nullability.
    fn native_match(
        &self,
        dialect: &dyn NativeDialect,
        declared: &str,
        inferred: Option<&str>,
        inferred_nullable: bool,
    ) -> TypeMatch {
        let key: NativeMatchKey = (
            declared.to_owned(),
            inferred.map(str::to_owned),
            inferred_nullable,
        );
        if let Some(found) = self.native_matches.borrow().get(&key) {
            return *found;
        }
        let found: TypeMatch = dialect.type_match(declared, inferred, inferred_nullable);
        self.native_matches.borrow_mut().insert(key, found);
        found
    }
}

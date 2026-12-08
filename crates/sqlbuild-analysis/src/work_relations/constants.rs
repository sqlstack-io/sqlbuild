//! Suffixes and infixes a build appends to a model's name for its work relations.

/// A table model's staging relation, promoted over the destination once built.
pub const STAGING_RELATION_SUFFIX: &str = "__staging";
/// A dynamic table's previous relation while its replacement is swapped in.
pub const REPLACED_RELATION_SUFFIX: &str = "__replaced";
/// The relation a model's declared column types are enforced through.
pub const TYPE_ENFORCEMENT_RELATION_SUFFIX: &str = "__enforced";
/// An incremental or microbatch delta; a concurrent microbatch appends `_` and a batch identity.
pub const DELTA_RELATION_SUFFIX: &str = "__delta";
/// A snapshot's delta.
pub const SNAPSHOT_DELTA_RELATION_SUFFIX: &str = "__snapshot_delta";
/// The relation two names are swapped through.
pub const SWAP_STAGING_RELATION_SUFFIX: &str = "__swap_staging";
/// A delete and insert's staged delta, created before the delete.
pub const DELETE_INSERT_RELATION_SUFFIX: &str = "__delete_insert";
/// SQLite's rebuilt table while a column's type changes.
pub const RETYPE_RELATION_SUFFIX: &str = "__sqlbuild_retype";
/// Every suffix above, which ends a work relation's name.
pub const WORK_RELATION_SUFFIXES: [&str; 8] = [
    STAGING_RELATION_SUFFIX,
    REPLACED_RELATION_SUFFIX,
    TYPE_ENFORCEMENT_RELATION_SUFFIX,
    DELTA_RELATION_SUFFIX,
    SNAPSHOT_DELTA_RELATION_SUFFIX,
    SWAP_STAGING_RELATION_SUFFIX,
    DELETE_INSERT_RELATION_SUFFIX,
    RETYPE_RELATION_SUFFIX,
];
/// A full refresh's rebuilt relation, before it replaces the model's.
pub const REBUILD_RELATION_PREFIX: &str = "__sqb_rebuild__";
/// A full refresh's previous relation, kept until the rebuilt one replaces it.
pub const PREVIOUS_RELATION_PREFIX: &str = "__sqb_prev__";
/// The copy a relation's table type changes through.
pub const TABLE_TYPE_SWAP_PREFIX: &str = "__sqb_type_swap__";
/// Hex digits of the name digest that ends a table-type swap copy's name, after `__`.
pub const TABLE_TYPE_SWAP_DIGEST_HEX_DIGITS: usize = 12;
/// Hex digits of a concurrent microbatch's batch identity after `DELTA_RELATION_SUFFIX` and `_`.
pub const BATCH_IDENTITY_HEX_DIGITS: usize = 12;
/// ClickHouse's partition rewrite staging, followed by a digest.
pub const REWRITE_STAGING_INFIX: &str = "__sqb_rw_";
/// ClickHouse's partition rewrite delta, followed by a digest.
pub const REWRITE_DELTA_INFIX: &str = "__sqb_rd_";
/// ClickHouse's snapshot work relation.
pub const SNAPSHOT_WORK_INFIX: &str = "__sqb_snap_work";
/// ClickHouse's snapshot rebuild relation.
pub const SNAPSHOT_REBUILD_INFIX: &str = "__sqb_snap_rebuild";
/// Every infix above, which a work relation's name contains.
pub const WORK_RELATION_INFIXES: [&str; 4] = [
    REWRITE_STAGING_INFIX,
    REWRITE_DELTA_INFIX,
    SNAPSHOT_WORK_INFIX,
    SNAPSHOT_REBUILD_INFIX,
];

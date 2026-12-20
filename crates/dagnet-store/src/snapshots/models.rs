//! The immutable snapshot and its encoded membership between staging and publication.

use std::collections::BTreeMap;

use dagnet_core::snapshot::models::PreparedSnapshot;
use uuid::Uuid;

use crate::snapshots::_helpers::publication::Membership;

/// Publication inputs kept together while the host inserts its generation header.
#[derive(Debug)]
pub struct StagedSnapshot<'a> {
    pub(crate) location_id: Uuid,
    pub(crate) target: &'a str,
    pub(crate) prepared: &'a PreparedSnapshot,
    pub(crate) bodies: [BTreeMap<&'a str, &'a [u8]>; 3],
    pub(crate) rows: Membership,
}

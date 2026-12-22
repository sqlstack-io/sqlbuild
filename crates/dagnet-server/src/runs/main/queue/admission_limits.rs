use crate::runs::_helpers::slots::{file_slot_key, slot_key};
use crate::runs::types::AdmissionRequest;
use std::collections::BTreeSet;
/// Slots a run takes on admission; group children share their parent's, one child per limit at a time.
pub fn admission_limits<'a, R: AdmissionRequest + 'a>(
    request: &R,
    children: impl IntoIterator<Item = &'a R>,
    file: Option<&str>,
) -> BTreeSet<String> {
    let request = request.admission();
    if request.parent_run_id.is_some() {
        return BTreeSet::new();
    }
    let mut limits: BTreeSet<String> = request
        .pools
        .keys()
        .chain(
            children
                .into_iter()
                .flat_map(|child| child.admission().pools.keys()),
        )
        .map(|pool| slot_key(request.location_id, request.target, pool))
        .collect();
    limits.extend(file.map(|file| file_slot_key(request.location_id, file)));
    limits
}

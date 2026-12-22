use uuid::Uuid;
/// The ID of `run_id`'s claim, the one every run gets; its worker's events take their IDs from it.
pub fn claim_id(run_id: Uuid) -> Uuid {
    Uuid::new_v5(&run_id, b"run_claimed")
}

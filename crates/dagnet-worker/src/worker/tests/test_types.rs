use uuid::Uuid;

use crate::worker::types::OutboxChange;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Note {
    pub(super) id: Uuid,
    pub(super) text: &'static str,
}

impl OutboxChange for Note {
    fn event_id(&self) -> Uuid {
        self.id
    }

    fn content(&self) -> String {
        self.text.into()
    }
}

pub(super) struct SendChangesTestCase {
    pub(super) description: &'static str,
    pub(super) first_answer: Option<u16>,
    pub(super) expected_posts: usize,
    pub(super) expected_failure: Option<&'static str>,
    pub(super) expected_refusal: bool,
}

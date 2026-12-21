use std::cell::{Cell, RefCell};

pub(super) struct ScopedCallTestCase {
    pub(super) description: &'static str,
    pub(super) held_before: Option<&'static str>,
    pub(super) panics: bool,
    pub(super) expected_held_after: Option<&'static str>,
}

pub(super) struct NestedScopeTestCase {
    pub(super) description: &'static str,
    pub(super) inner_panics: bool,
    pub(super) expected_held: (Option<&'static str>, Option<&'static str>),
}

pub(super) struct DropReadTestCase {
    pub(super) description: &'static str,
    pub(super) expected_held_after: bool,
}

thread_local! {
    pub(super) static PROBED: RefCell<Option<SlotProbe>> = const { RefCell::new(None) };
    pub(super) static PROBE_FOUND_SLOT_BORROWED: Cell<bool> = const { Cell::new(false) };
}

/// A held value whose drop records whether the slot that held it is still borrowed.
#[derive(Debug)]
pub(super) struct SlotProbe;

impl Drop for SlotProbe {
    fn drop(&mut self) {
        let borrowed: bool = PROBED
            .try_with(|slot| slot.try_borrow().is_err())
            .unwrap_or(false);
        PROBE_FOUND_SLOT_BORROWED
            .try_with(|found| found.set(found.get() || borrowed))
            .unwrap_or_default();
    }
}

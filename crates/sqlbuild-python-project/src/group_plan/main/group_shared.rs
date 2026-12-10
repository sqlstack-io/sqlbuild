//! One piece of work the running group plan's members share, built by the first member that needs it.

use std::any::Any;
use std::rc::Rc;

use pyo3::prelude::PyResult;

use crate::group_plan::_helpers::group_memo::GROUP_PLAN;

/// The first `T` the running group plan holds that `matches` accepts, else the one `build` returns, held for later members; built each time outside a group plan.
pub fn group_shared<T: Any>(
    matches: impl Fn(&T) -> bool,
    build: impl FnOnce() -> PyResult<T>,
) -> PyResult<Rc<T>> {
    let held: Option<Rc<T>> = GROUP_PLAN.with(|shared| {
        let shared = shared.borrow();
        shared
            .as_ref()?
            .held
            .iter()
            .find_map(|held| match Rc::clone(held).downcast::<T>() {
                Ok(held) => matches(&held).then_some(held),
                Err(_other_work) => None,
            })
    });
    if let Some(held) = held {
        return Ok(held);
    }
    let built: Rc<T> = Rc::new(build()?);
    GROUP_PLAN.with(|shared| {
        if let Some(shared) = shared.borrow_mut().as_mut() {
            shared.held.push(Rc::clone(&built) as Rc<dyn Any>);
        }
    });
    Ok(built)
}

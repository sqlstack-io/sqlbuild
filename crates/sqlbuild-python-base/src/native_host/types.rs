//! Public traits and type aliases of native host.

use pyo3::prelude::Bound;
use pyo3::prelude::PyAny;
use pyo3::prelude::PyResult;

/// Extraction at the permanent Python executor edge, including nested result records.
pub trait ReadResult<'py>: Sized {
    fn read(value: &Bound<'py, PyAny>) -> PyResult<Self>;
}

/// Reading one syntax attribute of a bound dialect.
pub trait Syntax<'py> {
    /// One syntax attribute, such as `render_qualified_name`; anything reaching the warehouse is refused.
    fn syntax(&self, name: &str) -> PyResult<Bound<'py, PyAny>>;
    /// What a zero-argument syntax method, such as `persists_python_functions`, returns.
    fn syntax_value(&self, name: &str) -> PyResult<Bound<'py, PyAny>>;
}

/// One end of the socket pair Python's wakeup descriptor writes to.
#[cfg(unix)]
pub(crate) type WakeupSocket = std::os::unix::net::UnixStream;
/// One end of the socket pair Python's wakeup descriptor writes to.
#[cfg(windows)]
pub(crate) type WakeupSocket = std::net::TcpStream;

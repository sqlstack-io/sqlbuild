//! Keyword arguments of native entry points and the transient status line they report to.

use pyo3::exceptions::PyTypeError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::types::{PyDict, PyDictMethods, PyString};

use crate::boundary::_helpers::python_calls::call_with;
use crate::build_progress::models::{PhaseProgress, PhaseRecorder, TransientStatusReporter};

/// Keyword arguments of one call, each required.
#[derive(Debug)]
pub struct Request<'a, 'py> {
    function: &'static str,
    arguments: &'a Bound<'py, PyDict>,
}

impl<'a, 'py> Request<'a, 'py> {
    pub fn new(
        function: &'static str,
        arguments: Option<&'a Bound<'py, PyDict>>,
    ) -> PyResult<Self> {
        match arguments {
            Some(arguments) => Ok(Self {
                function,
                arguments,
            }),
            None => Err(PyTypeError::new_err(format!(
                "{function}() missing required keyword-only arguments"
            ))),
        }
    }

    pub fn py(&self) -> Python<'py> {
        self.arguments.py()
    }

    pub fn get(&self, name: &str) -> PyResult<Bound<'py, PyAny>> {
        self.arguments.get_item(name)?.ok_or_else(|| {
            PyTypeError::new_err(format!(
                "{}() missing 1 required keyword-only argument: '{name}'",
                self.function
            ))
        })
    }

    /// The argument, or `None` when the caller left it out.
    pub fn optional(&self, name: &str) -> PyResult<Option<Bound<'py, PyAny>>> {
        self.arguments.get_item(name)
    }
}

/// The transient status line, when one is shown.
#[derive(Debug)]
pub struct Status<'py>(pub Bound<'py, PyAny>);

impl Status<'_> {
    pub fn start(&self, message: &str) -> PyResult<()> {
        if !self.0.is_none() {
            self.0.call_method1("start", (message,))?;
        }
        Ok(())
    }

    /// Start or end a phase on the status line, when one is shown.
    pub fn phase(&self, progress: PhaseProgress) -> PyResult<()> {
        if self.0.is_none() {
            return Ok(());
        }
        if let Ok(reporter) = self.0.cast::<TransientStatusReporter>() {
            return TransientStatusReporter::phase(reporter, progress);
        }
        if let Ok(recorder) = self.0.cast::<PhaseRecorder>() {
            recorder.get().phase(progress);
            return Ok(());
        }
        Err(self.not_a_phase_status())
    }

    /// Pass a phase body's result through, ending the phase as failed when it raised; an error drawing that line never replaces the body's.
    pub fn failed_on_error<T>(
        &self,
        (name, seconds): (&str, f64),
        result: PyResult<T>,
    ) -> PyResult<T> {
        if result.is_err() {
            let _ = self.phase(PhaseProgress::failed(name, seconds, String::new()));
        }
        result
    }

    /// End the status line of a status that shows phases.
    pub fn close_phases(&self) -> PyResult<()> {
        if self.0.is_none() {
            return Ok(());
        }
        if let Ok(recorder) = self.0.cast::<PhaseRecorder>() {
            recorder.get().close();
            return Ok(());
        }
        match self.0.cast::<TransientStatusReporter>() {
            Ok(reporter) => TransientStatusReporter::close(reporter),
            Err(_) => Err(self.not_a_phase_status()),
        }
    }

    fn not_a_phase_status(&self) -> PyErr {
        let name: String = pyo3::types::PyTypeMethods::name(&self.0.get_type())
            .map_or_else(|_| "an unknown type".to_owned(), |name| name.to_string());
        PyTypeError::new_err(format!(
            "a status shows phases only as a TransientStatusReporter or a PhaseRecorder, not {name}"
        ))
    }

    pub fn complete(&self, message: &str) -> PyResult<()> {
        if !self.0.is_none() {
            call_with(
                &self.0.getattr("complete")?,
                &[("message", PyString::new(self.0.py(), message).into_any())],
            )?;
        }
        Ok(())
    }
}

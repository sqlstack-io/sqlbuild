//! Publish the checkout without importing the project's code or loading its environment file.
use dagnet_commands::argv::main::{flag::flag, text::text};
use dagnet_commands::argv::models::{Namespace, Value};
use dagnet_commands::person_login::main::resolve_control::resolve_control;
use pyo3::exceptions::PyValueError;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyDictMethods, PyResult, Python};
use pyo3::types::{PyDict, PyFrozenSet};
use sqlbuild_cli::person_login::constants::LOGIN_HOST;

fn layout(py: Python<'_>) -> PyResult<Bound<'_, PyAny>> {
    py.import("dagnet.snapshots.models")?
        .getattr("ProjectLayout")?
        .call1((
            "sqlbuild_project.toml",
            "sqlbuild_local.toml",
            PyFrozenSet::new(py, [".sqlbuild", "logs"])?,
        ))
}

/// Fetch with the installed host. Only the verified, frozen interpreter runs the checkout.
pub(crate) fn prepare(
    py: Python<'_>,
    location: &str,
    checkout: &serde_json::Value,
) -> PyResult<(std::path::PathBuf, std::path::PathBuf, std::path::PathBuf)> {
    let uuid = py.import("uuid")?.getattr("UUID")?;
    let location = uuid.call1((location,))?;
    let cache = py
        .import("pathlib")?
        .getattr("Path")?
        .call_method0("home")?
        .call_method1("joinpath", (".sqlbuild", "locations", location.str()?))?;
    let args = PyDict::new(py);
    args.set_item(
        "source",
        py.import("json")?
            .call_method1("loads", (checkout["source"].to_string(),))?,
    )?;
    args.set_item("cache", cache)?;
    let pair = py
        .import("dagnet.snapshots.main.bundle_store")?
        .getattr("bundle_store")?
        .call((), Some(&args))?;
    let args = PyDict::new(py);
    args.set_item("store", pair.get_item(0)?)?;
    args.set_item("bundle", pair.get_item(1)?)?;
    args.set_item("location", location)?;
    args.set_item(
        "snapshot",
        uuid.call1((checkout["snapshot_id"].as_str().unwrap_or_default(),))?,
    )?;
    args.set_item("layout", layout(py)?)?;
    let ready = py
        .import("dagnet.snapshots.main.prepare_generation")?
        .getattr("prepare_generation")?
        .call((), Some(&args))?;
    let package: std::path::PathBuf = py.import("sqlbuild")?.getattr("__file__")?.extract()?;
    Ok((
        ready.get_item(0)?.extract()?,
        ready.get_item(1)?.extract()?,
        package
            .parent()
            .and_then(std::path::Path::parent)
            .ok_or_else(|| PyValueError::new_err("SQLBuild package directory missing"))?
            .to_owned(),
    ))
}

/// Replace the claim owner in place so cancellation still reaches the supervised process.
pub(crate) fn start_worker(
    args: &Bound<'_, PyDict>,
    mut argv: Vec<String>,
    payload: &str,
) -> PyResult<()> {
    use sqlbuild_cli::launcher::constants::{FROZEN_ENTRY, WORKER_CHECKOUT};
    let py = args.py();
    let os = py.import("os")?;
    os.getattr("environ")?.del_item(WORKER_CHECKOUT)?;
    let location: String = args
        .get_item("location_id")?
        .ok_or_else(|| PyValueError::new_err("Worker requires a location"))?
        .extract()?;
    let checkout = serde_json::from_str(payload)
        .map_err(|_| PyValueError::new_err("Invalid worker checkout"))?;
    let (project, interpreter, package) = prepare(py, &location, &checkout)?;
    let index = argv
        .iter()
        .position(|arg| {
            sqlbuild_cli::launcher::constants::PROJECT_DIR_OPTIONS.contains(&arg.as_str())
        })
        .ok_or_else(|| PyValueError::new_err("Worker requires a project directory"))?;
    let root = argv
        .get_mut(index + 1)
        .ok_or_else(|| PyValueError::new_err("Missing worker directory"))?;
    os.getattr("environ")?.set_item(
        sqlbuild_core::process_environment::constants::PROJECT_STATE_DIR_VARIABLE,
        root.as_str(),
    )?;
    *root = project.to_string_lossy().into_owned();
    let mut command = vec![
        interpreter.to_string_lossy().into_owned(),
        "-I".into(),
        "-B".into(),
        "-c".into(),
        FROZEN_ENTRY.into(),
        package.to_string_lossy().into_owned(),
    ];
    command.extend(argv);
    os.call_method1("chdir", (project,))?;
    os.call_method1("execv", (interpreter, command))?;
    Err(PyValueError::new_err("Worker interpreter did not start"))
}

pub(crate) fn publish(args: &Bound<'_, PyDict>) -> PyResult<()> {
    let py = args.py();
    if args
        .get_item("snapshot")?
        .is_some_and(|name| !name.is_none() && !name.eq("default").unwrap_or(false))
    {
        return Err(PyValueError::new_err(
            "Named snapshots aren't available for SQLBuild yet. Use --snapshot default.",
        ));
    }
    let mut options = Namespace::default();
    for key in [
        "command",
        "project_dir",
        "location_server_url",
        "location_id",
        "target",
    ] {
        if let Some(value) = args.get_item(key)?
            && !value.is_none()
        {
            options.set(key, Value::Str(value.extract()?));
        }
    }
    options.set(
        "allow_http_login",
        Value::Bool(
            args.get_item("allow_http_login")?
                .is_some_and(|v| v.is_truthy().unwrap_or(false)),
        ),
    );
    let options = resolve_control(LOGIN_HOST, options)?;
    let client = py
        .import("dagnet._native")?
        .getattr("PublicationClient")?
        .call_method1(
            "for_default",
            (
                (text(&options, "location_server_url"), py.None()),
                (text(&options, "location_id"), text(&options, "target")),
                flag(&options, "allow_http_login"),
                (LOGIN_HOST.program, LOGIN_HOST.key_env),
            ),
        )?;
    let root = py
        .import("pathlib")?
        .getattr("Path")?
        .call1((text(&options, "project_dir").unwrap_or_default(),))?
        .call_method0("resolve")?;
    let kwargs = PyDict::new(py);
    kwargs.set_item("root", root)?;
    kwargs.set_item("typed", "default")?;
    kwargs.set_item("layout", layout(py)?)?;
    kwargs.set_item("client", client)?;
    kwargs.set_item("no_browser", args.get_item("login_no_browser")?)?;
    py.import("dagnet.cli.main._publication")?
        .getattr("publish_checkout")?
        .call((), Some(&kwargs))?;
    Ok(())
}

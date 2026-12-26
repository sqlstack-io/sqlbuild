//! The first attached compile input snapshot: target, vars, macros, scopes, models and resources.

use crate::compile_driver::main::setup::attached_inputs::attached_inputs;
use crate::compile_driver::models::InputsRequest;
use pyo3::IntoPyObject;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult, Python};
use pyo3::pyfunction;
use pyo3::types::PyBool;
use pyo3::types::{PyDict, PyTuple};
use sqlbuild_host::entries::models::UserCodeHost;

use crate::compile_attachment::main::build_declaration_scope::build_declaration_scope;
use crate::compile_attachment::main::build_model_inputs::build_model_inputs;
use crate::compile_driver::_helpers::setup::column_waves::infer_targets;
use crate::input_loops::main::attach_checks::attach_checks;
use crate::input_loops::main::attach_held_models::attach_held_models;
use crate::input_loops::main::attach_resources::attach_resources;
use crate::input_loops::main::held_column_targets::held_column_targets;
use dagnet_python::bindings::models::KeywordArguments;
use sqlbuild_python_base::boundary::main::call_with::call_with;
use sqlbuild_python_base::boundary::main::keywords::keywords;
use sqlbuild_python_base::native_host::main::host_entry::host_entry;
use sqlbuild_python_base::native_host::models::Dialect;
use sqlbuild_python_base::native_host::types::Syntax;
use sqlbuild_python_base::records::main::construct::new_record_with::new_record_with;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::replaced::replaced;
use sqlbuild_python_base::records::types::RecordId;
use sqlbuild_python_front::compile_attachment::main::build_effective_connection::build_effective_connection;
use sqlbuild_python_front::compile_attachment::main::build_effective_settings::build_effective_settings;
use sqlbuild_python_front::compile_attachment::main::build_effective_vars::build_effective_vars;
use sqlbuild_python_front::contracts::main::resolve_effective_adapter_name::resolve_effective_adapter_name;
use sqlbuild_python_front::model_config::main::config::run_id::run_id;
use sqlbuild_python_front::render::main::declarations::public_declaration_indexes::public_declaration_indexes;
use sqlbuild_python_front::render::main::declarations::public_model_schema_index::public_model_schema_index;
use sqlbuild_python_front::render::main::expansion::declared_column_catalog::declared_column_catalog;
use sqlbuild_python_front::render::main::expansion::set_column_inference::set_column_inference;
use sqlbuild_python_front::render::models::ColumnInference;
use sqlbuild_python_front::render::types::InferredColumns;
use sqlbuild_python_project::compiled_project::models::NativeCompiledProject;
use sqlbuild_python_project::compiled_views::main::project::compile_inputs_view::compile_inputs_view;
use sqlbuild_python_project::compiled_views::models::NativeModelInput;
use std::collections::HashMap;

const REQUIRED: [&str; 2] = ["discovered_inputs", "adapter_context"];
const OPTIONAL: [&str; 8] = [
    "selected_target",
    "cli_vars",
    "run_id",
    "no_sql_validation",
    "defer_model_sql_validation",
    "external_sql_reference_resolver",
    "resolved_connection",
    "no_cache",
];

/// The effective target, vars, settings and macro context every later stage shares.
struct TargetContext<'py> {
    target_name: Bound<'py, PyAny>,
    target: Bound<'py, PyAny>,
    compile_cache_dir: Bound<'py, PyAny>,
    vars: Bound<'py, PyAny>,
    settings: Bound<'py, PyAny>,
    macro_context: Bound<'py, PyAny>,
}

/// The attached models with the native project that owns them and their declarations.
struct ModelBuild<'py> {
    inputs: Bound<'py, PyAny>,
    native_project: Bound<'py, PyAny>,
    enums: Bound<'py, PyAny>,
    constants: Bound<'py, PyAny>,
    context: Bound<'py, PyAny>,
}

/// Render the held models in waves, given the models so far and the attached seeds, functions and sources.
type HeldWaves<'a, 'py> = dyn Fn(
        ModelBuild<'py>,
        (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>),
    ) -> PyResult<ModelBuild<'py>>
    + 'a;

/// `models` with the held models rendered in waves until a wave infers nothing new.
fn render_held_models<'py>(
    models: ModelBuild<'py>,
    macro_context: &Bound<'py, PyAny>,
    (adapter, inference): (&Bound<'py, PyAny>, (bool, bool)),
    provisional: &dyn Fn(&ModelBuild<'py>) -> PyResult<Bound<'py, PyAny>>,
) -> PyResult<ModelBuild<'py>> {
    let mut models: ModelBuild<'py> = models;
    let mut inferred: HashMap<String, InferredColumns> = HashMap::new();
    if !held_column_targets(&models.native_project)?.is_empty() {
        let profile: Bound<'py, PyAny> =
            Dialect::of(adapter)?.syntax_value("expression_inference_profile")?;
        loop {
            let held: Vec<(String, String)> = held_column_targets(&models.native_project)?;
            if held.is_empty() {
                break;
            }
            let targets: Vec<String> = held.iter().map(|(_, target)| target.clone()).collect();
            let found: HashMap<String, InferredColumns> =
                infer_targets(&provisional(&models)?, (&profile, inference), &targets)?;
            let known: usize = inferred.len();
            inferred.extend(found);
            let progressed: bool = inferred.len() > known;
            if !progressed {
                for (target, reason) in waiting_reasons(&held) {
                    inferred.entry(target).or_insert(Err(reason));
                }
            }
            set_column_inference(
                macro_context,
                if progressed {
                    ColumnInference::Holding(inferred.clone())
                } else {
                    ColumnInference::Settled(inferred.clone())
                },
            )?;
            models = with_held_models(models)?;
            if !progressed {
                break;
            }
        }
    }
    set_column_inference(macro_context, ColumnInference::Settled(inferred))?;
    Ok(models)
}

/// `models` with the models the last wave rendered appended to its inputs.
fn with_held_models(models: ModelBuild<'_>) -> PyResult<ModelBuild<'_>> {
    let held: Vec<Bound<'_, NativeModelInput>> = attach_held_models(&models.native_project)?;
    if held.is_empty() {
        return Ok(models);
    }
    let mut inputs: Vec<Bound<'_, PyAny>> = models.inputs.try_iter()?.collect::<PyResult<_>>()?;
    inputs.extend(held.into_iter().map(Bound::into_any));
    Ok(ModelBuild {
        inputs: PyTuple::new(models.inputs.py(), inputs)?.into_any(),
        ..models
    })
}

/// Why each target the held models wait for cannot be inferred once no wave makes progress.
fn waiting_reasons(held: &[(String, String)]) -> Vec<(String, String)> {
    let waits: HashMap<&str, &str> = held
        .iter()
        .map(|(model, target)| (model.as_str(), target.as_str()))
        .collect();
    held.iter()
        .map(|(_, target)| {
            let mut chain: Vec<&str> = vec![target.as_str()];
            while let Some(next) = waits.get(chain[chain.len() - 1]) {
                let repeats: bool = chain.contains(next);
                chain.push(next);
                if repeats {
                    break;
                }
            }
            let reason: String = if chain.len() > 1 {
                format!(
                    "its macros read inferred columns in a cycle: {}",
                    chain.join(" -> ")
                )
            } else {
                "a model upstream of it waits for inferred columns that cannot be inferred"
                    .to_owned()
            };
            (target.clone(), reason)
        })
        .collect()
}

/// Seeds, functions and sources, and `(tests, scenarios, audits, diagnostics)` as attached.
struct AttachedResources<'py> {
    seeds: Bound<'py, PyAny>,
    functions: Bound<'py, PyAny>,
    sources: Bound<'py, PyAny>,
    checks: Bound<'py, PyAny>,
}

/// Attach discovered metadata into the first compile input snapshot.
#[pyfunction]
#[pyo3(signature = (**options))]
pub(crate) fn build_compile_inputs<'py>(
    py: Python<'py>,
    options: Option<Bound<'py, PyDict>>,
) -> PyResult<Bound<'py, PyAny>> {
    let arguments: KeywordArguments<'py> =
        KeywordArguments::read(py, "build_compile_inputs", options, (&REQUIRED, &OPTIONAL))?;
    attached_inputs(py, &InputsRequest::read(&arguments)?)
}

/// The undecorated `build_compile_inputs`; source and function macros read declarations only.
pub(crate) fn compile_inputs<'py>(
    py: Python<'py>,
    request: &InputsRequest,
) -> PyResult<Bound<'py, PyAny>> {
    let discovered: Bound<'py, PyAny> = request.discovered_inputs.bind(py).clone();
    let adapter_context: Bound<'py, PyAny> = request.adapter_context.bind(py).clone();
    let target: TargetContext<'py> = target_context(request, &discovered, &adapter_context)?;
    let run_id: Bound<'py, PyAny> = run_id(&request.run_id.as_deref().into_pyobject(py)?)?;
    let loaded_macros: Bound<'py, PyAny> = host_entry(py, UserCodeHost::LoadProjectMacros)?
        .call1((native_field(&discovered, "macro_files")?,))?;
    let syntax: Bound<'py, PyAny> = native_field(&adapter_context, "sql_lexical_syntax")?;
    let declaration_scope: Bound<'py, PyAny> = build_declaration_scope(
        &discovered,
        &loaded_macros,
        &syntax,
        Some(target.compile_cache_dir.clone()),
    )?;
    let value_renderer: Bound<'py, PyAny> = native_field(&adapter_context, "value_renderer")?;
    let model_context: Bound<'py, PyAny> = new_record_with(
        py,
        RecordId::ModelInputBuildContext,
        &[
            ("effective_vars", target.vars.clone()),
            ("effective_settings", target.settings.clone()),
            ("target_config", target.target.clone()),
            ("effective_target_name", target.target_name.clone()),
            ("run_id", run_id.clone()),
            ("macro_context", target.macro_context.clone()),
            (
                "loaded_macros",
                native_field(&declaration_scope, "loaded_macros")?,
            ),
            ("value_renderer", value_renderer.clone()),
            (
                "collection_rendering",
                native_field(&adapter_context, "collection_rendering")?,
            ),
            ("sql_lexical_syntax", syntax.clone()),
            (
                "declaration_resolver",
                native_field(&declaration_scope, "resolver")?,
            ),
            (
                "sql_analysis_dialect",
                native_field(&adapter_context, "sql_analysis_dialect")?,
            ),
        ],
    )?;
    set_column_inference(
        &target.macro_context,
        ColumnInference::Holding(HashMap::new()),
    )?;
    let models: ModelBuild<'py> = model_build(
        request,
        &discovered,
        (&model_context, &target.compile_cache_dir),
    )?;
    set_column_inference(
        &target.macro_context,
        ColumnInference::Settled(HashMap::new()),
    )?;
    let connection: Bound<'py, PyAny> = effective_connection(request, &discovered, &target)?;
    let fields = |models: &ModelBuild<'py>,
                  (seeds, functions, sources): (
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
        &Bound<'py, PyAny>,
    ),
                  checks: Option<&Bound<'py, PyAny>>|
     -> PyResult<Bound<'py, PyDict>> {
        let check: &dyn Fn(usize) -> PyResult<Bound<'py, PyAny>> = &|index: usize| match checks {
            Some(checks) => checks.get_item(index),
            None => Ok(PyTuple::empty(py).into_any()),
        };
        keywords(
            py,
            &[
                (
                    "project_config",
                    native_field(&discovered, "project_config")?,
                ),
                ("local_config", native_field(&discovered, "local_config")?),
                ("discovered_inputs", discovered.clone()),
                ("sql_lexical_syntax", syntax.clone()),
                ("run_id", run_id.clone()),
                ("effective_target_name", target.target_name.clone()),
                ("effective_target", target.target.clone()),
                ("compile_cache_dir", target.compile_cache_dir.clone()),
                ("effective_connection", connection.clone()),
                ("effective_settings", target.settings.clone()),
                (
                    "no_sql_validation",
                    PyBool::new(py, request.no_sql_validation)
                        .to_owned()
                        .into_any(),
                ),
                (
                    "local_database_path_key",
                    native_field(&value_renderer, "local_database_path_key")?,
                ),
                ("effective_vars", target.vars.clone()),
                ("macro_context", target.macro_context.clone()),
                (
                    "loaded_macros",
                    native_field(&declaration_scope, "loaded_macros")?,
                ),
                ("public_enums", models.enums.clone()),
                ("public_constants", models.constants.clone()),
                ("model_inputs", models.inputs.clone()),
                ("seed_inputs", seeds.clone()),
                ("source_inputs", sources.clone()),
                ("sql_function_inputs", functions.clone()),
                ("test_inputs", check(0)?),
                ("scenario_inputs", check(1)?),
                ("audit_inputs", check(2)?),
                ("diagnostics", check(3)?),
                (
                    "external_sql_reference_resolver",
                    request.external_sql_reference_resolver.bind(py).clone(),
                ),
                ("scope_index", native_field(&declaration_scope, "index")?),
                ("declaration_scope", declaration_scope.clone()),
            ],
        )
    };
    let waves = |models: ModelBuild<'py>,
                 resources: (&Bound<'py, PyAny>, &Bound<'py, PyAny>, &Bound<'py, PyAny>)|
     -> PyResult<ModelBuild<'py>> {
        render_held_models(
            models,
            &target.macro_context,
            (
                &native_field(&adapter_context, "value_renderer")?,
                (
                    request.rich_column_lineage,
                    request.infer_unvalidated_columns,
                ),
            ),
            &|models: &ModelBuild<'py>| {
                compile_inputs_view(
                    &fields(models, resources, None)?,
                    Some(models.native_project.clone().cast_into()?),
                )
            },
        )
    };
    let (attached, models): (AttachedResources<'py>, ModelBuild<'py>) = attached_resources(
        request,
        &adapter_context,
        (&discovered, &declaration_scope),
        (models, &waves),
    )?;
    let resources = (&attached.seeds, &attached.functions, &attached.sources);
    compile_inputs_view(
        &fields(&models, resources, Some(&attached.checks))?,
        Some(models.native_project.clone().cast_into()?),
    )
}

/// The selected target with the macro call store, and the effective vars, settings and macro context.
fn target_context<'py>(
    request: &InputsRequest,
    discovered: &Bound<'py, PyAny>,
    adapter_context: &Bound<'py, PyAny>,
) -> PyResult<TargetContext<'py>> {
    let py: Python<'py> = discovered.py();
    let selected: Bound<'py, PyAny> = call_with(
        &host_entry(py, UserCodeHost::TargetContextWithMacroCallStore)?,
        &[
            ("discovered_inputs", discovered.clone()),
            (
                "selected_target",
                request.selected_target.as_deref().into_pyobject(py)?,
            ),
            (
                "no_cache",
                PyBool::new(py, request.no_cache).to_owned().into_any(),
            ),
        ],
    )?;
    let target_name: Bound<'py, PyAny> = selected.get_item(0)?;
    let target: Bound<'py, PyAny> = selected.get_item(1)?;
    let project_config: Bound<'py, PyAny> = native_field(discovered, "project_config")?;
    let local_config: Bound<'py, PyAny> = native_field(discovered, "local_config")?;
    let cli_vars: Bound<'py, PyAny> = request.cli_vars.bind(py).clone();
    let cli_vars: Bound<'py, PyAny> = if cli_vars.is_none() {
        PyDict::new(py).into_any()
    } else {
        cli_vars
    };
    let vars: Bound<'py, PyAny> = build_effective_vars(
        &project_config.clone(),
        &local_config.clone(),
        &target.clone(),
        &cli_vars,
    )?;
    let settings: Bound<'py, PyAny> =
        build_effective_settings(&project_config.clone(), &local_config.clone())?;
    let adapter_name: Bound<'py, PyAny> =
        resolve_effective_adapter_name(&project_config.clone(), &local_config)?;
    let macro_context: Bound<'py, PyAny> = new_record_with(
        py,
        RecordId::MacroContext,
        &[
            ("adapter_name", adapter_name),
            (
                "sql_analysis_enabled",
                native_field(&settings, "sql_analysis")?,
            ),
            ("target_name", target_name.clone()),
            ("vars", vars.clone()),
            (
                "_value_renderer",
                native_field(adapter_context, "value_renderer")?,
            ),
            (
                "_collection_rendering",
                native_field(adapter_context, "collection_rendering")?,
            ),
            (
                "_lexical_syntax",
                native_field(adapter_context, "sql_lexical_syntax")?,
            ),
            (
                "_enforce_explicit_references",
                native_field(&project_config, "references")?.getattr("enforce_explicit")?,
            ),
            (
                "_column_catalog",
                declared_column_catalog(discovered)?
                    .into_bound(py)
                    .into_any(),
            ),
        ],
    )?;
    Ok(TargetContext {
        target_name,
        target,
        compile_cache_dir: selected.get_item(2)?,
        vars,
        settings,
        macro_context,
    })
}

/// `_build_models_with_declarations`: attach every model with the public declaration indexes.
fn model_build<'py>(
    request: &InputsRequest,
    discovered: &Bound<'py, PyAny>,
    (context, compile_cache_dir): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<ModelBuild<'py>> {
    let py: Python<'py> = discovered.py();
    let (enums, constants) = public_declaration_indexes(discovered.clone())?;
    let (enums, constants): (Bound<'py, PyAny>, Bound<'py, PyAny>) =
        (enums.into_any(), constants.into_any());
    let schemas: Bound<'py, PyAny> = public_model_schema_index(discovered.clone())?.into_any();
    let native_project: Bound<'py, PyAny> =
        Bound::new(py, NativeCompiledProject::default())?.into_any();
    let model_context: Bound<'py, PyAny> = replaced(
        context,
        &[
            ("public_enums", enums.clone()),
            ("public_constants", constants.clone()),
            ("public_model_schemas", schemas),
        ],
    )?;
    let inputs: Bound<'py, PyAny> = build_model_inputs(
        (discovered, &model_context, &native_project),
        (
            &PyBool::new(py, request.no_sql_validation)
                .to_owned()
                .into_any(),
            &PyBool::new(py, request.defer_model_sql_validation)
                .to_owned()
                .into_any(),
        ),
        (
            request.external_sql_reference_resolver.bind(py),
            compile_cache_dir,
        ),
    )?
    .into_any();
    let context: Bound<'py, PyAny> = replaced(
        context,
        &[
            ("public_enums", enums.clone()),
            ("public_constants", constants.clone()),
        ],
    )?;
    Ok(ModelBuild {
        inputs,
        native_project,
        enums,
        constants,
        context,
    })
}

/// The seeds, functions, sources and checks attached to the models.
fn attached_resources<'py>(
    request: &InputsRequest,
    adapter_context: &Bound<'py, PyAny>,
    (discovered, declaration_scope): (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
    (models, waves): (ModelBuild<'py>, &HeldWaves<'_, 'py>),
) -> PyResult<(AttachedResources<'py>, ModelBuild<'py>)> {
    let py: Python<'py> = discovered.py();
    let context: &Bound<'py, PyAny> = &models.context.clone();
    let settings: Bound<'py, PyAny> = native_field(context, "effective_settings")?;
    let resources: Bound<'py, PyAny> = attach_resources(
        (
            discovered,
            &models.native_project,
            &PyTuple::new(
                py,
                [
                    settings.clone(),
                    native_field(context, "target_config")?,
                    native_field(context, "macro_context")?.getattr("adapter_name")?,
                ],
            )?
            .into_any(),
        ),
        &PyTuple::new(
            py,
            [
                native_field(context, "run_id")?,
                native_field(context, "effective_target_name")?,
            ],
        )?
        .into_any(),
        (
            &PyBool::new(py, request.no_sql_validation)
                .to_owned()
                .into_any(),
            &native_field(
                adapter_context,
                "python_functions_inherit_default_namespace",
            )?,
        ),
    )?
    .into_any();
    let sources: Bound<'py, PyAny> = resources.get_item(2)?;
    let models: ModelBuild<'py> = waves(
        models,
        (&resources.get_item(0)?, &resources.get_item(1)?, &sources),
    )?;
    let checks: Bound<'py, PyAny> = attach_checks(
        (
            discovered,
            &models.native_project,
            &PyTuple::new(
                py,
                [
                    settings,
                    native_field(adapter_context, "value_renderer")?,
                    native_field(context, "sql_lexical_syntax")?,
                ],
            )?
            .into_any(),
        ),
        (
            &native_field(declaration_scope, "sql_test_scans")?,
            &sources,
        ),
    )?
    .into_any();
    Ok((
        AttachedResources {
            seeds: resources.get_item(0)?,
            functions: resources.get_item(1)?,
            sources,
            checks,
        },
        models,
    ))
}

/// The resolved connection when given, otherwise the configured one for the target.
fn effective_connection<'py>(
    request: &InputsRequest,
    discovered: &Bound<'py, PyAny>,
    target: &TargetContext<'py>,
) -> PyResult<Bound<'py, PyAny>> {
    let resolved: Bound<'py, PyAny> = request.resolved_connection.bind(discovered.py()).clone();
    if !resolved.is_none() {
        return Ok(resolved);
    }
    build_effective_connection(
        &native_field(discovered, "project_config")?,
        &native_field(discovered, "local_config")?,
        &target.target.clone(),
        &target.vars.clone(),
    )
}

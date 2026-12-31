//! `build_project_audit_inputs`: singular and attached generic audits attached natively.

use crate::input_loops::models::AttachmentOwner;
use sqlbuild_python_base::boundary::main::text_item::text_item;
use std::collections::{BTreeMap, HashMap};

use dagnet_core::json::models::JsonValue;
use pyo3::prelude::{Bound, Py, PyAny, PyAnyMethods, PyErr, PyResult, Python};
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyBool, PyDict, PyDictMethods, PyString, PyTuple, PyTupleMethods};
use sqlbuild_analysis::compiled_project::main::merge_call_site_references::merge_call_site_references;
use sqlbuild_analysis::compiled_project::models::SchemaColumnFact;
use sqlbuild_attachments::audits::main::attached_model_reference_error::attached_model_reference_error;
use sqlbuild_attachments::audits::main::audit_reference_error::audit_reference_error;
use sqlbuild_attachments::audits::main::key_audit_name::key_audit_name;
use sqlbuild_attachments::audits::main::render_attached_audit::render_attached_audit;
use sqlbuild_attachments::audits::main::resolve_audit_policies::resolve_audit_policies;
use sqlbuild_attachments::audits::main::singular_audit_resources::singular_audit_resources;
use sqlbuild_attachments::audits::models::{
    ArgumentValue, AuditAttachment, AuditRendering, PolicySource, SingularAuditResources,
};
use sqlbuild_attachments::cursor_intrinsics::main::intrinsic_free::intrinsic_free;
use sqlbuild_attachments::cursor_intrinsics::models::IntrinsicCheck;
use sqlbuild_attachments::functions::models::KnownResources;
use sqlbuild_model_config::errors::ConfigError;
use sqlbuild_model_config::header_metadata::main::parse_measurement_policy::parse_measurement_policy;
use sqlbuild_sqltext::sql_references::models::SqlReference;

use crate::input_loops::_helpers::model::model_loop::LoopContext;
use crate::input_loops::_helpers::model::model_loop::compile_error;
use crate::input_loops::_helpers::model::model_loop::helped_compile_error;
use crate::input_loops::_helpers::model::model_loop_calls::origin_references;
use crate::input_loops::_helpers::model::model_loop_inputs::reference_row;
use crate::input_loops::_helpers::model_loop::model_loop_named::AUDIT_DECLARATION;
use crate::input_loops::_helpers::model_loop::model_loop_named::resource_named_usages;
use crate::input_loops::_helpers::resources::source_loop::AuthoredExpansion;
use crate::input_loops::_helpers::resources::source_loop::expanded_authored_sql;
use crate::input_loops::_helpers::resources::source_loop::file_declarations;
use crate::input_loops::models::NativeModelLoop;
use sqlbuild_project::models::AttachedTarget;
use sqlbuild_project::models::ReferenceRow;
use sqlbuild_python_base::compile_context::main::delta::record_source_reads::record_source_reads;
use sqlbuild_python_base::records::main::construct::new_error_with_fields::new_error_with_fields;
use sqlbuild_python_base::records::main::construct::new_record::new_record;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::types::{ErrorId, RecordId};
use sqlbuild_python_front::model_config::main::headers::thresholds::thresholds;
use sqlbuild_python_front::model_config::models::HeaderColumns;
use sqlbuild_python_front::model_config::models::NativeModelValidator;
use sqlbuild_python_front::model_config::models::PyNode;
use sqlbuild_python_front::model_config::models::{AuditInstance, HeaderAudits};
use sqlbuild_python_project::compiled_project::models::AuditBlockRow;
use sqlbuild_python_project::compiled_project::models::AuditFileRow;
use sqlbuild_python_project::compiled_project::models::AuditSettings;
use sqlbuild_python_project::resource_views::models::AuditHandles;
use sqlbuild_python_project::resource_views::types::AttachedAudit;
use std::path::PathBuf;

const THRESHOLDS_KEY: &str = "thresholds";
const MINIMUM_SAMPLES_KEY: &str = "minimum_samples";
const MEASUREMENT_HEADER_KEYS: [&str; 2] = [THRESHOLDS_KEY, MINIMUM_SAMPLES_KEY];
const STANDALONE_MEASUREMENT_LABEL: &str = "standalone measurement audit";
const SEVERITY_KEY: &str = "severity";
const RUN_SCOPE_KEY: &str = "run_scope";
const ALWAYS_RUN_KEY: &str = "always_run";
/// Header keys a use of a generic audit sets, with the project setting and an example value for each.
const USE_POLICY_KEYS: [(&str, &str, &str); 2] = [
    (SEVERITY_KEY, "default_audit_severity", "warn"),
    (RUN_SCOPE_KEY, "default_audit_run_scope", "final"),
];
const COLUMN_ARGUMENT: &str = "column";
const RELATION_ARGUMENT: &str = "relation";
const SINGULAR_AUDIT_CODE: &str = "P004";
const RESERVED_NAME_CODE: &str = "P003";
const AUDIT_RESOURCE_TYPE: &str = "audit";
const MODEL_TARGET: &str = "model";
const SOURCE_TARGET: &str = "source";
const SEED_TARGET: &str = "seed";

/// Generic definitions by name: the built-ins and the project's own.
type Definitions<'a> = HashMap<String, Definition<'a>>;

/// One generic definition: its file row and its only block.
struct Definition<'a> {
    file: &'a AuditFileRow,
    block: &'a AuditBlockRow,
    builtin: bool,
    /// SQL resolves declarations in the definition's scope, independent of the attachment owner.
    declarations: PyOnceLock<Py<PyAny>>,
}

/// Every singular audit, then each owner's attached audits.
pub(crate) fn attached_audits<'py>(
    model_loop: &NativeModelLoop,
    context: &LoopContext<'_, 'py>,
    inputs: (&[AuditFileRow], Vec<AttachmentOwner<'py>>),
    settings: &AuditSettings,
) -> PyResult<Vec<AttachedAudit>> {
    let (files, owners) = inputs;
    let definitions: Definitions<'_> = generic_definitions(context, files, &settings.builtins)?;
    let scope = AuditScope {
        model_loop,
        context,
        settings,
    };
    let mut audits: Vec<AttachedAudit> = Vec::new();
    for file in files.iter().filter(|file| !file.generic) {
        for block in &file.blocks {
            audits.push(scope.singular(file, block)?);
        }
    }
    for owner in &owners {
        for (owner_file, column, instance) in &owner.instances {
            audits.push(scope.attached(
                &definitions,
                owner,
                (owner_file, column.as_deref()),
                instance,
            )?);
        }
    }
    Ok(audits)
}

/// The built-in and project generic definitions; a project one may not reuse a built-in's name.
fn generic_definitions<'a>(
    context: &LoopContext<'_, '_>,
    files: &'a [AuditFileRow],
    builtins: &'a [AuditFileRow],
) -> PyResult<Definitions<'a>> {
    let py: Python<'_> = context.host.py();
    let mut project: BTreeMap<String, Definition<'a>> = BTreeMap::new();
    for file in files.iter().filter(|file| file.generic) {
        let [block] = file.blocks.as_slice() else {
            let message: String = format!(
                "Generic audit definition {} must contain exactly one AUDIT block",
                file.relative_path
            );
            return Err(compile_error(context.classes, &message, None));
        };
        let header: &Bound<'_, PyDict> = block.header.bind(py);
        if block.measurement
            && (header.contains(MEASUREMENT_HEADER_KEYS[0])?
                || header.contains(MEASUREMENT_HEADER_KEYS[1])?)
        {
            let message: String = format!(
                "Generic measurement audit definition {} must not define thresholds or \
                 minimum_samples in its AUDIT header; attachment owns policy",
                file.relative_path
            );
            return Err(compile_error(context.classes, &message, None));
        }
        for (key, setting, example) in USE_POLICY_KEYS {
            if header.contains(key)? {
                let message: String = format!(
                    "Generic audit definition {} sets {key} in its AUDIT header, where it has no \
                     effect",
                    file.relative_path
                );
                let help: String = if block.measurement && key == SEVERITY_KEY {
                    "remove it: a measurement audit's severity comes from the thresholds where \
                     it is used"
                        .to_owned()
                } else {
                    format!(
                        "set it where the audit is used, as in `audits [{} ({key} {example})]`, \
                         or for every audit with `{setting}` under `[settings]`",
                        file.stem
                    )
                };
                return Err(helped_compile_error(context.classes, &message, Some(&help)));
            }
        }
        if let Some(existing) = project.get(&file.stem) {
            let message: String = format!(
                "Duplicate generic audit definition found for '{}' in {} and {}",
                file.stem, existing.file.relative_path, file.relative_path
            );
            return Err(compile_error(context.classes, &message, None));
        }
        project.insert(
            file.stem.clone(),
            Definition {
                file,
                block,
                builtin: false,
                declarations: PyOnceLock::new(),
            },
        );
    }
    let mut definitions: Definitions<'a> = HashMap::new();
    for builtin in builtins {
        if let Some(block) = builtin.blocks.first() {
            definitions.insert(
                builtin.stem.clone(),
                Definition {
                    file: builtin,
                    block,
                    builtin: true,
                    declarations: PyOnceLock::new(),
                },
            );
        }
    }
    for (name, definition) in project {
        if definitions.contains_key(&name) {
            let message: String = format!(
                "{} defines generic audit '{name}', which is a built-in audit name; rename the \
                 file to give the audit its own name",
                definition.file.relative_path
            );
            return Err(reserved_name_error(
                context,
                &message,
                &definition.file.relative_path,
            )?);
        }
        definitions.insert(name, definition);
    }
    Ok(definitions)
}

/// The P003 error for a project audit reusing a built-in name, located at the audit's file.
fn reserved_name_error(
    context: &LoopContext<'_, '_>,
    message: &str,
    relative_path: &str,
) -> PyResult<PyErr> {
    let py: Python<'_> = context.host.py();
    let location: Bound<'_, PyAny> = new_record(
        py,
        RecordId::SourceLocation,
        (PathBuf::from(relative_path), 1, 1),
        None,
    )?;
    Ok(new_error_with_fields(
        py,
        ErrorId::CompileInput,
        (message, Some(RESERVED_NAME_CODE), None),
        &[("location", location)],
    ))
}

/// The loop, its context and the settings each audit is attached with.
struct AuditScope<'a, 'py> {
    model_loop: &'a NativeModelLoop,
    context: &'a LoopContext<'a, 'py>,
    settings: &'a AuditSettings,
}

/// An audit's expanded SQL bodies, references and usages.
struct ExpandedAudit<'py> {
    sql_body: String,
    evidence_sql: Option<String>,
    references: Vec<ReferenceRow>,
    usages: Vec<Bound<'py, PyAny>>,
}

impl<'py> AuditScope<'_, 'py> {
    /// One singular audit block, as `_build_singular_audit_inputs` builds it.
    fn singular(&self, file: &AuditFileRow, block: &AuditBlockRow) -> PyResult<AttachedAudit> {
        let py: Python<'py> = self.context.host.py();
        let AuditFileRow {
            relative_path,
            stem,
            file: audit_file,
            ..
        } = file;
        let AuditBlockRow {
            block: audit_block,
            name: block_name,
            sql_body,
            evidence_sql,
            measurement,
            header,
        } = block;
        let audit_name: String = block_name.clone().unwrap_or_else(|| stem.clone());
        let identity: Bound<'py, PyAny> = self
            .settings
            .declaration_identity
            .bind(py)
            .call1((self.settings.singular_kind.bind(py), &audit_name))?;
        let label: String = format!("Audit '{audit_name}'");
        let declarations = file_declarations(self.context, &file.file_path, &identity)?;
        let expanded: ExpandedAudit<'py> = self.expanded(
            file,
            (sql_body, evidence_sql.as_deref()),
            &declarations,
            &label,
        )?;
        let calls: Vec<(&str, &str)> = reference_calls(&expanded.references);
        self.checked_references(relative_path, &calls, None)?;
        let resources: SingularAuditResources = singular_audit_resources(&calls);
        if let Some((message, help)) = &resources.problem {
            self.report_not_cross_resource(relative_path, &audit_name, (message, help))?;
        }
        let header: &Bound<'py, PyDict> = header.bind(py);
        let severity: Option<String> = text_item(header, SEVERITY_KEY)?;
        let run_scope: Option<String> = text_item(header, RUN_SCOPE_KEY)?;
        let always_run: bool = match header.get_item(ALWAYS_RUN_KEY)? {
            Some(value) => value
                .cast::<PyBool>()
                .is_ok_and(pyo3::types::PyBoolMethods::is_true),
            None => false,
        };
        let (thresholds, minimum_samples) = self.measurement_policy(header, relative_path)?;
        let (severity, run_scope) = if *measurement {
            if severity.is_some() {
                let message: String = format!(
                    "{relative_path}: measurement audits must not define severity; severity \
                     derives from thresholds"
                );
                return Err(compile_error(self.context.classes, &message, None));
            }
            if thresholds.is_none() {
                let message: String = format!(
                    "{relative_path}: standalone measurement audit must define thresholds in its \
                     AUDIT header"
                );
                return Err(compile_error(self.context.classes, &message, None));
            }
            let severity: &'static str = if native_field(&thresholds, "error")?.is_none() {
                "warn"
            } else {
                "error"
            };
            (
                severity,
                self.policies(None, relative_path, run_scope.as_deref())?.1,
            )
        } else {
            self.policies(
                Some(severity.as_deref()),
                relative_path,
                run_scope.as_deref(),
            )?
        };
        let mut usages: Vec<Bound<'py, PyAny>> = expanded.usages;
        let resource_kinds: &Bound<'py, PyDict> = self.settings.resource_kinds.bind(py);
        for (kind, name) in &resources.resources {
            let kind: Bound<'py, PyAny> = resource_kinds
                .get_item(kind)?
                .ok_or_else(|| compile_error(self.context.classes, kind, None))?;
            let resource: Bound<'py, PyAny> = self
                .context
                .classes
                .visibility
                .resource_identity
                .call1((kind, name))?;
            let fields: Bound<'py, PyDict> = PyDict::new(py);
            fields.set_item("consumer", resource)?;
            fields.set_item("declaration", &identity)?;
            usages.push(self.context.classes.usage_record.call((), Some(&fields))?);
        }
        Ok(AttachedAudit {
            definition_name: audit_name,
            sql_body: expanded.sql_body,
            measurement: *measurement,
            evidence_sql: expanded.evidence_sql,
            references: expanded.references,
            target: None,
            severity,
            run_scope,
            always_run,
            name: None,
            description: None,
            meta: None,
            host: AuditHandles {
                audit_file: audit_file.clone_ref(py),
                audit_block: audit_block.clone_ref(py),
                thresholds: thresholds.unbind(),
                minimum_samples: minimum_samples.unbind(),
                evidence_limit: py.None(),
                usages: PyTuple::new(py, usages)?.unbind(),
            },
        })
    }

    /// The instance's `meta` as JSON, or `None`; a value JSON cannot carry fails the compile.
    fn meta(&self, instance: &AuditInstance<'py>, label: &str) -> PyResult<Option<JsonValue>> {
        if !instance.meta_present()? {
            return Ok(None);
        }
        match instance.meta()? {
            Some(value) => Ok(Some(value)),
            None => {
                let message: String = format!("{label}: 'meta' must be a mapping of JSON values");
                Err(compile_error(self.context.classes, &message, None))
            }
        }
    }

    /// One attached generic audit instance, as `build_attached_audit_input` builds it.
    fn attached(
        &self,
        definitions: &HashMap<String, Definition<'_>>,
        owner: &AttachmentOwner<'py>,
        attachment: (&str, Option<&str>),
        instance: &AuditInstance<'py>,
    ) -> PyResult<AttachedAudit> {
        let py: Python<'py> = self.context.host.py();
        let (owner_file, column) = attachment;
        let definition_name: String = instance.field("definition_name")?.extract()?;
        let Some(definition) = definitions.get(&definition_name) else {
            let message: String =
                format!("{owner_file} references unknown generic audit '{definition_name}'");
            return Err(compile_error(self.context.classes, &message, None));
        };
        let consumer: Bound<'py, PyAny> =
            self.context.classes.visibility.resource_identity.call1((
                self.settings.resource_kinds.bind(py).get_item(owner.kind)?,
                &owner.name,
            ))?;
        let mut usages: Vec<Bound<'py, PyAny>> = resource_named_usages(
            self.context,
            (&AUDIT_DECLARATION, &definition_name),
            &consumer,
            (owner.kind, &owner.name, &owner.path),
        )?;
        let (has_thresholds, threshold_error) = instance.threshold_policy()?;
        let minimum_samples = instance.field("minimum_samples")?;
        let instance_severity: Option<String> = instance.field("severity")?.extract()?;
        let label: String = format!("{owner_file} audit '{definition_name}'");
        let measurement: bool = definition.block.measurement;
        if measurement {
            if instance_severity.is_some() {
                let message: String = format!(
                    "{label}: measurement audit attachments must not define severity; severity \
                     derives from thresholds"
                );
                return Err(compile_error(self.context.classes, &message, None));
            }
            if !has_thresholds {
                let message: String = format!(
                    "{label}: measurement audit attachments must define at least one threshold"
                );
                return Err(compile_error(self.context.classes, &message, None));
            }
        } else if has_thresholds || !minimum_samples.is_none() {
            let message: String = format!(
                "{label}: thresholds and minimum_samples are only valid for measurement audits"
            );
            return Err(compile_error(self.context.classes, &message, None));
        }
        let mut implicit: Vec<(String, String)> = vec![
            (owner.kind.to_owned(), owner.name.clone()),
            (RELATION_ARGUMENT.to_owned(), owner.relation.clone()),
        ];
        if let Some(column) = column {
            implicit.push((COLUMN_ARGUMENT.to_owned(), column.to_owned()));
        }
        let explicit: Vec<(String, ArgumentValue)> = instance.arguments()?;
        let rendering: AuditRendering = render_attached_audit(
            &AuditAttachment {
                owner_label: owner_file.to_owned(),
                definition_name: definition_name.clone(),
                definition_path: (!definition.builtin)
                    .then(|| definition.file.relative_path.clone()),
                sql_body: definition.block.sql_body.clone(),
                evidence_sql: definition.block.evidence_sql.clone(),
                implicit_arguments: implicit,
                explicit_arguments: explicit.clone(),
                has_thresholds,
                threshold_error,
                instance_severity,
                default_severity: self.settings.default_severity.clone(),
                instance_run_scope: instance.field("run_scope")?.extract()?,
                default_run_scope: self.settings.default_run_scope.clone(),
            },
            Some(&self.model_loop.syntax),
        );
        let rendered = match rendering {
            AuditRendering::Failed(message) => {
                return Err(compile_error(self.context.classes, &message, None));
            }
            AuditRendering::Rendered(rendered) => rendered,
        };
        let declarations = definition.declarations.get_or_try_init(py, || {
            let identity = self
                .settings
                .declaration_identity
                .bind(py)
                .call1((self.settings.audit_kind.bind(py), &definition_name))?;
            file_declarations(self.context, &definition.file.file_path, &identity)
                .map(Bound::unbind)
        })?;
        let expanded: ExpandedAudit<'py> = self.expanded(
            definition.file,
            (&rendered.sql_body, rendered.evidence_sql.as_deref()),
            declarations.bind(py),
            &format!("Audit '{definition_name}'"),
        )?;
        let calls: Vec<(&str, &str)> = reference_calls(&expanded.references);
        let local = (definition.builtin
            && owner.kind == SOURCE_TARGET
            && calls
                .iter()
                .all(|&(kind, name)| kind == SOURCE_TARGET && name == owner.name))
        .then_some(owner.name.as_str());
        self.checked_references(&definition.file.relative_path, &calls, local)?;
        let (severity, source) = rendered
            .policies
            .map_err(|message| compile_error(self.context.classes, &message, None))?;
        let run_scope: String = match source {
            PolicySource::Instance => instance.field("run_scope")?.extract()?,
            PolicySource::Default => self.settings.default_run_scope.clone().unwrap_or_default(),
            PolicySource::Fallback => "delta_and_final".to_owned(),
        };
        if let Some(message) =
            attached_model_reference_error(&label, (owner.kind, &owner.name), &calls)
        {
            return Err(compile_error(self.context.classes, &message, None));
        }
        usages.extend(expanded.usages);
        let evidence_limit: Py<PyAny> = instance.field("evidence_limit")?.unbind();
        let always_run: bool = instance.field(ALWAYS_RUN_KEY)?.is_truthy()?;
        let usages: Py<PyTuple> = PyTuple::new(py, usages)?.unbind();
        let name: Option<String> = match instance.field("name")?.extract()? {
            Some(name) => Some(name),
            None => key_audit_name((&definition_name, definition.builtin), &explicit),
        };
        let description: Option<String> = instance.field("description")?.extract()?;
        let meta: Option<JsonValue> = self.meta(instance, &label)?;
        Ok(AttachedAudit {
            definition_name: definition
                .block
                .name
                .clone()
                .unwrap_or_else(|| definition.file.stem.clone()),
            sql_body: expanded.sql_body,
            measurement,
            evidence_sql: expanded.evidence_sql,
            references: expanded.references,
            target: Some(AttachedTarget {
                kind: owner.kind.to_owned(),
                name: owner.name.clone(),
                column: column.map(str::to_owned),
            }),
            severity,
            run_scope,
            always_run,
            name,
            description,
            meta,
            host: AuditHandles {
                audit_file: definition.file.file.clone_ref(py),
                audit_block: definition.block.block.clone_ref(py),
                thresholds: instance.field("thresholds")?.unbind(),
                minimum_samples: minimum_samples.unbind(),
                evidence_limit,
                usages,
            },
        })
    }

    /// Body and evidence expanded in `file`'s scope, intrinsic-free, with their references.
    fn expanded(
        &self,
        file: &AuditFileRow,
        sql: (&str, Option<&str>),
        declarations: &Bound<'py, PyAny>,
        label: &str,
    ) -> PyResult<ExpandedAudit<'py>> {
        let AuditFileRow {
            file_path,
            relative_path,
            contents,
            ..
        } = file;
        let body: AuthoredExpansion<'py> =
            expanded_authored_sql(self.context, (sql.0, file_path), declarations)?;
        let evidence: Option<AuthoredExpansion<'py>> = sql
            .1
            .map(|evidence| {
                expanded_authored_sql(self.context, (evidence, file_path), declarations)
            })
            .transpose()?;
        self.intrinsic_free(&body.sql, label)?;
        if let Some(evidence) = &evidence {
            self.intrinsic_free(&evidence.sql, &format!("{label} evidence"))?;
        }
        let mut scanned: Vec<ReferenceRow> =
            self.references(&body.sql, (file_path, relative_path, contents))?;
        let mut arguments: Vec<ReferenceRow> = body.argument_references;
        let mut usages: Vec<Bound<'py, PyAny>> = body.usages.iter().collect();
        if let Some(evidence) = &evidence {
            for row in self.references(&evidence.sql, (file_path, relative_path, contents))? {
                if !scanned.contains(&row) {
                    scanned.push(row);
                }
            }
            arguments.extend(evidence.argument_references.iter().cloned());
            usages.extend(evidence.usages.iter());
        }
        Ok(ExpandedAudit {
            sql_body: body.sql,
            evidence_sql: evidence.map(|evidence| evidence.sql),
            references: merge_call_site_references(scanned, arguments),
            usages,
        })
    }

    fn intrinsic_free(&self, sql: &str, label: &str) -> PyResult<()> {
        match intrinsic_free(sql, &self.model_loop.reserved_markers, label) {
            IntrinsicCheck::Free => Ok(()),
            IntrinsicCheck::Rejected(message) => {
                Err(compile_error(self.context.classes, &message, None))
            }
        }
    }

    /// One SQL text's references, reporting rejected calls against the audit file.
    fn references(&self, sql: &str, file: (&str, &str, &str)) -> PyResult<Vec<ReferenceRow>> {
        let references: Vec<SqlReference> =
            origin_references(self.context, &self.model_loop.syntax, sql, file)?;
        let mut rows: Vec<ReferenceRow> = Vec::with_capacity(references.len());
        for row in references.iter().map(reference_row) {
            if !rows.contains(&row) {
                rows.push(row);
            }
        }
        Ok(rows)
    }

    /// `validate_audit_references` against the project's discovered resources.
    fn checked_references(
        &self,
        relative_path: &str,
        calls: &[(&str, &str)],
        local: Option<&str>,
    ) -> PyResult<()> {
        let validator: Bound<'_, NativeModelValidator> = self
            .model_loop
            .validator
            .bind(self.context.host.py())
            .cast()?
            .clone();
        let known: KnownResources<'_> = validator.get().known_resources();
        record_source_reads(
            calls
                .iter()
                .filter(|(kind, name)| *kind == SOURCE_TARGET && Some(*name) != local)
                .map(|(_, name)| *name),
        );
        match audit_reference_error(relative_path, calls, &known) {
            Some(message) => Err(compile_error(self.context.classes, &message, None)),
            None => Ok(()),
        }
    }

    /// The header's `MeasurementThresholds` and authored `minimum_samples`, as Python parses them.
    fn measurement_policy(
        &self,
        header: &Bound<'py, PyDict>,
        relative_path: &str,
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        let py: Python<'py> = header.py();
        let raw =
            |key: &str| -> PyResult<Option<PyNode<'py>>> { Ok(header.get_item(key)?.map(PyNode)) };
        let (thresholds_node, samples_node) = (raw(THRESHOLDS_KEY)?, raw(MINIMUM_SAMPLES_KEY)?);
        let (parsed, minimum_samples) = parse_measurement_policy(
            (thresholds_node.as_ref(), samples_node.as_ref()),
            relative_path,
            STANDALONE_MEASUREMENT_LABEL,
        )
        .map_err(|error| self.config_error(&error))?;
        Ok((
            thresholds(py, self.context.contracts, parsed.as_ref())?,
            minimum_samples.map_or_else(|| py.None().into_bound(py), |node| node.0),
        ))
    }

    /// `CompileInputError` with `error`'s message and help.
    fn config_error(&self, error: &ConfigError) -> PyErr {
        helped_compile_error(self.context.classes, &error.message, error.help.as_deref())
    }

    /// The resolved severity and run scope; a measurement (`None`) severity reads no default.
    fn policies(
        &self,
        severity: Option<Option<&str>>,
        label: &str,
        run_scope: Option<&str>,
    ) -> PyResult<(&'static str, String)> {
        let (instance, default) = match severity {
            Some(instance) => (instance, self.settings.default_severity.as_deref()),
            None => (None, None),
        };
        resolve_audit_policies(
            (instance, default, label),
            (run_scope, self.settings.default_run_scope.as_deref()),
        )
        .map_err(|message| compile_error(self.context.classes, &message, None))
    }

    /// Report P004 for a singular audit that does not read two resources.
    fn report_not_cross_resource(
        &self,
        relative_path: &str,
        audit_name: &str,
        problem: (&str, &str),
    ) -> PyResult<()> {
        let py: Python<'py> = self.context.host.py();
        let (message, help) = problem;
        let fields: Bound<'py, PyDict> = PyDict::new(py);
        fields.set_item("phase", "compile")?;
        fields.set_item("severity", "error")?;
        fields.set_item("code", SINGULAR_AUDIT_CODE)?;
        fields.set_item(
            "message",
            format!("Singular audit '{audit_name}' in {relative_path} {message}"),
        )?;
        fields.set_item("resource_type", AUDIT_RESOURCE_TYPE)?;
        fields.set_item("resource_name", audit_name)?;
        fields.set_item(
            "path",
            self.context.classes.path_class.call1((relative_path,))?,
        )?;
        fields.set_item("help", help)?;
        let diagnostic: Bound<'py, PyAny> = self
            .context
            .classes
            .compiler_diagnostic
            .call((), Some(&fields))?;
        let key: Bound<'py, PyTuple> = PyTuple::new(
            py,
            [
                SINGULAR_AUDIT_CODE,
                &relative_path.replace('\\', "/"),
                audit_name,
            ],
        )?;
        let arguments: Bound<'py, PyDict> = PyDict::new(py);
        arguments.set_item("key", key)?;
        arguments.set_item("diagnostic", diagnostic)?;
        self.context
            .classes
            .report_diagnostic
            .call((), Some(&arguments))?;
        Ok(())
    }
}

fn reference_calls(references: &[ReferenceRow]) -> Vec<(&str, &str)> {
    references
        .iter()
        .map(|ReferenceRow { kind, name, .. }| (kind.as_str(), name.as_str()))
        .collect()
}

/// The attachment owners of every model, source and seed, as the audit loop reads them.
pub(crate) fn model_owner<'py>(
    py: Python<'py>,
    name: String,
    path: String,
    schema: (&HeaderAudits, (&HeaderColumns, &[SchemaColumnFact])),
) -> PyResult<AttachmentOwner<'py>> {
    let (audits, (columns, facts)) = schema;
    let mut instances: Vec<(String, Option<String>, AuditInstance<'py>)> = Vec::new();
    for audit in audits.instances(py) {
        instances.push((path.clone(), explicit_column(&audit)?, audit));
    }
    for (index, fact) in facts.iter().enumerate() {
        if fact.audit_definitions.is_empty() {
            continue;
        }
        let column_owner: &str = fact.location_path.as_deref().unwrap_or(&path);
        for audit in columns.specs[index].audit_instances(py)? {
            let owner_file: String =
                location_path(&audit)?.unwrap_or_else(|| column_owner.to_owned());
            instances.push((owner_file, Some(fact.name.clone()), audit));
        }
    }
    Ok(AttachmentOwner {
        kind: MODEL_TARGET,
        relation: format!("__ref(\"{}\")", name.replace('"', "\"\"")),
        name,
        path,
        instances,
    })
}

/// A source's or seed's attachment owner; source table audits name no explicit column.
pub(crate) fn resource_owner<'py>(
    kind: &'static str,
    name: String,
    paths: (String, String),
    schema: (&Bound<'py, PyAny>, &Bound<'py, PyAny>),
) -> PyResult<AttachmentOwner<'py>> {
    let (path, owner_file) = paths;
    let (audits, columns) = schema;
    let mut instances: Vec<(String, Option<String>, AuditInstance<'py>)> = Vec::new();
    for audit in audits.try_iter()? {
        let audit = AuditInstance::Python(audit?);
        let column: Option<String> = if kind == SEED_TARGET {
            explicit_column(&audit)?
        } else {
            None
        };
        instances.push((owner_file.clone(), column, audit));
    }
    for column in columns.try_iter()? {
        let column: Bound<'py, PyAny> = column?;
        let column_name: String = native_field(&column, "name")?.extract()?;
        for audit in native_field(&column, "audits")?.try_iter()? {
            instances.push((
                owner_file.clone(),
                Some(column_name.clone()),
                AuditInstance::Python(audit?),
            ));
        }
    }
    let function: &str = if kind == SOURCE_TARGET {
        "__source"
    } else {
        "__seed"
    };
    Ok(AttachmentOwner {
        kind,
        relation: format!("{function}(\"{}\")", name.replace('"', "\"\"")),
        name,
        path,
        instances,
    })
}

/// `_explicit_audit_column_name`: the instance's `column` argument when it is a string.
fn explicit_column(audit: &AuditInstance<'_>) -> PyResult<Option<String>> {
    audit
        .argument(COLUMN_ARGUMENT)?
        .filter(|value| value.is_instance_of::<PyString>())
        .map(|value| value.extract())
        .transpose()
}

/// The path of a spec's authored location, if it has one.
fn location_path(spec: &AuditInstance<'_>) -> PyResult<Option<String>> {
    let location = spec.field("location")?;
    if location.is_none() {
        return Ok(None);
    }
    Ok(Some(native_field(&location, "path")?.str()?.to_string()))
}

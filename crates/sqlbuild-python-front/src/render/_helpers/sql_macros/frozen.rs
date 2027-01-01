//! Pure SQL expansion jobs. Python visibility and usage recording stay on the model loop.
use crate::render::_helpers::expansion::macro_expansion::SQL_LANGUAGE;
use crate::render::_helpers::sql_macros::sql_macro_host::{calls_at, is_sql_macro_reference};
use crate::render::models::ConstantRendering;
use crate::render::models::{FrozenMacros, PreparedCalls};
use crate::sqltext::main::declaration_scan::declaration_scan;
use crate::sqltext::models::ScannedReference;
use pyo3::prelude::{Bound, PyAny, PyAnyMethods, PyResult};
use pyo3::types::PyDict;
use pyo3::types::PyDictMethods;
use sqlbuild_analysis::sql_macros::constants::SQL_CALL_PREFIX;
use sqlbuild_analysis::sql_macros::errors::ExpansionFailure;
use sqlbuild_analysis::sql_macros::main::expand_sql_macro_calls::expand_sql_macro_calls;
use sqlbuild_analysis::sql_macros::main::parse_sql_macro::parse_sql_macro;
use sqlbuild_analysis::sql_macros::main::render_inline_collection::render_inline_collection;
use sqlbuild_analysis::sql_macros::main::sql_macro_calls::sql_macro_calls;
use sqlbuild_analysis::sql_macros::models::{
    RenderedDeclarations, SqlMacroCheck, SqlMacroDefinition, TextContext,
};
use sqlbuild_analysis::sql_macros::types::{ConstantShape, SqlMacroHost, SqlMacroScope};
use sqlbuild_cache::digest::main::content_digest::content_digest;
use sqlbuild_core::panics::main::catch_compiler_panic::catch_compiler_panic;
use sqlbuild_python_base::native_threads::main::spawned::spawned;
use sqlbuild_python_base::records::main::fields::field::field as native_field;
use sqlbuild_python_base::records::main::fields::field_text::field_text;
use sqlbuild_python_base::records::main::fields::path_posix::path_posix;
use sqlbuild_sqltext::sql_scan::models::LexicalSyntax;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};

struct FrozenHost<'a> {
    frozen: &'a FrozenMacros,
    uses: RefCell<Vec<(Option<String>, String)>>,
    checks: RefCell<Vec<(SqlMacroCheck, (usize, usize))>>,
}

impl FrozenMacros {
    pub fn read(
        loaded: &Bound<'_, PyDict>,
        renderer: &ConstantRendering,
        syntax: &LexicalSyntax,
    ) -> PyResult<Option<Arc<Self>>> {
        let mut definitions: HashMap<String, (Arc<SqlMacroDefinition>, Arc<str>)> = HashMap::new();
        for (key, value) in loaded.iter() {
            if field_text(&value, "language")? != SQL_LANGUAGE {
                continue;
            }
            let name: String = key.extract()?;
            let path = path_posix(&native_field(&value, "relative_path")?)?;
            let source = field_text(&value, "raw_source")?;
            if source.contains("@@") {
                continue;
            }
            if let Ok(definition) = parse_sql_macro(&name, &path, &source) {
                if definition.parameters.iter().any(|parameter| {
                    parameter
                        .default
                        .as_ref()
                        .is_some_and(|text| text.contains(SQL_CALL_PREFIX))
                }) {
                    continue;
                }
                let (refs, stop) = declaration_scan(&definition.body, Some(syntax));
                if stop.is_some()
                    || refs
                        .iter()
                        .any(|reference| !is_sql_macro_reference(reference.kind))
                {
                    continue;
                }
                definitions.insert(name, (Arc::new(definition), Arc::from(source)));
            }
        }
        if definitions.is_empty() {
            return Ok(None);
        }
        Ok(Some(Arc::new(Self {
            definitions,
            adapter: renderer.adapter_name(loaded.py()),
            dialect: renderer.analysis_dialect(loaded.py())?,
            syntax: syntax.clone(),
        })))
    }

    /// Prepare pure calls, leaving failed jobs and all diagnostics to the serial host.
    pub fn submit(
        self: &Arc<Self>,
        refs: &[ScannedReference],
        model: &str,
        sql: &str,
    ) -> Option<Receiver<Option<PreparedCalls>>> {
        let mut starts: Vec<usize> = Vec::new();
        for reference in refs {
            if is_sql_macro_reference(reference.kind) {
                if !self.definitions.contains_key(&reference.name) {
                    return None;
                }
                starts.push(reference.start);
            }
        }
        if starts.is_empty() {
            return None;
        }
        let frozen = Arc::clone(self);
        let owner = format!("model:{model}");
        let sql = sql.to_owned();
        let (send, receive) = channel();
        spawned(move || {
            let result = catch_compiler_panic(|| Ok(frozen.prepare(&sql, owner, starts)));
            let _ = send.send(result.unwrap_or_default());
        });
        Some(receive)
    }

    fn prepare(
        self: Arc<Self>,
        sql: &str,
        owner: String,
        starts: Vec<usize>,
    ) -> Option<PreparedCalls> {
        let Ok(calls) = sql_macro_calls(sql, Some(&self.syntax)) else {
            return None;
        };
        let selected = calls_at(sql, &calls, &starts);
        if selected.len() != starts.len() {
            return None;
        }
        let host = FrozenHost {
            frozen: &self,
            uses: RefCell::default(),
            checks: RefCell::default(),
        };
        let context = TextContext {
            text: sql,
            scope: &SqlMacroScope::Caller,
            stack: &[],
            owner: &owner,
        };
        let Ok(replacements) = expand_sql_macro_calls(&host, &context, &selected) else {
            return None;
        };
        Some(PreparedCalls {
            digest: content_digest(&[sql]),
            uses: host.uses.into_inner(),
            checks: host.checks.into_inner(),
            owner,
            starts,
            replacements,
            frozen: self,
        })
    }

    pub(super) fn matches(&self, name: &str, value: &Bound<'_, PyAny>) -> PyResult<bool> {
        let (definition, source) = &self.definitions[name];
        Ok(field_text(value, "language")? == SQL_LANGUAGE
            && path_posix(&native_field(value, "relative_path")?)? == definition.path
            && field_text(value, "raw_source")? == source.as_ref())
    }
}

impl SqlMacroHost for FrozenHost<'_> {
    type Error = ();
    fn definition(
        &self,
        scope: &SqlMacroScope,
        name: &str,
    ) -> Result<Arc<SqlMacroDefinition>, ExpansionFailure<()>> {
        let (definition, _) = self
            .frozen
            .definitions
            .get(name)
            .ok_or(ExpansionFailure::Host(()))?;
        let parent = match scope {
            SqlMacroScope::Caller => None,
            SqlMacroScope::Macro(m) => Some(m.path.clone()),
        };
        self.uses.borrow_mut().push((parent, name.to_owned()));
        Ok(Arc::clone(definition))
    }
    fn render_declarations(
        &self,
        _: &SqlMacroScope,
        text: &str,
    ) -> Result<RenderedDeclarations, ExpansionFailure<()>> {
        let (refs, stop) = declaration_scan(text, Some(&self.frozen.syntax));
        if !refs.is_empty() || stop.is_some() {
            return Err(ExpansionFailure::Host(()));
        }
        Ok(RenderedDeclarations {
            sql: text.to_owned(),
            splices: Vec::new(),
        })
    }
    fn constant_shape(
        &self,
        _: &SqlMacroScope,
        _: &str,
    ) -> Result<ConstantShape, ExpansionFailure<()>> {
        Err(ExpansionFailure::Host(()))
    }
    fn render_collection(&self, text: &str) -> Result<String, ExpansionFailure<()>> {
        Ok(render_inline_collection(text)?)
    }
    fn adapter(&self) -> &str {
        &self.frozen.adapter
    }
    fn analysis_dialect(&self) -> Option<&str> {
        self.frozen.dialect.as_deref()
    }
    fn lexical_syntax(&self) -> Option<&LexicalSyntax> {
        Some(&self.frozen.syntax)
    }
    fn record_check(&self, check: SqlMacroCheck, call: (usize, usize)) {
        self.checks.borrow_mut().push((check, call));
    }
}

use crate::assembly::target_checks::errors::TargetError;
use crate::assembly::target_checks::models::CatalogOrigin;

pub(crate) struct MessageTestCase {
    pub(crate) description: &'static str,
    pub(crate) error: TargetError,
    pub(crate) expected_message: &'static str,
}

pub(crate) struct SchemaTestCase {
    pub(crate) description: &'static str,
    pub(crate) schema: Option<&'static str>,
    pub(crate) expected_schema: Option<&'static str>,
}

pub(crate) struct NamespaceTestCase {
    pub(crate) description: &'static str,
    pub(crate) namespaces: &'static [(Option<&'static str>, Option<&'static str>)],
    pub(crate) expected_namespace: Option<(Option<&'static str>, Option<&'static str>)>,
}

pub(crate) struct DuplicateRelationTestCase {
    pub(crate) description: &'static str,
    pub(crate) dialect: Option<&'static str>,
    pub(crate) relations: &'static [(&'static str, &'static str)],
    /// The two resources, and whether only case or quotes tell their relations apart.
    pub(crate) expected_clash: Option<(&'static str, &'static str, bool)>,
}

pub(crate) struct CatalogNamesTestCase {
    pub(crate) description: &'static str,
    pub(crate) motherduck: bool,
    pub(crate) database: Option<&'static str>,
    pub(crate) attached: &'static [(Option<&'static str>, &'static str, Option<&'static str>)],
    pub(crate) expected_names: &'static [&'static str],
}

pub(crate) struct ClashingCatalogTestCase {
    pub(crate) description: &'static str,
    pub(crate) database: &'static str,
    pub(crate) schema: &'static str,
    pub(crate) expected_catalog: Option<(&'static str, CatalogOrigin)>,
}

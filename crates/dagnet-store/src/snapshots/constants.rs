/// The content-addressed tables a publication's bodies go in, with their hash columns: node definitions, source texts and documents, in the order `PreparedSnapshot::bodies` lists them.
pub(crate) const BODY_TABLES: [(&str, &str); 3] = [
    ("{prefix}node_definitions", "node_hash"),
    ("{prefix}source_texts", "text_hash"),
    ("{prefix}documents", "document_hash"),
];

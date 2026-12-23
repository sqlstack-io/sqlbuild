//! The relations one query level reads.

use sqlbabel_syntax::Expression;
use sqlbabel_syntax::expressions::queries::models::Join;

/// The relations one query level reads and the joins between them, join groups opened up.
#[derive(Debug)]
pub struct LevelRelations<'a> {
    pub relations: Vec<&'a Expression>,
    pub joins: Vec<&'a Join>,
}

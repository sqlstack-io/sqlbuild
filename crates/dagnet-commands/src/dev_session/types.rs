use crate::dev_screen::models::ScreenSetup;
use crate::screen_text::models::Problem;
/// Host project checks and screen facts for development sessions.
pub type DevSetup = (
    fn(&std::path::Path, Option<String>) -> Result<(String, String), Box<Problem>>,
    fn(&std::path::Path, (&str, &str), bool) -> ScreenSetup,
);

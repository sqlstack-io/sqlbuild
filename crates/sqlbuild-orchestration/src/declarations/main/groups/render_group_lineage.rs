//! `sqb lineage job_group:` output, as text or JSON.

use sqlbuild_core::cli_text::models::CliStyle;

use crate::declarations::_helpers::group_waits::member_text;
use crate::declarations::models::GroupLineage;

/// The lineage as JSON, or as text naming each member's waits, the members it reaches through them and the members it feeds.
pub fn render_group_lineage(lineage: &GroupLineage, json: bool, style: CliStyle) -> String {
    if json {
        return serde_json::to_string_pretty(lineage)
            .map_or_else(|error| error.to_string(), |text| text + "\n");
    }
    let mut text = String::new();
    for (index, member) in lineage.members.iter().enumerate() {
        if index > 0 {
            text.push('\n');
        }
        let group = format!("in {}", lineage.group);
        text.push_str(&format!(
            "{}  {}\n",
            style.title(&member.job),
            style.muted(&group)
        ));
        text.push_str(&member_text(member, style));
    }
    text
}

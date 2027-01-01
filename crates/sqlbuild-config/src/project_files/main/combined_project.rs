//! Join the configuration folder's sections into the project document.

use crate::project_files::_helpers::files::{parsed_file, reject_two_places};
use crate::project_files::_helpers::layout::{category_files, config_folder};
use crate::project_files::_helpers::merge::{Joined, join_file};
use crate::project_files::models::CombinedProject;
use crate::project_files::types::{FolderTexts, Origins};
use dagnet_discovery::models::ConfigValue;
use std::collections::HashMap;
use std::path::Path;

/// `project`, read from `project_text` in `root`, with every section of its `config_dir` folder joined in.
pub fn combined_project(
    root: &Path,
    project_text: &str,
    project: ConfigValue,
) -> Result<CombinedProject, String> {
    let Some((folder, folder_path)) = config_folder(root, &project)? else {
        return Ok(CombinedProject {
            document: project,
            origins: Origins::new(),
            files: Vec::new(),
            text: project_text.to_owned(),
            folder_texts: FolderTexts::new(),
        });
    };
    let files = category_files(root, &folder_path)?;
    reject_two_places((&project, project_text), &files, &folder)?;
    let mut joined = Joined {
        sections: Vec::new(),
        origins: Origins::new(),
        lists: HashMap::new(),
        folder: &folder,
    };
    let mut folder_texts: FolderTexts = FolderTexts::new();
    for file in &files {
        let parsed = parsed_file(file)?;
        joined = join_file(joined, file, &parsed.document, &parsed.lines)?;
        folder_texts.insert(file.relative.clone(), parsed.text);
    }
    let ConfigValue::Map(mut entries) = project else {
        return Err("the project document is not a table".to_owned());
    };
    entries.extend(
        joined
            .sections
            .into_iter()
            .map(|(name, children)| (ConfigValue::String(name), ConfigValue::Map(children))),
    );
    Ok(CombinedProject {
        document: ConfigValue::Map(entries),
        origins: joined.origins,
        files: files.into_iter().map(|file| file.relative).collect(),
        text: project_text.to_owned(),
        folder_texts,
    })
}

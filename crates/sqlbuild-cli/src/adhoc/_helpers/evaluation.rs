//! A selection evaluated as `sqb build` resolves it, with each refusal traced to the token that causes it.

use std::collections::{BTreeMap, BTreeSet};

use sqlbuild_analysis::job_settings::main::job_folder::job_folder;
use sqlbuild_core::constants::{MODELS_PATH, PYTHON_NODE_ROOT};
use sqlbuild_core::text::main::close_matches::close_matches;
use sqlbuild_orchestration::runs::models::{
    CommandLocation, SelectionField, SelectionLocation, SelectionProblem, SelectionRefusal,
    SelectionVocabulary, VocabularyEntry,
};
use sqlbuild_selector_syntax::selector::main::parse_selector::parse_selector;
use sqlbuild_selector_syntax::selector::models::ParsedSelector;

use crate::adhoc::_helpers::planner::{command_parts, resolve_with_tests};
use crate::adhoc::_helpers::publication::{IndexedPublication, is_audit, is_sql_test, name_of};
use crate::adhoc::constants::{
    ARGUMENT_ERROR, BUILD_VERB, FUNCTION_KIND_ALIAS, FUNCTION_KINDS, GLOB_CHARACTERS,
    GLOB_SELECTOR, MEMBER_REFUSAL_SEPARATOR, NAME_SELECTOR, PARSER_ERROR, PARSER_ERROR_END,
    PROJECT_FOLDER, SUGGESTION_CUTOFF, SUGGESTION_LIMIT, UNRECOGNIZED_ARGUMENTS,
};
use crate::adhoc::models::Refusal;
use crate::argv::constants::{LONG_OPTION_PREFIX, OPTIONS_TERMINATOR};
use crate::argv::main::option_value_words::option_value_words;
use crate::argv::main::reads_no_next_word::reads_no_next_word;

/// The sorted keys `sqb build --select <select> --exclude <exclude>` selects, or why and where it refuses them.
pub(crate) fn evaluate(
    publication: &IndexedPublication,
    (select, exclude): (&str, &str),
) -> Result<Vec<String>, Box<SelectionProblem>> {
    built(publication, &tokens(select), &tokens(exclude))
        .map(|keys| keys.into_iter().collect())
        .map_err(|refusal| Box::new(problem(publication, (select, exclude), refusal)))
}

/// The word of `command` a plan refusal comes from, a named job's member refusal read without its job's name: the flag it names, or a selector refused alone exactly as the command was, narrowed to its refused comma part; `None` for any other refusal.
pub(crate) fn refused_word(
    publication: &IndexedPublication,
    command: &[String],
    refusal: &str,
) -> Option<CommandLocation> {
    command.first()?;
    let refusal: &str = refusal
        .split_once(MEMBER_REFUSAL_SEPARATOR)
        .filter(|(job, _)| publication.jobs.selections.contains_key(*job))
        .map_or(refusal, |(_, member)| member);
    let options: Vec<(usize, &String)> = command
        .iter()
        .enumerate()
        .skip(1)
        .take_while(|(_, word)| word.as_str() != OPTIONS_TERMINATOR)
        .collect();
    let flags: Vec<&str> = named_flags(refusal);
    if flags.is_empty() {
        refused_selector(publication, command, &options, refusal)
    } else {
        refused_flag(command, &options, &flags, refusal)
    }
}

/// The occurrence of a named flag the refusal comes from: the first whose command, cut after its value, is refused alike, else the last one typed.
fn refused_flag(
    command: &[String],
    options: &[(usize, &String)],
    flags: &[&str],
    refusal: &str,
) -> Option<CommandLocation> {
    let named: Vec<&(usize, &String)> = options
        .iter()
        .filter(|(_, word)| names_flag(word, flags) || abbreviates_flag(word, flags))
        .collect();
    let (index, word) = named
        .iter()
        .find(|(index, _)| refused_alike(command, *index, refusal))
        .copied()
        .or_else(|| {
            named
                .iter()
                .rev()
                .find(|(_, word)| names_flag(word, flags))
                .copied()
        })
        .or_else(|| named.last().copied())?;
    Some(command_location(*index, word, (0, option_of(word).len())))
}

/// Whether `command` cut after the word at `index` and any value it reads from the next word is refused with `refusal`, as the parser refuses the first bad occurrence.
fn refused_alike(command: &[String], index: usize, refusal: &str) -> bool {
    let read: usize = if reads_no_next_word(command, index) {
        1
    } else {
        2
    };
    let end: usize = (index + read).min(command.len());
    command_parts(&command[..end]).err().as_deref() == Some(refusal)
}

/// The first selector word, never an option's own value, that is refused alone exactly as the command was.
fn refused_selector(
    publication: &IndexedPublication,
    command: &[String],
    options: &[(usize, &String)],
    refusal: &str,
) -> Option<CommandLocation> {
    let verb: &str = command.first()?;
    let values: BTreeSet<usize> = option_value_words(command);
    options
        .iter()
        .filter(|(index, word)| !word.starts_with('-') && !values.contains(index))
        .find_map(|(index, word)| {
            let alone: Refusal =
                resolve_with_tests((verb, true), publication, &[(*word).clone()], &[]).err()?;
            let selector: bool = matches!(alone, Refusal::Selector(_));
            (selector && String::from(alone) == refusal)
                .then(|| command_location(*index, word, refused_range(publication, word)))
        })
}

/// The flags a refusal names first, as in `--target is not available`, `argument -s/--select: ...` or `unrecognized arguments: --everything`.
fn named_flags(refusal: &str) -> Vec<&str> {
    let refusal: &str = refusal
        .split_once(PARSER_ERROR)
        .and_then(|(_, coded)| coded.split_once(PARSER_ERROR_END))
        .map_or(refusal, |(_, message)| message);
    let named: &str = refusal
        .strip_prefix(UNRECOGNIZED_ARGUMENTS)
        .or_else(|| refusal.strip_prefix(ARGUMENT_ERROR))
        .unwrap_or(refusal);
    named
        .split([' ', ':', ','])
        .next()
        .unwrap_or_default()
        .split('/')
        .filter(|flag| flag.len() > 1 && flag.starts_with('-'))
        .collect()
}

/// The option part of a command word, without a value attached with `=`.
fn option_of(word: &str) -> &str {
    word.split_once('=').map_or(word, |(option, _)| option)
}

/// Whether `word`'s option is one of `flags` as written.
fn names_flag(word: &str, flags: &[&str]) -> bool {
    flags.contains(&option_of(word))
}

/// Whether `word` abbreviates one of the long `flags`, as the command parser accepts.
fn abbreviates_flag(word: &str, flags: &[&str]) -> bool {
    flags.iter().any(|flag| abbreviates(word, flag))
}

/// Whether `word` is an abbreviation of the long `flag`, which the command parser accepts.
fn abbreviates(word: &str, flag: &str) -> bool {
    let option: &str = option_of(word);
    flag.starts_with(LONG_OPTION_PREFIX)
        && option.len() > LONG_OPTION_PREFIX.len()
        && flag.starts_with(option)
}

/// The byte range of `token`'s first comma part refused on its own, or the whole token.
fn refused_range(publication: &IndexedPublication, token: &str) -> (usize, usize) {
    let Some((index, part)) = refused_part(publication, token) else {
        return (0, token.len());
    };
    let start: usize = token
        .split(',')
        .take(index)
        .map(|earlier| earlier.len() + 1)
        .sum();
    (start, start + part.len())
}

fn command_location(index: usize, word: &str, (start, end): (usize, usize)) -> CommandLocation {
    CommandLocation {
        word: u32::try_from(index).unwrap_or(u32::MAX),
        token: word.to_owned(),
        start: utf16_offset(word, start),
        end: utf16_offset(word, end),
    }
}

/// Tags, folders, jobs, job groups, sources, seeds and kinds, each with the number of nodes it selects.
pub(crate) fn vocabulary(publication: &IndexedPublication) -> SelectionVocabulary {
    let mut tags: BTreeMap<String, u64> = BTreeMap::new();
    for (tag, keys) in &publication.graph.tags {
        *tags.entry(tag.clone()).or_default() += keys.len() as u64;
    }
    for (tag, names) in &publication.python.graph.tags {
        *tags.entry(tag.clone()).or_default() += names.len() as u64;
    }
    let mut paths: BTreeMap<String, u64> = BTreeMap::new();
    let mut kinds: BTreeMap<String, u64> = BTreeMap::new();
    let mut sources: BTreeMap<String, u64> = BTreeMap::new();
    let mut seeds: BTreeMap<String, u64> = BTreeMap::new();
    for resource in publication
        .resources
        .iter()
        .filter(|resource| !is_sql_test(resource) && !is_audit(resource))
    {
        let (kind, name) = resource.key.split_once(':').unwrap_or_default();
        *kinds.entry(kind.to_owned()).or_default() += 1;
        match kind {
            "source" => *sources.entry(name.to_owned()).or_default() += 1,
            "seed" => *seeds.entry(name.to_owned()).or_default() += 1,
            _ => {}
        }
        for folder in resource.folder.iter().flat_map(|folder| folders(folder)) {
            *paths.entry(folder).or_default() += 1;
        }
    }
    let functions: u64 = FUNCTION_KINDS
        .iter()
        .filter_map(|kind| kinds.get(*kind))
        .sum();
    if functions > 0 {
        kinds.insert(FUNCTION_KIND_ALIAS.to_owned(), functions);
    }
    let (job_groups, jobs): (BTreeMap<String, u64>, BTreeMap<String, u64>) = publication
        .jobs
        .selections
        .iter()
        .map(|(name, keys)| (name.clone(), keys.len() as u64))
        .partition(|(name, _)| publication.jobs.groups.contains_key(name));
    SelectionVocabulary {
        snapshot_id: None,
        tags: entries(tags),
        paths: entries(paths),
        jobs: entries(jobs),
        job_groups: entries(job_groups),
        job_paths: entries(job_paths(publication)),
        sources: entries(sources),
        seeds: entries(seeds),
        kinds: entries(kinds),
        audits: entries(
            publication
                .audits
                .iter()
                .map(|(name, keys)| (name.clone(), keys.len() as u64))
                .collect(),
        ),
    }
}

/// Each folder below `orchestration/jobs` jobs are declared in, at any depth, with how many nodes its jobs select.
fn job_paths(publication: &IndexedPublication) -> BTreeMap<String, u64> {
    let mut keys: BTreeMap<String, BTreeSet<&String>> = BTreeMap::new();
    for (name, file) in &publication.jobs.files {
        let (Some(folder), Some(selected)) =
            (job_folder(file), publication.jobs.selections.get(name))
        else {
            continue;
        };
        let parts: Vec<&str> = folder.split('/').filter(|part| !part.is_empty()).collect();
        for depth in 1..=parts.len() {
            keys.entry(parts[..depth].join("/"))
                .or_default()
                .extend(selected);
        }
    }
    keys.into_iter()
        .map(|(folder, keys)| (folder, keys.len() as u64))
        .collect()
}

fn tokens(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}

/// The selection a plain `sqb build` resolves, Python nodes and unit tests included.
fn built(
    publication: &IndexedPublication,
    select: &[String],
    exclude: &[String],
) -> Result<BTreeSet<String>, Refusal> {
    resolve_with_tests((BUILD_VERB, true), publication, select, exclude)
}

fn problem(
    publication: &IndexedPublication,
    texts: (&str, &str),
    refusal: Refusal,
) -> SelectionProblem {
    let location: Option<SelectionLocation> = locate(publication, texts, &refusal);
    let suggestions: Vec<String> = location
        .as_ref()
        .map(|location| suggestions(publication, &location.token))
        .unwrap_or_default();
    let refused: Option<SelectionRefusal> = location
        .as_ref()
        .and_then(|location| refusal_of(publication, &location.token));
    let (code, message, help) = match refusal {
        Refusal::Selector(error) => (Some(error.code.to_owned()), error.message, error.help),
        Refusal::Selection(message) => (None, message, None),
    };
    SelectionProblem {
        code,
        message,
        help,
        location,
        suggestions,
        refused,
    }
}

/// The first token that, selected alone, is refused exactly as the whole selection was; none for a refusal of the whole.
fn locate(
    publication: &IndexedPublication,
    (select, exclude): (&str, &str),
    refusal: &Refusal,
) -> Option<SelectionLocation> {
    if matches!(refusal, Refusal::Selection(_)) {
        return None;
    }
    for (field, text) in [
        (SelectionField::Select, select),
        (SelectionField::Exclude, exclude),
    ] {
        for (start, end, token) in spans(text) {
            let alone: Option<Refusal> = built(publication, &[token.to_owned()], &[]).err();
            if alone.as_ref() == Some(refusal) {
                return Some(SelectionLocation {
                    field,
                    token: token.to_owned(),
                    start: utf16_offset(text, start),
                    end: utf16_offset(text, end),
                });
            }
        }
    }
    None
}

/// Each whitespace-separated token with its byte range.
fn spans(text: &str) -> Vec<(usize, usize, &str)> {
    let mut spans: Vec<(usize, usize, &str)> = Vec::new();
    let mut start: Option<usize> = None;
    for (index, character) in text.char_indices().chain([(text.len(), ' ')]) {
        match (start, character.is_whitespace()) {
            (None, false) => start = Some(index),
            (Some(begin), true) => {
                spans.push((begin, index, &text[begin..index]));
                start = None;
            }
            _ => {}
        }
    }
    spans
}

fn utf16_offset(text: &str, byte: usize) -> u32 {
    u32::try_from(text[..byte].encode_utf16().count()).unwrap_or(u32::MAX)
}

/// The first comma part of `token` that is refused on its own, with its position.
fn refused_part<'token>(
    publication: &IndexedPublication,
    token: &'token str,
) -> Option<(usize, &'token str)> {
    token
        .split(',')
        .enumerate()
        .find(|(_, part)| built(publication, &[(*part).to_owned()], &[]).is_err())
}

/// The refused part's text, position, selector type and value; a path-between part names no single value.
fn refusal_of(publication: &IndexedPublication, token: &str) -> Option<SelectionRefusal> {
    let (index, part) = refused_part(publication, token)?;
    let Ok(ParsedSelector::Kind { kind, value, .. }) = parse_selector(part) else {
        return None;
    };
    let selector_type: String = if kind == NAME_SELECTOR && value.contains(GLOB_CHARACTERS) {
        GLOB_SELECTOR.to_owned()
    } else {
        kind
    };
    Some(SelectionRefusal {
        part: part.to_owned(),
        index: u32::try_from(index).unwrap_or(u32::MAX),
        selector_type,
        value,
    })
}

/// `token` with its first refused comma part's value replaced by the closest values of that selector type.
fn suggestions(publication: &IndexedPublication, token: &str) -> Vec<String> {
    let Some((index, part)) = refused_part(publication, token) else {
        return Vec::new();
    };
    let Ok(ParsedSelector::Kind {
        kind,
        value,
        upstream,
        downstream,
    }) = parse_selector(part)
    else {
        return Vec::new();
    };
    let parts: Vec<&str> = token.split(',').collect();
    let typed: bool = part.trim_matches('+').contains(':');
    let candidates: Vec<String> = candidates(publication, &kind);
    let candidates: Vec<&str> = candidates.iter().map(String::as_str).collect();
    let marked = |replacement: &str| -> String {
        format!(
            "{}{}{replacement}{}",
            if upstream { "+" } else { "" },
            if typed {
                format!("{kind}:")
            } else {
                String::new()
            },
            if downstream { "+" } else { "" },
        )
    };
    let mut replacements: Vec<String> = Vec::new();
    for replacement in close_matches(&value, &candidates, SUGGESTION_LIMIT, SUGGESTION_CUTOFF) {
        let part: String = marked(&replacement);
        let mut rebuilt: Vec<&str> = parts.clone();
        rebuilt[index] = &part;
        replacements.push(rebuilt.join(","));
    }
    replacements
}

/// The values a selector of `kind` can name in this publication.
fn candidates(publication: &IndexedPublication, kind: &str) -> Vec<String> {
    let vocabulary: SelectionVocabulary = publication
        .vocabulary
        .get_or_init(|| vocabulary(publication))
        .clone();
    let values = |entries: Vec<VocabularyEntry>| -> Vec<String> {
        entries.into_iter().map(|entry| entry.value).collect()
    };
    match kind {
        "tag" => values(vocabulary.tags),
        "path" => values(vocabulary.paths),
        "kind" => values(vocabulary.kinds),
        "job" => values(vocabulary.jobs),
        "job_group" => values(vocabulary.job_groups),
        "jobpath" => values(vocabulary.job_paths),
        "audit" => values(vocabulary.audits),
        "test" => publication.names.tests.iter().cloned().collect(),
        "name" => publication
            .names
            .resources
            .iter()
            .chain(&publication.names.tests)
            .cloned()
            .collect(),
        _ => publication
            .resources
            .iter()
            .filter(|resource| kind_of(&resource.key) == kind)
            .map(|resource| name_of(&resource.key).to_owned())
            .collect(),
    }
}

/// The kind part of a `kind:name` key.
fn kind_of(key: &str) -> &str {
    key.split_once(':').map_or("", |(kind, _)| kind)
}

/// `sql/models/staging/orders` and each folder above it that a `path:` selector accepts.
fn folders(folder: &str) -> Vec<String> {
    if folder.is_empty() || folder == PROJECT_FOLDER {
        return Vec::new();
    }
    let parts: Vec<&str> = folder.split('/').collect();
    (1..=parts.len())
        .map(|depth| parts[..depth].join("/"))
        .filter(|path| is_path_root_folder(path))
        .collect()
}

/// Whether a folder is `sql/models` or `python/nodes` or below one, never `sql` or `python` (S012).
fn is_path_root_folder(path: &str) -> bool {
    [MODELS_PATH, PYTHON_NODE_ROOT].contains(&path)
        || [MODELS_PATH, PYTHON_NODE_ROOT]
            .iter()
            .any(|root| path.starts_with(&format!("{root}/")))
}

fn entries(counts: BTreeMap<String, u64>) -> Vec<VocabularyEntry> {
    counts
        .into_iter()
        .map(|(value, count)| VocabularyEntry { value, count })
        .collect()
}

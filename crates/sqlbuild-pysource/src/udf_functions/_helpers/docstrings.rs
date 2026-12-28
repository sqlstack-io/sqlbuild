//! `inspect.cleandoc` as `ast.get_docstring` applies it.

use dagnet_core::text::models::TabColumn;

/// `inspect.cleandoc` of Python 3.13 and later, which strips only spaces from indentation.
pub(crate) fn clean_docstring(doc: &str) -> String {
    let expanded: String = TabColumn::expand(doc.chars(), String::with_capacity(doc.len()));
    let mut lines: Vec<String> = expanded.split('\n').map(str::to_owned).collect();
    let margin: Option<usize> = lines
        .iter()
        .skip(1)
        .filter_map(|line| {
            let content: usize = line.trim_start_matches(' ').chars().count();
            (content > 0).then(|| line.chars().count() - content)
        })
        .min();
    if let Some(first) = lines.first_mut() {
        *first = first.trim_start_matches(' ').to_owned();
    }
    if let Some(margin) = margin {
        for line in lines.iter_mut().skip(1) {
            *line = line.chars().skip(margin).collect();
        }
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    let leading: usize = lines.iter().take_while(|line| line.is_empty()).count();
    lines.drain(..leading);
    lines.join("\n")
}

use crate::documents::{likely_sensitive, SearchHit, Section};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RuleHint {
    pub repeated: bool,
    pub first: SearchHit,
    pub second: SearchHit,
}

fn choice(line: &str) -> Option<(String, String)> {
    let normalized = line.to_lowercase().replace(['*', '_', '\x60'], "");
    let sentence = normalized.trim_end_matches(['.', '!']);
    for (prefix, value) in [
        ("never ", "no"),
        ("do not ", "no"),
        ("don't ", "no"),
        ("always ", "yes"),
    ] {
        if let Some(rest) = sentence.strip_prefix(prefix) {
            return Some((rest.to_string(), value.to_string()));
        }
    }
    let rest = sentence
        .strip_prefix("use ")
        .or_else(|| sentence.strip_prefix("prefer "))?;
    let (tool, task) = rest.split_once(' ').unwrap_or((rest, ""));
    let category = match tool {
        "chrome" | "chromium" | "safari" | "dia" | "firefox" | "edge" | "brave" => "browser",
        "npm" | "pnpm" | "yarn" | "bun" => "package manager",
        _ => return None,
    };
    Some((format!("{category}: {task}"), tool.to_string()))
}

pub fn compare(sections: &[Section]) -> Vec<RuleHint> {
    let mut exact = HashMap::<&str, SearchHit>::new();
    let mut choices = HashMap::<String, (String, SearchHit)>::new();
    let mut hints = Vec::new();
    for section in sections {
        let mut fence = None;
        let mut comment = false;
        for (index, raw) in section.text.lines().enumerate() {
            let mut line = raw.trim();
            if comment || line.contains("<!--") {
                comment = !line.contains("-->");
                continue;
            }
            if let Some(end) = fence {
                if line.starts_with(end) {
                    fence = None;
                }
                continue;
            }
            if line.starts_with("```") || line.starts_with("~~~") {
                fence = Some(&line[..3]);
                continue;
            }
            if let Some(note) = line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
                line = note.trim();
            }
            if !(7..=480).contains(&line.len())
                || line.starts_with(['#', '|', '>'])
                || likely_sensitive(line)
            {
                continue;
            }
            let hit = SearchHit {
                id: section.source.clone(),
                line: index + 1,
                text: line.to_string(),
            };
            if let Some(first) = exact.get(line) {
                hints.push(RuleHint {
                    repeated: true,
                    first: first.clone(),
                    second: hit,
                });
            } else {
                exact.insert(line, hit.clone());
                if let Some((group, value)) = choice(line) {
                    if let Some((other, first)) = choices.get(&group) {
                        if other != &value {
                            hints.push(RuleHint {
                                repeated: false,
                                first: first.clone(),
                                second: hit,
                            });
                        }
                    } else {
                        choices.insert(group, (value, hit));
                    }
                }
            }
            if hints.len() >= 6 || exact.len() >= 10000 {
                return hints;
            }
        }
    }
    hints
}

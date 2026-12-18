use crate::{
    documents::{likely_sensitive, skill_id, source_ids, SearchHit},
    profile::{hosts, Workspace, POLICY, SHARED},
};
use anyhow::{ensure, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Deserialize, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum Scope {
    #[default]
    All,
    Shared,
    Additions,
    Skills,
}

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct SearchFilter {
    pub agent: Option<String>,
    pub host: Option<String>,
    pub scope: Scope,
}

fn skill_note(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    matches!(lower.rsplit('.').next(), Some("md" | "markdown" | "txt"))
        && !lower.split('/').any(|name| {
            matches!(
                name,
                "archive"
                    | "archives"
                    | "private"
                    | "secrets"
                    | "memory"
                    | "logs"
                    | "sessions"
                    | "conversations"
            ) || name.starts_with("credentials.")
                || name.starts_with("secrets.")
        })
}

impl Workspace {
    fn searchable(&self, filter: &SearchFilter) -> Result<Vec<String>> {
        let setup = &self.state.setup;
        let selected = filter
            .agent
            .as_deref()
            .map(|id| self.agent(id))
            .transpose()?;
        let agents = match selected {
            Some(agent) => vec![agent.id.as_str()],
            None => setup.agents.keys().map(String::as_str).collect(),
        };
        let mut computers = hosts(&setup.root, &setup.host)?;
        if let Some(host) = &filter.host {
            computers.retain(|id| id == host);
            ensure!(!computers.is_empty(), "Choose a computer in this setup.");
        }
        let mut paths = Vec::new();
        if filter.scope != Scope::Skills {
            let policy = self.content(POLICY)?.is_some();
            let mut layers = BTreeSet::new();
            for host in &computers {
                for agent in &agents {
                    layers.extend(source_ids(agent, host, policy));
                }
            }
            for id in [SHARED, POLICY] {
                if layers.remove(id) && filter.scope != Scope::Additions {
                    paths.push(id.to_string());
                }
            }
            if filter.scope != Scope::Shared {
                paths.extend(layers);
            }
        }
        if matches!(filter.scope, Scope::All | Scope::Skills) && computers.contains(&setup.host) {
            let mut files = self
                .applied_skill_files()?
                .into_iter()
                .collect::<BTreeSet<_>>();
            files.extend(
                self.state
                    .ledger
                    .drafts
                    .keys()
                    .filter(|id| skill_id(id).is_some())
                    .cloned(),
            );
            let mut included = BTreeMap::new();
            paths.extend(files.into_iter().filter(|id| {
                let Some(skill) = skill_id(id) else {
                    return false;
                };
                skill_note(id)
                    && selected.is_none_or(|agent| {
                        *included
                            .entry(skill.to_owned())
                            .or_insert_with(|| self.skill_matches_agent(agent, skill))
                    })
            }));
        }
        Ok(paths)
    }

    pub fn search(&self, query: &str, filter: &SearchFilter) -> Result<Vec<SearchHit>> {
        let query = query.trim();
        let mut hits = Vec::new();
        if query.is_empty() {
            return Ok(hits);
        }
        ensure!(query.len() <= 2048, "Try a shorter phrase.");
        let phrase = regex::RegexBuilder::new(&regex::escape(query))
            .case_insensitive(true)
            .build()?;
        for id in self.searchable(filter)? {
            let Ok(Some(text)) = self.content(&id) else {
                continue;
            };
            if text.contains("PRIVATE KEY-----") {
                continue;
            }
            for (index, line) in text.lines().enumerate() {
                if let Some(found) = phrase.find(line) {
                    if likely_sensitive(line) {
                        continue;
                    }
                    let start = line[..found.start()]
                        .char_indices()
                        .rev()
                        .nth(69)
                        .map_or(0, |(i, _)| i);
                    let excerpt = line[start..].trim().chars().take(200).collect::<String>();
                    hits.push(SearchHit {
                        id: id.clone(),
                        line: index + 1,
                        text: if start > 0 {
                            format!("…{excerpt}")
                        } else {
                            excerpt
                        },
                    });
                    if hits.len() == 80 {
                        return Ok(hits);
                    }
                }
            }
        }
        Ok(hits)
    }
}

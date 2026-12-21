use crate::{
    approve, args::Skills, change_info, interactive, print_change, print_skill_links, receipt_info,
    terminal_text, Output,
};
use anyhow::{bail, ensure, Result};
use serde_json::json;
use sops_core::{
    github::{self, GithubSkill},
    profile::Profile,
};

pub(super) fn run(profile: &Profile, command: Skills, output: &Output) -> Result<()> {
    let Skills::Install {
        url,
        skill,
        name,
        agent,
        approval,
        ..
    } = command
    else {
        return list(profile, output);
    };
    ensure!(
        approval.dry_run || approval.confirm.is_some() || (interactive() && !output.json),
        "Review with --dry-run, then pass its review ID with --confirm."
    );
    profile.inspect_state()?.writable()?;
    let (path, bundle) = match github::download(&url, skill.as_deref(), name.as_deref())? {
        GithubSkill::Choose(folders) => {
            if approval.dry_run && output.json {
                return output.print(json!({"canConfirm":false,"folders":folders}), || {});
            }
            bail!(
                "Choose a repository folder with --skill PATH. Available folders: {}",
                folders.join(", ")
            );
        }
        GithubSkill::Ready { path, bundle } => (path, bundle),
    };
    let targets = agent.into_iter().collect();
    let view = profile.inspect_state()?;
    let plan = view.review_install(&bundle, targets)?;
    if approval.confirm.is_none() {
        let changes: Vec<_> = plan
            .changes
            .iter()
            .map(|change| change_info(change, output.show_text))
            .collect();
        let info = json!({
            "skill": bundle.id(), "path": path, "targets": plan.options.targets,
            "destination": view.state.setup.root, "external": view.state.setup.external,
            "canConfirm": plan.can_confirm(), "reviewId": plan.token, "blocked": plan.blocked,
            "sharedLinks": plan.shared_links, "changes": changes,
        });
        output.print(info, || {
            println!(
                "Install {} from {}. Review the files before trusting this skill.",
                bundle.id(),
                terminal_text(&path)
            );
            if view.state.setup.external {
                println!("Other tools may distribute this setup folder.");
            }
            for change in &plan.changes {
                print_change(change, output.show_text);
            }
            print_skill_links(&plan);
            for blocker in &plan.blocked {
                println!("{}", terminal_text(blocker));
            }
            println!("Review ID: {}", plan.token);
        })?;
    }
    if approve(&approval, &plan.token, "Install this skill?", output)? {
        let receipt = profile
            .open()?
            .install_skill(&bundle, plan.options.targets, &plan.token)?;
        let mut result = receipt_info(&receipt);
        result["skill"] = json!(bundle.id());
        output.print(result, || {
            println!("Installed {}. Receipt: {}", bundle.id(), receipt.id)
        })?;
    }
    Ok(())
}

fn list(profile: &Profile, output: &Output) -> Result<()> {
    let skills = profile.inspect_state()?.skills()?;
    let info: Vec<_> = skills
        .iter()
        .map(|skill| {
            json!({
                "id": skill.id, "apps": skill.apps, "appliedApps": skill.applied_apps, "availableApps": skill.available_apps,
                "fileCount": skill.files.len(),
                "edited": skill.edited, "removed": skill.removed, "shared": skill.shared,
            })
        })
        .collect();
    output.print(json!(info), || {
        if skills.is_empty() {
            println!("No skills in this setup.");
        }
        for skill in &skills {
            println!(
                "{} — {} (available to {})",
                terminal_text(&skill.id),
                terminal_text(&skill.name),
                if skill.available_apps.is_empty() {
                    "no verified agents".to_owned()
                } else {
                    skill
                        .available_apps
                        .iter()
                        .cloned()
                        .collect::<Vec<_>>()
                        .join(", ")
                }
            );
        }
    })
}

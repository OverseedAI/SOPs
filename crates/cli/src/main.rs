mod args;
mod cloud;
mod draft;

use anyhow::{bail, ensure, Context, Result};
use args::{Approval, Cli, Command, Computers, Prompts, Targets};
use clap::Parser;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use sops_core::{
    history::Receipt,
    pairing,
    profile::{device_name, valid_display, Profile, Workspace},
    review::{Action, Change, Options, Review},
};
use std::{
    io::{self, IsTerminal, Write},
    process::ExitCode,
};

struct Output {
    json: bool,
    show_text: bool,
}

impl Output {
    fn print(&self, value: Value, human: impl FnOnce()) -> Result<()> {
        if self.json {
            let mut stdout = io::stdout().lock();
            serde_json::to_writer(&mut stdout, &value)?;
            writeln!(stdout)?;
        } else {
            human();
        }
        Ok(())
    }
}

fn terminal_text(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch.is_control() && ch != '\n' && ch != '\t' {
            safe.extend(ch.escape_default());
        } else {
            safe.push(ch);
        }
    }
    safe
}

fn interactive() -> bool {
    io::stdin().is_terminal() && io::stderr().is_terminal()
}

fn approve(approval: &Approval, id: &str, prompt: &str, output: &Output) -> Result<bool> {
    if approval.dry_run {
        return Ok(false);
    }
    if let Some(confirm) = &approval.confirm {
        ensure!(
            confirm == id,
            "Confirmation does not match the current review. Run with --dry-run again."
        );
        return Ok(true);
    }
    ensure!(
        interactive() && !output.json,
        "Use --dry-run to review the destination, then pass its ID with --confirm."
    );
    Ok(read_prompt(&format!("{prompt} [y/N] "))?.eq_ignore_ascii_case("y"))
}

fn read_prompt(prompt: &str) -> Result<String> {
    eprint!("{prompt}");
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_owned())
}

fn prompts(profile: &Profile, command: Prompts, output: &Output) -> Result<()> {
    let snapshot = profile.inspect_state()?.prompts()?;
    let library = snapshot.library;
    match command {
        Prompts::List { query } => {
            let items = library.search(query.as_deref().unwrap_or_default());
            let rows: Vec<_> = items
                .iter()
                .map(|item| {
                    let mut row = json!({"id": item.id, "pinned": item.pinned});
                    if output.show_text {
                        row["title"] = json!(item.title);
                    }
                    row
                })
                .collect();
            output.print(json!(rows), || {
                if items.is_empty() {
                    println!("No matching prompts.");
                }
                for item in items {
                    if output.show_text {
                        println!("{} — {}", item.id, terminal_text(&item.title));
                    } else {
                        println!("{}", item.id);
                    }
                }
            })
        }
        Prompts::Show { id } => {
            ensure!(
                output.show_text,
                "Include --show-text to display this private prompt."
            );
            let item = library
                .items
                .iter()
                .find(|item| item.id == id && !item.trashed)
                .context("Choose a saved prompt from sopsctl prompts list.")?;
            output.print(
                json!({"id":item.id, "title": item.title, "text":item.text}),
                || {
                    print!("{}", terminal_text(&item.text));
                },
            )
        }
    }
}

fn status(profile: &Profile, output: &Output) -> Result<()> {
    if !profile.path().try_exists()? {
        return output.print(json!({"initialized": false}), || {
            println!("SOPs setup is required on this computer.");
        });
    }
    let workspace = profile.inspect_state()?;
    let setup = &workspace.state.setup;
    let agents: Vec<_> = setup
        .agents
        .values()
        .map(|agent| workspace.status(agent))
        .collect();
    let summaries: Vec<_> = agents
        .iter()
        .map(|status| {
            json!({
                "id": status.agent.id,
                "enabled": status.agent.enabled,
                "installed": status.installed,
                "exists": status.exists,
                "managed": status.managed,
                "verified": status.verified,
                "at": status.at,
                "revision": status.revision,
                "hasProblem": status.problem.is_some(),
            })
        })
        .collect();
    output.print(
        json!({
            "initialized": true,
            "name": setup.name,
            "host": setup.host,
            "readOnly": setup.read_only.is_some(),
            "drafts": workspace.state.ledger.drafts.len(),
            "agents": summaries,
        }),
        || {
            println!(
                "{} ({})",
                terminal_text(&setup.name),
                terminal_text(&setup.host)
            );
            if let Some(reason) = &setup.read_only {
                println!("{}", terminal_text(reason));
            }
            println!("Private drafts: {}", workspace.state.ledger.drafts.len());
            for status in &agents {
                let label = if status.problem.is_some() {
                    "needs attention"
                } else if !status.agent.enabled {
                    "disabled"
                } else if status.verified {
                    "verified"
                } else {
                    "enabled, awaiting verification"
                };
                println!("{}: {label}", terminal_text(&status.agent.id));
            }
        },
    )
}

fn configure(
    profile: &Profile,
    id: &str,
    enable: bool,
    create_dirs: bool,
    approval: &Approval,
    output: &Output,
) -> Result<()> {
    let mut workspace = profile.inspect_state()?;
    let configuration = |workspace: &Workspace| -> Result<_> {
        workspace.writable()?;
        let current = workspace.agent(id)?;
        let mut agent = current.clone();
        agent.enabled = enable;
        agent.create_dirs |= create_dirs;
        let review_id = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&(
                "configure",
                &profile.data,
                &workspace.state.setup,
                &agent,
            ))?)
        );
        Ok((agent, review_id))
    };
    let (agent, review_id) = configuration(&workspace)?;
    if approval.confirm.is_none() {
        output.print(
            json!({
                "agent": id, "enabled": enable, "createDirs": agent.create_dirs,
                "destination": agent.output, "reviewId": review_id,
            }),
            || {
                println!(
                    "{} {} at {}. Create missing directories on apply: {}.",
                    if enable { "Enable" } else { "Disable" },
                    terminal_text(id),
                    terminal_text(&agent.output.to_string_lossy()),
                    agent.create_dirs
                );
                println!("Review ID: {review_id}");
            },
        )?;
    }
    if approve(approval, &review_id, "Save this app configuration?", output)? {
        workspace = profile.open()?;
        let (agent, current_id) = configuration(&workspace)?;
        ensure!(
            review_id == current_id,
            "The app configuration changed. Review it again."
        );
        workspace.set_agent(agent)?;
        output.print(json!({"agent": id, "enabled": enable}), || {
            println!("App configuration saved.")
        })?;
    }
    Ok(())
}

fn targets(workspace: &Workspace, selection: Targets) -> Result<Options> {
    if let Some(id) = selection.copies_for {
        return Ok(Options {
            copies_for: Some(id),
            ..Options::default()
        });
    }
    let targets: std::collections::BTreeSet<String> = if selection.sources_only {
        Default::default()
    } else if let Some(agent) = selection.agent {
        workspace.agent(&agent)?;
        [agent].into()
    } else if selection.all {
        workspace
            .state
            .setup
            .agents
            .values()
            .filter(|agent| agent.enabled)
            .map(|agent| agent.id.clone())
            .collect()
    } else {
        bail!("Choose --agent ID --here, --all --here, --copies-for SKILL_ID --here, or --sources-only.");
    };
    let overwrite = selection.overwrite.into_iter().collect();
    ensure!(
        targets.is_superset(&overwrite),
        "Choose a selected app for --overwrite."
    );
    Ok(Options {
        targets,
        overwrite,
        ..Options::default()
    })
}

fn change_info(change: &Change, show_text: bool) -> Value {
    let mut value = json!({
        "kind": change.kind,
        "id": change.id,
        "path": change.path,
        "operation": match (&change.before, &change.after) {
            (None, Some(_)) => "create",
            (Some(_), None) => "remove",
            _ => "change",
        },
        "needsApproval": change.needs_approval,
    });
    if show_text {
        value["before"] = json!(change.before);
        value["after"] = json!(change.after);
        value["previous"] = json!(change.previous);
    }
    value
}

fn print_skill_links(plan: &Review) {
    for (skill, apps) in &plan.shared_links {
        println!(
            "{} uses shared files directly in {}",
            terminal_text(skill),
            apps.iter().cloned().collect::<Vec<_>>().join(", ")
        );
    }
    for link in &plan.links {
        println!(
            "SOPs copy selection for {}: {:?} (previously {:?})",
            terminal_text(&link.skill),
            link.after,
            link.before
        );
    }
}

fn print_change(change: &Change, show_text: bool) {
    let info = change_info(change, false);
    println!(
        "{} {}{}",
        info["operation"].as_str().unwrap_or("change"),
        terminal_text(&change.path.to_string_lossy()),
        if change.needs_approval {
            " (existing file needs approval)"
        } else {
            ""
        }
    );
    if show_text {
        for (label, text) in [("Before", &change.before), ("After", &change.after)] {
            if let Some(text) = text {
                println!("{label}:\n{}", terminal_text(text));
            }
        }
    }
}

fn reviewed(
    profile: &Profile,
    mut options: Options,
    selection: Option<Targets>,
    approval: &Approval,
    output: &Output,
) -> Result<()> {
    ensure!(
        approval.dry_run || approval.confirm.is_some() || (interactive() && !output.json),
        "Use --dry-run to review the destination, then pass its ID with --confirm."
    );
    let workspace = profile.inspect_state()?;
    if let Some(selection) = selection {
        options = targets(&workspace, selection)?;
    }
    let plan = workspace.review(options.clone())?;
    let can_confirm = plan.can_confirm();
    if approval.confirm.is_none() {
        output.print(json!({
            "action": options.action,
            "destination": workspace.state.setup.root,
            "targets": plan.options.targets,
            "copiesFor": options.copies_for,
            "reviewId": plan.token,
            "canConfirm": can_confirm,
            "links": plan.links,
            "sharedLinks": plan.shared_links,
            "retainedFolders": plan.retained,
            "ruleHintCount": plan.hints.values().map(Vec::len).sum::<usize>(),
            "blockedCount": plan.blocked.len(),
            "autoShare": plan.auto_share,
            "changes": plan.changes.iter().map(|change| change_info(change, output.show_text)).collect::<Vec<_>>(),
        }), || {
            println!("Review {:?} in {}", options.action, terminal_text(&workspace.state.setup.root.to_string_lossy()));
            for change in &plan.changes {
                print_change(change, output.show_text);
            }
            for path in &plan.auto_share {
                println!("Queue to share when confirmed: {}", terminal_text(path));
            }
            print_skill_links(&plan);
            for folder in &plan.retained {
                println!("Keep the local folder unmanaged: {}",terminal_text(&folder.to_string_lossy()));
            }
            for (agent, hints) in &plan.hints {
                println!("{} possible overlaps for {}. Open the desktop preview to compare.", hints.len(), terminal_text(agent));
            }
            for blocker in &plan.blocked {
                println!("{}", terminal_text(blocker));
            }
            println!("Review ID: {}", plan.token);
        })?;
    }
    if !approval.dry_run {
        ensure!(
            can_confirm,
            "Resolve the blocked changes shown by --dry-run before continuing."
        );
        if approve(approval, &plan.token, "Apply this review?", output)? {
            let mut workspace = profile.open()?;
            let receipt = workspace.confirm(options, &plan.token)?;
            output.print(receipt_info(&receipt), || {
                println!("{}", terminal_text(&receipt.result));
                println!("Receipt: {}", receipt.id);
            })?;
        }
    }
    Ok(())
}

fn receipt_info(receipt: &Receipt) -> Value {
    json!({
        "id": receipt.id, "at": receipt.at, "action": receipt.action,
        "revision": receipt.revision, "pathCount": receipt.paths.len(), "linkCount": receipt.links.len(),
        "complete": receipt.complete,
    })
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let output = Output {
        json: cli.json,
        show_text: cli.show_text,
    };
    match run(cli.command, &output) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("Error: {}", terminal_text(&error.to_string()));
            ExitCode::FAILURE
        }
    }
}

fn run(command: Command, output: &Output) -> Result<()> {
    let profile = Profile::discover()?;
    match command {
        Command::Status => status(&profile, output),
        Command::Init {
            name,
            folder,
            host,
            approval,
        } => {
            let folder = folder.map(std::path::absolute).transpose()?;
            let plan = profile.inspect(folder.as_deref(), &name, host.as_deref())?;
            if approval.confirm.is_none() {
                let mut info = json!({
                    "name": plan.setup.name, "host": plan.setup.host, "destination": plan.setup.root,
                    "existing": plan.existing, "hosts": plan.hosts, "reviewId": plan.fingerprint,
                    "agents": plan.setup.agents.keys().collect::<Vec<_>>(),
                    "readOnly": plan.setup.read_only.is_some(),
                });
                if output.show_text {
                    info["shared"] = json!(plan.shared);
                }
                output.print(info, || {
                    println!(
                        "Set up {} as {} in {}",
                        terminal_text(&plan.setup.name),
                        terminal_text(&plan.setup.host),
                        terminal_text(&plan.setup.root.to_string_lossy())
                    );
                    println!(
                        "Apps: {}",
                        plan.setup
                            .agents
                            .keys()
                            .cloned()
                            .collect::<Vec<_>>()
                            .join(", ")
                    );
                    if !plan.existing.is_empty() {
                        println!("Existing instructions: {}", plan.existing.join(", "));
                    }
                    if let Some(reason) = &plan.setup.read_only {
                        println!("{}", terminal_text(reason));
                    }
                    if output.show_text {
                        println!("{}", terminal_text(&plan.shared));
                    }
                    println!("Review ID: {}", plan.fingerprint);
                })?;
            }
            if approve(
                &approval,
                &plan.fingerprint,
                "Set up this computer?",
                output,
            )? {
                let workspace = profile.start(
                    folder.as_deref(),
                    &name,
                    host.as_deref(),
                    Some(&plan.fingerprint),
                )?;
                status(&workspace.profile, output)?;
            }
            Ok(())
        }
        Command::Configure {
            agent,
            enable,
            create_dirs,
            approval,
            ..
        } => configure(&profile, &agent, enable, create_dirs, &approval, output),
        Command::Edit {
            scope,
            stdin,
            approval,
        } => draft::edit(&profile, scope, stdin, false, &approval, output),
        Command::Append {
            scope,
            stdin,
            approval,
        } => draft::edit(&profile, scope, stdin, true, &approval, output),
        Command::Preview { agent, sources, .. } => {
            let workspace = profile.inspect_state()?;
            let preview = workspace.preview(&agent, &workspace.state.setup.host, true)?;
            let mut info = json!({"agent": agent, "host": workspace.state.setup.host,"ruleHintCount":preview.hints.len()});
            if output.show_text {
                info["text"] = json!(preview.text);
                info["ruleHints"] = json!(preview.hints);
            }
            if sources {
                info["sources"] = json!(preview
                    .sections
                    .iter()
                    .map(|section| {
                        if output.show_text {
                            json!({"source": section.source, "text": section.text})
                        } else {
                            json!({"source": section.source})
                        }
                    })
                    .collect::<Vec<_>>());
            }
            output.print(info, || {
                if sources {
                    for section in &preview.sections {
                        println!("Source: {}", terminal_text(&section.source));
                        if output.show_text {
                            println!("{}", terminal_text(&section.text));
                        }
                    }
                }
                if !sources || !output.show_text {
                    print!("{}", terminal_text(&preview.text));
                }
            })
        }
        Command::Review(selection) => reviewed(
            &profile,
            Options::default(),
            Some(selection),
            &Approval {
                dry_run: true,
                confirm: None,
            },
            output,
        ),
        Command::Apply { targets, approval } => reviewed(
            &profile,
            Options::default(),
            Some(targets),
            &approval,
            output,
        ),
        Command::Restore { receipt, approval } => reviewed(
            &profile,
            Options {
                action: Action::Restore,
                receipt: Some(receipt),
                ..Options::default()
            },
            None,
            &approval,
            output,
        ),
        Command::History => {
            let receipts = profile.inspect_state()?.history()?;
            output.print(
                json!(receipts.iter().map(receipt_info).collect::<Vec<_>>()),
                || {
                    if receipts.is_empty() {
                        println!("No local change receipts.");
                    }
                    for receipt in &receipts {
                        println!(
                            "{} {:?}: {}",
                            receipt.id,
                            receipt.action,
                            terminal_text(&receipt.result)
                        );
                    }
                },
            )
        }
        Command::Cloud { command } => cloud::run(&profile, command, output),
        Command::Prompts { command } => prompts(&profile, command, output),
        Command::Skills { .. } => {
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
        Command::Computers {
            command: Computers::List,
        } => {
            let computers = pairing::computers(&profile)?;
            let info: Vec<_> = computers
                .iter()
                .map(|computer| json!({"name": computer.name, "status": computer.status}))
                .collect();
            output.print(json!(info), || {
                if computers.is_empty() {
                    println!("No connected computers.");
                }
                for computer in &computers {
                    println!(
                        "{} — {}",
                        terminal_text(&computer.name),
                        terminal_text(&computer.status)
                    );
                }
            })
        }
        Command::Computers {
            command: Computers::Join { name },
        } => {
            ensure!(
                interactive() && !output.json,
                "Joining requires a private interactive terminal."
            );
            let name = match name {
                Some(name) => name,
                None => {
                    let default = device_name();
                    let value =
                        read_prompt(&format!("Computer name [{}]: ", terminal_text(&default)))?;
                    if value.is_empty() {
                        default
                    } else {
                        value
                    }
                }
            };
            ensure!(valid_display(&name), "Choose a valid computer name.");
            let code = rpassword::prompt_password("Six-digit invitation code: ")
                .context("Cannot read a private invitation code.")?;
            ensure!(
                code.len() == 6 && code.bytes().all(|byte| byte.is_ascii_digit()),
                "Enter a six-digit invitation code."
            );
            let result = pairing::join(&profile, &code, &name)
                .map_err(|_| anyhow::anyhow!("Could not join. Check that the invitation is active and both computers are nearby."))?;
            let message = result.replace(&code, "[redacted]");
            println!("{}", terminal_text(&message));
            Ok(())
        }
    }
}

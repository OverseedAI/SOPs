mod skills;

use crate::{
    change_info, interactive, print_change, print_skill_links, read_prompt, receipt_info,
    terminal_text, Approval, Output,
};
use anyhow::{ensure, Context, Result};
use clap::{Args, Subcommand, ValueEnum};
use serde_json::{json, Value};
use sops_core::{cloud, pairing::Edition, profile::Profile};
use std::{
    collections::BTreeSet,
    io::{self, IsTerminal, Read},
    path::PathBuf,
};

const CODE_LIMIT: u64 = 2048;

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Show the saved cloud connection without contacting its server")]
    Local,
    #[command(about = "Show the cloud workspace, devices and outstanding invitations")]
    Status,
    #[command(about = "Show shared skill availability and placement requests")]
    Skills {
        #[arg(long, help = "Refresh this computer's report if reporting is enabled")]
        report: bool,
        #[arg(long, requires = "report", help = "Confirm refreshing the report")]
        yes: bool,
    },
    #[command(about = "Change skill availability reporting on this computer")]
    Reporting {
        setting: AutomaticSetting,
        #[arg(long, help = "Confirm the reporting preference change")]
        yes: bool,
    },
    #[command(about = "Review or send a skill placement request")]
    RequestSkill(skills::Request),
    #[command(about = "Draft, decline or cancel a skill placement request")]
    ResolveSkill(skills::Resolve),
    #[command(about = "Change automatic sync on this computer")]
    Automatic {
        setting: AutomaticSetting,
        #[arg(long, help = "Confirm the local preference change")]
        yes: bool,
    },
    #[command(about = "Run one automatic sync pass and exit")]
    Sync {
        #[arg(long, help = "Confirm running automatic sync")]
        yes: bool,
    },
    #[command(
        about = "Join a cloud workspace after approving its server",
        after_help = "Example: sopsctl cloud join --name Laptop --server https://sync.example.com --code-file ./invite.sops-invite"
    )]
    Join(Join),
    #[command(about = "Save an invitation code to a new file")]
    Invite {
        #[arg(
            long,
            value_name = "NEW_FILE",
            help = "Write the invitation to this new file"
        )]
        output: PathBuf,
        #[arg(long, help = "Create an owner recovery invitation")]
        recovery: bool,
    },
    #[command(about = "Revoke a device's access or cancel an invitation")]
    Revoke {
        #[arg(
            long,
            value_name = "ID",
            required_unless_present = "invite",
            conflicts_with = "invite"
        )]
        device: Option<String>,
        #[arg(long, value_name = "ID", required_unless_present = "device")]
        invite: Option<String>,
        #[arg(long, help = "Confirm revocation of the specified ID")]
        yes: bool,
    },
    #[command(about = "Disconnect this computer from its cloud workspace")]
    Leave {
        #[arg(
            long,
            help = "Forget local credentials while leaving server access active"
        )]
        forget: bool,
        #[arg(long, help = "Confirm leaving or forgetting this connection")]
        yes: bool,
    },
    #[command(about = "List cloud versions")]
    History {
        #[arg(
            long,
            value_name = "VERSION",
            help = "List versions older than this version"
        )]
        before: Option<u64>,
    },
    #[command(about = "Inspect the paths in a cloud version")]
    Version {
        #[arg(value_name = "VERSION")]
        number: u64,
    },
    #[command(about = "List additional local paths available for publication")]
    Choices,
    #[command(
        about = "Review or publish a complete cloud version",
        long_about = "Review or publish a complete cloud version. Each publication includes shared/core.md and the explicitly selected additional paths. Omitting an addition removes it from the cloud version. Local files stay in place. Use --restore to republish a previous version's selection and contents.",
        after_help = "Examples:\n  sopsctl cloud publish --include agents/codex/extra.md --dry-run\n  sopsctl cloud publish --include agents/codex/extra.md --confirm REVIEW_ID\n  sopsctl cloud publish --restore 2 --dry-run"
    )]
    Publish {
        #[arg(
            long,
            value_name = "PATH",
            conflicts_with = "restore",
            help = "Include this additional path (repeatable, see cloud choices)"
        )]
        include: Vec<String>,
        #[arg(
            long,
            value_name = "VERSION",
            help = "Republish a previous version as a new version"
        )]
        restore: Option<u64>,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(
        about = "Review or apply the current cloud version on this computer",
        long_about = "Review or apply the current cloud version on this computer. Select apps with --agent. Without selected apps, review and apply only the incoming sources. Use --overwrite for each existing source or app you explicitly want to replace, then review again before confirming.",
        after_help = "Examples:\n  sopsctl cloud receive 3 --agent codex --dry-run\n  sopsctl cloud receive 3 --agent codex --overwrite codex --dry-run\n  sopsctl cloud receive 3 --agent codex --overwrite codex --confirm REVIEW_ID"
    )]
    Receive(Receive),
}

#[derive(Clone, ValueEnum)]
pub enum AutomaticSetting {
    On,
    Off,
}

#[derive(Args)]
pub struct Join {
    #[arg(long, help = "Name this computer in the cloud workspace")]
    name: String,
    #[arg(
        long,
        value_name = "ORIGIN",
        help = "Approve this exact server origin (required for automation)"
    )]
    server: Option<String>,
    #[arg(
        long,
        value_name = "FILE",
        conflicts_with = "stdin",
        help = "Read the invitation code from this file"
    )]
    code_file: Option<PathBuf>,
    #[arg(long, help = "Read the invitation code from redirected standard input")]
    stdin: bool,
}

#[derive(Args)]
pub struct Receive {
    #[arg(value_name = "VERSION")]
    version: u64,
    #[arg(long, value_name = "AGENT", help = "Apply to this app (repeatable)")]
    agent: Vec<String>,
    #[arg(
        long,
        value_name = "AGENT_OR_PATH",
        help = "Review replacing this app's file or source path (repeatable)"
    )]
    overwrite: Vec<String>,
    #[command(flatten)]
    approval: Approval,
}

fn read_code(input: impl Read) -> Result<String> {
    let mut code = String::new();
    input
        .take(CODE_LIMIT + 1)
        .read_to_string(&mut code)
        .context("Could not read the invitation code as text.")?;
    ensure!(
        code.len() as u64 <= CODE_LIMIT,
        "The invitation code is too long."
    );
    Ok(code)
}

fn join(profile: &Profile, args: Join, output: &Output) -> Result<()> {
    let prompt = interactive() && !output.json;
    ensure!(
        prompt || args.server.is_some(),
        "Pass --server with the exact server origin you approve."
    );
    profile
        .inspect_state()
        .context("Set up this computer with sopsctl init before joining.")?;
    let code = if let Some(path) = args.code_file {
        cloud::read_code(&std::path::absolute(path)?)?
    } else if args.stdin {
        ensure!(
            !io::stdin().is_terminal(),
            "Redirect an invitation file into --stdin, or omit --stdin for a hidden prompt."
        );
        read_code(io::stdin().lock())?
    } else {
        ensure!(
            prompt,
            "Supply the invitation with --code-file or redirected --stdin."
        );
        rpassword::prompt_password("Cloud invitation code: ")
            .context("Could not read the invitation code privately.")?
    };
    let code = code.trim();
    let origin = cloud::inspect_code(profile, code).context(
        "Could not read the server from this invitation. Check that the invitation is valid.",
    )?;
    if let Some(server) = args.server {
        ensure!(server == origin, "The invitation's server differs from --server. Verify the exact origin with the workspace owner.");
    } else if !read_prompt(&format!(
        "Join the cloud workspace at {}? [y/N] ",
        terminal_text(&origin)
    ))?
    .eq_ignore_ascii_case("y")
    {
        return Ok(());
    }
    let connection = cloud::join(profile, code, &args.name)?;
    output.print(json!(connection), || print_connection(&connection))
}

fn print_connection(connection: &cloud::Connection) {
    println!(
        "Workspace {} at {}. Device {}.",
        terminal_text(&connection.workspace),
        terminal_text(&connection.origin),
        terminal_text(&connection.device)
    );
    if connection.pending {
        println!("Connection pending. Retry joining with the same invitation.");
    }
    if let Some(version) = connection.applied {
        println!("Applied version: {version}");
    }
}

fn acknowledge(yes: bool, question: &str, output: &Output) -> Result<bool> {
    if yes {
        return Ok(true);
    }
    ensure!(
        interactive() && !output.json,
        "Pass --yes to confirm this action."
    );
    Ok(read_prompt(&format!("{question} [y/N] "))?.eq_ignore_ascii_case("y"))
}

fn active_connection(profile: &Profile) -> Result<cloud::Connection> {
    let connection = cloud::local(profile)
        .context("Could not read the saved cloud connection.")?
        .context("Join a cloud workspace with sopsctl cloud join first.")?;
    ensure!(
        !connection.pending,
        "Connection pending. Retry joining with the same invitation."
    );
    Ok(connection)
}

fn print_preferences(preferences: &cloud::Preferences) {
    let setting = if preferences.enabled { "on" } else { "off" };
    println!("Automatic sync is {setting} on this computer.");
    if preferences.enabled && !preferences.ready {
        println!("Automatic sync is waiting for the first version review.");
    }
    if preferences.queued {
        println!("Local changes are queued to share.");
    }
}

fn preference_info(preferences: &cloud::Preferences) -> Value {
    json!(preferences)
}

fn edition_info(edition: &Edition, show_text: bool) -> Value {
    let mut info = json!({
        "name": edition.name,
        "revision": edition.revision,
        "paths": edition.files.keys().collect::<Vec<_>>(),
        "fileCount": edition.files.len(),
    });
    if show_text {
        info["files"] = json!(edition.files);
    }
    info
}

fn publish(
    profile: &Profile,
    include: Vec<String>,
    restore: Option<u64>,
    confirm: Option<&str>,
    output: &Output,
) -> Result<()> {
    let connection = cloud::local(profile)
        .context("Could not read the saved cloud connection.")?
        .context("Join a cloud workspace with sopsctl cloud join first.")?;
    let publication = cloud::publish(profile, include.into_iter().collect(), restore, confirm)?;
    let before = publication.before.as_ref();
    let after = &publication.after;
    let removed: Vec<_> = before
        .into_iter()
        .flat_map(|edition| edition.files.keys())
        .filter(|path| !after.files.contains_key(*path))
        .collect();
    output.print(
        json!({
            "destination": connection.origin, "workspace": connection.workspace,
            "parent": publication.parent, "restore": restore, "reviewId": publication.token,
            "connectedComputers": publication.recipients.len(), "lastMatched": connection.applied,
            "published": publication.published, "removedPaths": removed,
            "automatic": publication.automatic, "targets": publication.targets,
            "before": before.map(|edition| edition_info(edition, output.show_text)),
            "after": edition_info(after, output.show_text),
        }),
        || {
            if let Some(version) = publication.published {
                println!("Published cloud version {version}.");
                return;
            }
            println!(
                "Review publication to workspace {} at {} (current version {}).",
                terminal_text(&connection.workspace),
                terminal_text(&connection.origin),
                publication.parent
            );
            println!(
                "{} connected computers and future invitees can read published history.",
                publication.recipients.len()
            );
            if restore.is_none() && publication.automatic {
                println!("Future saves to these files sync automatically. Local app targets: {:?}", publication.targets);
            }
            if restore.is_none() && publication.parent > connection.applied.unwrap_or(0) {
                println!("The latest version hasn't been applied here. Check whether these changes undo someone else's work.");
            }
            for (path, text) in &after.files {
                let previous = before.and_then(|edition| edition.files.get(path));
                let action = match previous {
                    Some(previous) if previous == text => "Keep",
                    Some(_) => "Update",
                    None => "Add",
                };
                println!("{action} {}", terminal_text(path));
                if output.show_text && previous != Some(text) {
                    if let Some(previous) = previous {
                        println!("Before:\n{}", terminal_text(previous));
                    }
                    println!("After:\n{}", terminal_text(text));
                }
            }
            for path in &removed {
                println!("Remove from cloud version: {}", terminal_text(path));
                if output.show_text {
                    if let Some(previous) = before.and_then(|edition| edition.files.get(*path)) {
                        println!("Before:\n{}", terminal_text(previous));
                    }
                }
            }
            println!("Review ID: {}", publication.token);
        },
    )
}

fn receive(profile: &Profile, args: Receive, output: &Output) -> Result<()> {
    let destination = profile
        .inspect_state()
        .context("Set up this computer before applying cloud instructions.")?
        .state
        .setup
        .root;
    let targets: BTreeSet<_> = args.agent.into_iter().collect();
    let automatic = cloud::preferences(profile)?.enabled;
    let (incoming, receipt) = cloud::receive(
        profile,
        args.version,
        targets.clone(),
        args.overwrite.into_iter().collect(),
        args.approval.confirm.as_deref(),
    )?;
    let plan = &incoming.plan;
    let can_confirm = plan.can_confirm() && incoming.conflicts.is_empty();
    let apps: Vec<_> = incoming
        .apps
        .iter()
        .map(|app| {
            json!({
                "id": app.agent.id, "destination": app.agent.output,
                "enabled": app.agent.enabled, "installed": app.installed,
                "exists": app.exists, "managed": app.managed, "hasProblem": app.problem.is_some(),
            })
        })
        .collect();
    output.print(
        json!({
            "version": args.version, "destination": destination, "targets": targets, "automatic": automatic,
            "reviewId": plan.token, "canConfirm": can_confirm, "blockedCount": plan.blocked.len(),
            "paths": incoming.files.keys().collect::<Vec<_>>(), "fileCount": incoming.files.len(),
            "conflicts": incoming.conflicts, "draftPaths": incoming.drafts.keys().collect::<Vec<_>>(),
            "changes": plan.changes.iter().map(|change| change_info(change, output.show_text)).collect::<Vec<_>>(),
            "links": plan.links, "sharedLinks": plan.shared_links, "retainedFolders": plan.retained,
            "apps": apps, "receipt": receipt.as_ref().map(receipt_info),
        }),
        || {
            if let Some(receipt) = &receipt {
                println!("Applied cloud version {}. Receipt: {}", args.version, receipt.id);
                return;
            }
            println!("Review cloud version {} in {}", args.version, terminal_text(&destination.to_string_lossy()));
            if automatic {
                println!("Future saves to these files and updates to the selected apps will sync automatically.");
            }
            for change in &plan.changes {
                print_change(change, output.show_text);
            }
            print_skill_links(plan);
            for folder in &plan.retained {
                println!("Keep the local folder unmanaged: {}", terminal_text(&folder.to_string_lossy()));
            }
            for path in &incoming.conflicts {
                println!("Existing source or draft needs approval: {}", terminal_text(path));
            }
            if !can_confirm {
                println!("The review has {} blockers. Resolve conflicts or choose specific replacements with --overwrite.", plan.blocked.len());
            }
            println!("Review ID: {}", plan.token);
        },
    )
}

pub fn run(profile: &Profile, command: Command, output: &Output) -> Result<()> {
    match command {
        Command::Local => {
            let connection =
                cloud::local(profile).context("Could not read the saved cloud connection.")?;
            let preferences = connection
                .as_ref()
                .filter(|connection| !connection.pending)
                .map(|_| cloud::preferences(profile))
                .transpose()?;
            output.print(
                json!({"connection": connection, "automatic": preferences.as_ref().map(preference_info)}),
                || {
                    match &connection {
                        Some(connection) => print_connection(connection),
                        None => println!("No cloud connection is saved on this computer."),
                    }
                    if let Some(preferences) = &preferences {
                        print_preferences(preferences);
                    }
                },
            )
        }
        Command::Join(args) => join(profile, args, output),
        Command::Status => {
            let status = cloud::status(profile)?;
            let preferences = cloud::preferences(profile)?;
            let mut info = json!(status);
            info["automatic"] = preference_info(&preferences);
            output.print(info, || {
                print_preferences(&preferences);
                println!(
                    "Workspace {} at {}",
                    terminal_text(&status.workspace),
                    terminal_text(&status.origin)
                );
                println!(
                    "This device: {}. Owner: {}",
                    terminal_text(&status.device),
                    status.owner
                );
                println!(
                    "Current version: {}. Applied version: {}",
                    status.head,
                    status
                        .applied
                        .map_or_else(|| "none".into(), |version| version.to_string())
                );
                for device in &status.devices {
                    println!(
                        "Device {}: {}{}",
                        terminal_text(&device.device),
                        terminal_text(&device.name),
                        if device.owner { " (owner)" } else { "" }
                    );
                }
                for invite in &status.invites {
                    println!(
                        "{} invitation {} expires at Unix time {}",
                        if invite.recovery {
                            "Recovery"
                        } else {
                            "Device"
                        },
                        terminal_text(&invite.id),
                        invite.expires
                    );
                }
            })
        }
        Command::Skills { report, yes } => skills::activity(profile, report, yes, output),
        Command::Reporting { setting, yes } => skills::reporting(
            profile,
            matches!(setting, AutomaticSetting::On),
            yes,
            output,
        ),
        Command::RequestSkill(args) => skills::request(profile, args, output),
        Command::ResolveSkill(args) => skills::resolve(profile, args, output),
        Command::Automatic { setting, yes } => {
            let connection = active_connection(profile)?;
            let enabled = matches!(setting, AutomaticSetting::On);
            let setting = if enabled { "on" } else { "off" };
            if !acknowledge(
                yes,
                &format!("Turn automatic sync {setting} on this computer?"),
                output,
            )? {
                return Ok(());
            }
            let preferences = cloud::set_automatic(profile, &connection.device, enabled)?;
            output.print(json!({"automatic": preference_info(&preferences)}), || {
                print_preferences(&preferences);
            })
        }
        Command::Sync { yes } => {
            let connection = active_connection(profile)?;
            if !acknowledge(
                yes,
                "Run automatic sync once? This may share queued local changes or apply a cloud update.",
                output,
            )? {
                return Ok(());
            }
            let report = cloud::sync(profile, &connection.device)?;
            output.print(json!(report), || {
                println!("{}", terminal_text(&report.message));
                if report.state != cloud::SyncState::Off {
                    println!("Current version: {}", report.head);
                }
            })
        }
        Command::Invite {
            recovery,
            output: path,
        } => {
            let destination = std::path::absolute(path)?;
            let invite = cloud::invite_file(profile, recovery, &destination)?;
            output.print(
                json!({"destination": destination, "invitation": invite}),
                || {
                    println!(
                        "Saved invitation {} to {}. Expires at Unix time {}.",
                        terminal_text(&invite.id),
                        terminal_text(&destination.to_string_lossy()),
                        invite.expires
                    );
                },
            )
        }
        Command::Revoke {
            device,
            invite,
            yes,
        } => {
            let (id, invitation) = match (device, invite) {
                (Some(id), None) => (id, false),
                (None, Some(id)) => (id, true),
                _ => anyhow::bail!("Choose exactly one ID with --device or --invite."),
            };
            let kind = if invitation {
                "invitation"
            } else {
                "device access"
            };
            if acknowledge(
                yes,
                &format!("Revoke {kind} for {}?", terminal_text(&id)),
                output,
            )? {
                cloud::revoke(profile, &id, invitation)?;
                output.print(
                    json!({"id": id, "invitation": invitation, "revoked": true}),
                    || println!("Revoked {kind}."),
                )?;
            }
            Ok(())
        }
        Command::Leave { forget, yes } => {
            let question = if forget {
                "Forget the local cloud credentials? This device will retain access on the server."
            } else {
                "Disconnect this device from its cloud workspace? Local files will stay in place."
            };
            if acknowledge(yes, question, output)? {
                cloud::leave(profile, forget)?;
                output.print(json!({"left": !forget, "forgot": forget}), || {
                    if forget {
                        println!("Forgot local cloud credentials. Server access remains active.");
                    } else {
                        println!("Disconnected this device from its cloud workspace.");
                    }
                })?;
            }
            Ok(())
        }
        Command::History { before } => {
            let history = cloud::history(profile, before)?;
            output.print(json!(history), || {
                if history.is_empty() {
                    println!("No cloud versions found.");
                }
                for version in &history {
                    println!(
                        "Version {} by device {} at Unix time {}",
                        version.version,
                        terminal_text(&version.device),
                        version.created
                    );
                }
            })
        }
        Command::Version { number } => {
            let edition = cloud::version(profile, number)?;
            let mut info = edition_info(&edition, output.show_text);
            info["version"] = json!(number);
            output.print(info, || {
                println!("Cloud version {number}");
                for (path, text) in &edition.files {
                    println!("{}", terminal_text(path));
                    if output.show_text {
                        println!("{}", terminal_text(text));
                    }
                }
            })
        }
        Command::Choices => {
            let paths = cloud::choices(profile)?;
            output.print(json!({"paths": paths}), || {
                if paths.is_empty() {
                    println!("No additional paths are available to share.");
                }
                for path in &paths {
                    println!("{}", terminal_text(path));
                }
            })
        }
        Command::Publish {
            include,
            restore,
            approval,
        } => publish(
            profile,
            include,
            restore,
            approval.confirm.as_deref(),
            output,
        ),
        Command::Receive(args) => receive(profile, args, output),
    }
}

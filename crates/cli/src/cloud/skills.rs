use super::{acknowledge, active_connection};
use crate::{terminal_text, Approval, Output};
use anyhow::{ensure, Context, Result};
use clap::{Args, ValueEnum};
use serde_json::{json, Value};
use sops_core::{cloud, profile::Profile};

#[derive(Args)]
pub struct Request {
    #[arg(long, value_name = "DEVICE_ID")]
    target: String,
    #[arg(long)]
    version: u64,
    #[arg(long, value_name = "SKILL_ID")]
    skill: String,
    #[arg(long, value_name = "APP_ID")]
    app: String,
    action: Placement,
    #[command(flatten)]
    approval: Approval,
}

#[derive(Clone, ValueEnum)]
enum Placement {
    Add,
    Remove,
}

#[derive(Args)]
pub struct Resolve {
    #[arg(value_name = "REQUEST_ID")]
    id: String,
    decision: Decision,
    #[arg(
        long,
        value_name = "ID",
        help = "Confirm the review ID shown by cloud skills"
    )]
    confirm: String,
}

#[derive(Clone, Copy, ValueEnum)]
enum Decision {
    Draft,
    Decline,
    Cancel,
}

pub(super) fn activity(profile: &Profile, report: bool, yes: bool, output: &Output) -> Result<()> {
    let connection = active_connection(profile)?;
    if report {
        ensure!(
            connection.skill_reporting,
            "Skill reporting is off. Use sopsctl cloud reporting on to enable it."
        );
        if !acknowledge(
            yes,
            "Share updated app names and availability for already shared skills with workspace members?",
            output,
        )? {
            return Ok(());
        }
    }
    let activity = cloud::skill_activity(profile, &connection.device, report)?;
    let info = serde_json::to_value(&activity)?;
    output.print(info.clone(), || print_activity(&info))
}

fn print_activity(info: &Value) {
    if info["supported"].as_bool() == Some(false) {
        println!("This workspace does not support skill availability reports.");
        return;
    }
    let setting = if info["reporting"].as_bool() == Some(true) {
        "on"
    } else {
        "off"
    };
    println!(
        "Skill reporting is {setting}. Current workspace version {}.",
        info["head"]
    );
    if info["ready"].as_bool() == Some(false) {
        println!("Skill reporting is waiting for this computer to match the shared version.");
    }
    print_computers(&info["computers"]);
    for request in info["requests"].as_array().into_iter().flatten() {
        let action = if request["add"].as_bool() == Some(true) {
            "Add"
        } else {
            "Remove"
        };
        println!(
            "Request {} · {} · {} skill {} for app {} · from {} to {} · version {}",
            field(request, "id"),
            field(request, "decision"),
            action,
            field(request, "skill"),
            field(request, "app"),
            field(request, "sender"),
            field(request, "target"),
            request["version"],
        );
        println!("  Review ID: {}", field(request, "proof"));
    }
}

fn print_computers(computers: &Value) {
    let Some(computers) = computers
        .as_array()
        .filter(|computers| !computers.is_empty())
    else {
        println!("Skill availability is unknown. No computer reports are available.");
        return;
    };
    for computer in computers {
        if computer["updated"].is_null() {
            println!(
                "{} ({}) · Unknown · no report",
                field(computer, "name"),
                field(computer, "device")
            );
            continue;
        }
        let stale = if computer["stale"].as_bool() == Some(true) {
            " · stale"
        } else {
            ""
        };
        println!(
            "{} ({}) · version {} · reported at Unix time {}{}",
            field(computer, "name"),
            field(computer, "device"),
            computer["version"],
            computer["updated"],
            stale,
        );
        for app in computer["agents"].as_array().into_iter().flatten() {
            println!("  {} ({})", field(app, "name"), field(app, "id"));
            if let Some(skills) = app["skills"].as_object() {
                for (skill, availability) in skills {
                    println!(
                        "    {}: {}",
                        terminal_text(skill),
                        terminal_text(availability.as_str().unwrap_or("Unknown"))
                    );
                }
            }
        }
    }
}

fn field(value: &Value, key: &str) -> String {
    terminal_text(value[key].as_str().unwrap_or("Unknown"))
}

pub(super) fn reporting(
    profile: &Profile,
    enabled: bool,
    yes: bool,
    output: &Output,
) -> Result<()> {
    let connection = active_connection(profile)?;
    let question = if enabled {
        "Share app names and availability for already shared skills with workspace members?"
    } else {
        "Turn off skill reporting and withdraw this computer's report and requests?"
    };
    if !acknowledge(yes, question, output)? {
        return Ok(());
    }
    cloud::set_skill_reporting(profile, &connection.device, enabled)?;
    let setting = if enabled { "on" } else { "off" };
    output.print(json!({"reporting": enabled}), || {
        println!("Skill reporting is {setting} on this computer.");
    })
}

pub(super) fn request(profile: &Profile, args: Request, output: &Output) -> Result<()> {
    let connection = active_connection(profile)?;
    let change = cloud::SkillChange {
        target: args.target,
        version: args.version,
        skill: args.skill,
        app: args.app,
        add: matches!(args.action, Placement::Add),
    };
    let review = cloud::request_skill(
        profile,
        &connection.device,
        &change,
        args.approval.confirm.as_deref(),
    )?;
    let mut info = serde_json::to_value(&review)?;
    info["reviewId"] = json!(review.token);
    output.print(info, || {
        if let Some(id) = &review.sent {
            println!("Sent skill placement request {}.", terminal_text(id));
            return;
        }
        let action = if change.add { "add" } else { "remove" };
        println!(
            "Request to {action} skill {} for {} ({}) on {} ({}) at version {}.",
            terminal_text(&change.skill),
            terminal_text(&review.app_name),
            terminal_text(&change.app),
            terminal_text(&review.target_name),
            terminal_text(&change.target),
            change.version,
        );
        println!("Review ID: {}", terminal_text(&review.token));
    })
}

pub(super) fn resolve(profile: &Profile, args: Resolve, output: &Output) -> Result<()> {
    let connection = active_connection(profile)?;
    let activity = cloud::skill_activity(profile, &connection.device, false)?;
    let info = serde_json::to_value(&activity)?;
    let request = info["requests"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|request| request["id"].as_str() == Some(args.id.as_str()))
        .context("Request is unavailable. Check sopsctl cloud skills for current requests.")?;
    ensure!(
        request["proof"].as_str() == Some(args.confirm.as_str()) && !args.confirm.is_empty(),
        "The review ID differs. Run sopsctl cloud skills and confirm the current review ID."
    );
    let (decision, label, message) = match args.decision {
        Decision::Draft => (
            cloud::SkillDecision::Draft,
            "draft",
            "Created a local draft. Review and apply it to change app files.",
        ),
        Decision::Decline => (
            cloud::SkillDecision::Decline,
            "decline",
            "Declined the skill placement request.",
        ),
        Decision::Cancel => (
            cloud::SkillDecision::Cancel,
            "cancel",
            "Canceled or dismissed the skill placement request.",
        ),
    };
    cloud::resolve_skill_request(
        profile,
        &connection.device,
        &args.id,
        decision,
        &args.confirm,
    )?;
    output.print(json!({"id": args.id, "decision": label}), || {
        println!("{message}")
    })
}

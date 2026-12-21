use clap::{Args, Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about = "Manage SOPs instructions on this computer")]
pub struct Cli {
    #[arg(long, global = true, help = "Return redacted JSON")]
    pub json: bool,
    #[arg(
        long,
        global = true,
        help = "Include private text in the requested output"
    )]
    pub show_text: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    #[command(about = "Inspect local setup and managed apps")]
    Status,
    #[command(about = "Review and set up this computer")]
    Init {
        #[arg(long)]
        name: String,
        #[arg(long)]
        folder: Option<PathBuf>,
        #[arg(long, requires = "folder")]
        host: Option<String>,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "Review and change management for an app")]
    Configure {
        #[arg(long)]
        agent: String,
        #[arg(long, conflicts_with = "disable", required_unless_present = "disable")]
        enable: bool,
        #[arg(long)]
        disable: bool,
        #[arg(long, requires = "enable")]
        create_dirs: bool,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "Edit a private draft")]
    Edit {
        #[command(flatten)]
        scope: Scope,
        #[arg(long, help = "Read the new draft from standard input")]
        stdin: bool,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "Append a note to a private draft")]
    Append {
        #[command(flatten)]
        scope: Scope,
        #[arg(long, help = "Read the note from standard input")]
        stdin: bool,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "Preview combined instructions including drafts")]
    Preview {
        #[arg(long)]
        agent: String,
        #[arg(long, required = true)]
        here: bool,
        #[arg(long, help = "Include the contributing sources")]
        sources: bool,
    },
    #[command(about = "Review proposed local changes")]
    Review(Targets),
    #[command(about = "Apply reviewed changes on this computer")]
    Apply {
        #[command(flatten)]
        targets: Targets,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "List local change receipts")]
    History,
    #[command(about = "Review and restore files from a receipt")]
    Restore {
        #[arg(value_name = "RECEIPT")]
        receipt: String,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "List, install, disable or enable skills")]
    Skills {
        #[command(subcommand)]
        command: Skills,
    },
    #[command(about = "Find saved prompts on this computer")]
    Prompts {
        #[command(subcommand)]
        command: Prompts,
    },
    #[command(about = "List or join nearby computers")]
    Computers {
        #[command(subcommand)]
        command: Computers,
    },
    #[command(about = "Manage cloud sharing and review shared versions")]
    Cloud {
        #[command(subcommand)]
        command: crate::cloud::Command,
    },
}

#[derive(Subcommand)]
pub enum Skills {
    List,
    #[command(about = "Pause a saved skill without removing its assignments")]
    Disable {
        id: String,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "Restore a disabled skill and its assignments")]
    Enable {
        id: String,
        #[command(flatten)]
        approval: Approval,
    },
    #[command(about = "Install a public GitHub skill and its files without applying other drafts")]
    Install {
        #[arg(value_name = "GITHUB_URL")]
        url: String,
        #[arg(
            long,
            value_name = "PATH",
            help = "Choose a skill folder relative to the repository root"
        )]
        skill: Option<String>,
        #[arg(long, help = "Override the local skill folder name")]
        name: Option<String>,
        #[arg(
            long,
            required_unless_present = "sources_only",
            conflicts_with = "sources_only",
            help = "Copy to a connected app on this computer. Repeat for more apps"
        )]
        agent: Vec<String>,
        #[arg(long, help = "Install in the shared skill library only")]
        sources_only: bool,
        #[command(flatten)]
        approval: Approval,
    },
}

#[derive(Subcommand)]
pub enum Prompts {
    #[command(about = "List saved prompts, optionally matching a phrase")]
    List { query: Option<String> },
    #[command(about = "Read one saved prompt with --show-text")]
    Show { id: String },
}

#[derive(Subcommand)]
pub enum Computers {
    List,
    Join {
        #[arg(long)]
        name: Option<String>,
    },
}

#[derive(Args)]
pub struct Approval {
    #[arg(
        long,
        conflicts_with = "confirm",
        help = "Show the review without applying it"
    )]
    pub dry_run: bool,
    #[arg(
        long,
        value_name = "ID",
        help = "Confirm the exact ID from a fresh review"
    )]
    pub confirm: Option<String>,
}

#[derive(Args)]
#[group(multiple = true, required = true)]
pub struct Scope {
    #[arg(long, conflicts_with_all = ["agent", "here"])]
    pub shared: bool,
    #[arg(long)]
    pub agent: Option<String>,
    #[arg(long, help = "Limit the draft to this computer")]
    pub here: bool,
}

#[derive(Args)]
pub struct Targets {
    #[arg(long, value_name = "SKILL_ID", group = "target", requires = "here", conflicts_with_all = ["all", "agent", "sources_only", "overwrite"], help = "Apply only this skill’s drafted copy selection")]
    pub copies_for: Option<String>,
    #[arg(long, group = "target", requires = "here", conflicts_with_all = ["all", "sources_only"])]
    pub agent: Option<String>,
    #[arg(
        long,
        group = "target",
        requires = "here",
        conflicts_with = "sources_only"
    )]
    pub all: bool,
    #[arg(long, requires = "target")]
    pub here: bool,
    #[arg(
        long,
        conflicts_with = "here",
        help = "Apply sources without writing generated files"
    )]
    pub sources_only: bool,
    #[arg(
        long,
        requires = "here",
        conflicts_with_all = ["sources_only", "copies_for"],
        help = "Update app instructions from saved files, leaving all drafts and skills alone"
    )]
    pub saved_instructions: bool,
    #[arg(
        long,
        value_name = "AGENT",
        requires = "here",
        help = "Include replacement of an existing file in the review"
    )]
    pub overwrite: Vec<String>,
}

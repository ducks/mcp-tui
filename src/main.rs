mod ui;
use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use mcp_tui::{
    client::Client,
    profile::{Profile, Server},
    security::{Permissions, Policy, clean},
};
use std::{
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
};

#[derive(Parser)]
#[command(
    version,
    about = "Browse MCP services without an agent or inference provider"
)]
struct Cli {
    #[arg(long, global = true)]
    read_only: bool,
    /// Approve a tool for direct read calls on this connection (repeatable).
    #[arg(long, global = true)]
    allow_read: Vec<String>,
    /// Explicit approval to launch the locally configured executable.
    #[arg(long, global = true)]
    allow_stdio: bool,
    #[command(subcommand)]
    command: Option<Command>,
}
#[derive(Subcommand)]
enum Command {
    Connect {
        url: Option<String>,
        #[arg(long)]
        stdio: Option<String>,
        #[arg(last = true)]
        args: Vec<String>,
    },
    Profiles {
        #[command(subcommand)]
        command: Profiles,
    },
    Servers {
        #[command(subcommand)]
        command: Servers,
    },
    Login {
        profile: String,
    },
    Logout {
        profile: String,
    },
    Doctor {
        profile: String,
    },
}
#[derive(Subcommand)]
enum Profiles {
    List,
    Validate { path: PathBuf },
    Run { path: String },
}
#[derive(Subcommand)]
enum Servers {
    List,
}
fn resolve(name: &str) -> Result<Profile> {
    let direct = Path::new(name);
    if direct.is_file() {
        return Profile::load(direct);
    }
    let base = config_dir();
    let path = base.join("profiles").join(format!("{name}.toml"));
    Profile::load(&path).with_context(|| format!("No profile at {}", path.display()))
}
fn config_dir() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config")
        })
        .join("mcp-tui")
}
fn list_profiles() -> Result<()> {
    let dir = config_dir().join("profiles");
    if dir.is_dir() {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|s| s == "toml") {
                match Profile::load(&path) {
                    Ok(p) => println!(
                        "{}\t{}\t{}",
                        clean(&path.display().to_string()),
                        clean(&p.profile.name),
                        clean(&p.server.destination())
                    ),
                    Err(_) => println!("{}\tINVALID", clean(&path.display().to_string())),
                }
            }
        }
    }
    Ok(())
}
fn approve_server(server: &Server, policy: &mut Policy) -> Result<()> {
    let permissions = Permissions::load(&config_dir().join("permissions.toml"))?;
    if server.transport == "http" {
        policy
            .approved_reads
            .extend(permissions.reads_for(server.url.as_deref().context("Missing URL")?));
    }
    println!("Destination: {}", clean(&server.destination()));
    if !policy.approved_reads.is_empty() {
        println!(
            "Approved reads: {}",
            clean(
                &policy
                    .approved_reads
                    .iter()
                    .cloned()
                    .collect::<Vec<_>>()
                    .join(", ")
            )
        );
    }
    if server.transport == "stdio" && !policy.allow_stdio {
        if !io::stdin().is_terminal() {
            bail!("Use --allow-stdio to explicitly approve this executable");
        }
        print!("Launch this local executable? Type yes: ");
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        if answer.trim() != "yes" {
            bail!("Launch cancelled");
        }
        policy.allow_stdio = true;
    }
    Ok(())
}
#[tokio::main]
async fn main() {
    if let Err(e) = run().await {
        eprintln!("{}", clean(&format!("{e:#}")));
        std::process::exit(1);
    }
}
async fn run() -> Result<()> {
    let cli = Cli::parse();
    let mut policy = Policy {
        read_only: cli.read_only,
        approved_reads: cli.allow_read.into_iter().collect(),
        allow_stdio: cli.allow_stdio,
    };
    let (server, profile) = match cli.command {
        Some(Command::Profiles {
            command: Profiles::List,
        })
        | Some(Command::Servers {
            command: Servers::List,
        }) => return list_profiles(),
        Some(Command::Profiles {
            command: Profiles::Validate { path },
        }) => {
            let p = Profile::load(&path)?;
            println!(
                "Valid v1 profile: {}. Tool/schema compatibility is checked on connection.",
                clean(&p.profile.name)
            );
            return Ok(());
        }
        Some(Command::Login { profile }) => {
            let p = resolve(&profile)?;
            if p.server.auth != "oauth" {
                bail!("This profile does not use OAuth");
            }
            return mcp_tui::auth::login(
                p.server.url.as_deref().context("Missing URL")?,
                &p.server.scopes,
                p.server.client_id.as_deref(),
            )
            .await;
        }
        Some(Command::Logout { profile }) => {
            let p = resolve(&profile)?;
            mcp_tui::auth::logout(p.server.url.as_deref().context("Missing URL")?).await?;
            println!(
                "Local credentials removed. Use the provider's connected-app settings to revoke server access."
            );
            return Ok(());
        }
        Some(Command::Doctor { profile }) => {
            let p = resolve(&profile)?;
            approve_server(&p.server, &mut policy)?;
            let client = Client::connect(&p.server, &policy).await?;
            let catalog = client.discover().await?;
            println!(
                "Connected. Tools: {}; resources: {}; templates: {}; prompts: {}",
                catalog.tools.len(),
                catalog.resources.len(),
                catalog.templates.len(),
                catalog.prompts.len()
            );
            println!("{}", mcp_tui::render::raw(&catalog.info));
            for v in &p.views {
                println!(
                    "{}: {}",
                    clean(&v.id),
                    if catalog.tools.iter().any(|t| t["name"] == v.tool) {
                        "available"
                    } else {
                        "unavailable"
                    }
                );
            }
            client.close().await;
            return Ok(());
        }
        Some(Command::Connect { url, stdio, args }) => {
            if let Some(command) = stdio {
                if url.is_some() {
                    bail!("Choose URL or --stdio");
                }
                let server = Server {
                    transport: "stdio".into(),
                    command: Some(command),
                    args,
                    ..Server::http(String::new())
                };
                (
                    Server {
                        url: None,
                        ..server
                    },
                    None,
                )
            } else {
                (Server::http(url.context("Provide URL or --stdio")?), None)
            }
        }
        Some(Command::Profiles {
            command: Profiles::Run { path },
        }) => {
            let p = resolve(&path)?;
            (p.server.clone(), Some(p))
        }
        None => {
            println!(
                "Choose a profile with: mcp-tui profiles run <name-or-path>\nSign in with: mcp-tui login <name-or-path>\n"
            );
            return list_profiles();
        }
    };
    server.validate()?;
    approve_server(&server, &mut policy)?;
    println!("Connecting and discovering capabilities…");
    let client = Client::connect(&server, &policy).await?;
    let catalog = client.discover().await?;
    ui::run(client, catalog, profile, policy, server.destination()).await
}

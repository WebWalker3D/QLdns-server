// SPDX-License-Identifier: CPAL-1.0
//
// The contents of this file are subject to the Common Public Attribution License Version 1.0
// (the “License”); you may not use this file except in compliance with the License. You may
// obtain a copy of the License at https://opensource.org/license/CPAL-1.0. The License is
// based on the Mozilla Public License Version 1.1 but Sections 14 and 15 have been added to
// cover use of software over a computer network and provide for limited attribution for the
// Original Developer. In addition, Exhibit A has been modified to be consistent with Exhibit
// B.
// Software distributed under the License is distributed on an “AS IS” basis, WITHOUT WARRANTY
// OF ANY KIND, either express or implied. See the License for the specific language governing
// rights and limitations under the License.
// The Original Code is QLdns-server.
// The Original Developer is the Initial Developer.
// The Initial Developer of the Original Code is Blaine Bouvier. All portions of the code
// written by Blaine Bouvier are Copyright (c) 2026 Blaine Bouvier. All Rights Reserved.
// Contributor: none designated in this notice.

use clap::{Parser, Subcommand};
use quantum_leap::qldns;
use std::path::PathBuf;

#[derive(Parser)]
#[command(name="qldns-server",version=env!("CARGO_PKG_VERSION"),about="QLdns authoritative server — QLdns-server by Blaine Bouvier (CPAL-1.0)")]
struct Args {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Serve an authoritative zone over authenticated Quantum Leap suite 2.
    Serve {
        #[arg(long, default_value = "/etc/qldns/server.json")]
        config: PathBuf,
    },
    /// Validate configuration, key permissions, records and QLH1 profiles.
    Check {
        #[arg(long, default_value = "/etc/qldns/server.json")]
        config: PathBuf,
    },
    /// Create a new ML-DSA-65 identity without replacing existing files.
    Keygen {
        #[arg(long)]
        secret: PathBuf,
        #[arg(long)]
        public: PathBuf,
    },
    /// Initialize an empty .ql zone and fresh resolver identity.
    Init {
        #[arg(long)]
        directory: PathBuf,
        #[arg(long, default_value = "127.0.0.1:5354")]
        listen: String,
    },
}
fn run() -> std::io::Result<()> {
    match Args::parse().command {
        Command::Serve { config } => qldns_server::server::run(&config),
        Command::Check { config } => {
            qldns_server::server::Config::load(&config)?;
            println!("QLdns server configuration is valid");
            Ok(())
        }
        Command::Keygen { secret, public } => {
            qldns::keygen(&secret, &public)?;
            println!("Created {} and {}", secret.display(), public.display());
            Ok(())
        }
        Command::Init { directory, listen } => {
            let path = qldns_server::server::init(&directory, &listen)?;
            println!("{}", path.display());
            Ok(())
        }
    }
}
fn main() {
    if let Err(error) = run() {
        eprintln!("qldns-server: {error}");
        std::process::exit(1);
    }
}

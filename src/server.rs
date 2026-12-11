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

//! Authoritative QLdns service. Zone updates are local administrative operations.

use quantum_leap::qldns::{
    invalid,
    protocol::{self, Request, Response, Zone},
    read_json, relative_to, transport,
};
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    net::UdpSocket,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, atomic::AtomicBool},
    time::{Duration, SystemTime},
};
use zeroize::Zeroizing;

fn default_sessions() -> usize {
    64
}
fn default_per_ip() -> usize {
    8
}
fn default_timeout() -> u64 {
    10000
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub version: u8,
    pub listen: String,
    pub identity: PathBuf,
    pub zone: PathBuf,
    #[serde(default = "default_sessions")]
    pub max_sessions: usize,
    #[serde(default = "default_per_ip")]
    pub per_ip_sessions: usize,
    #[serde(default = "default_timeout")]
    pub timeout_ms: u64,
}

impl Config {
    pub fn load(path: &Path) -> io::Result<Self> {
        let mut config: Self = read_json(path, 65536)?;
        if config.version != 1
            || !(1..=1024).contains(&config.max_sessions)
            || config.per_ip_sessions == 0
            || config.per_ip_sessions > config.max_sessions
            || !(500..=30000).contains(&config.timeout_ms)
        {
            return Err(invalid(
                "invalid server version, session bounds or timeout (500..30000 ms)",
            ));
        }
        protocol::numeric_endpoint(&config.listen)?;
        config.identity = relative_to(path, &config.identity);
        config.zone = relative_to(path, &config.zone);
        let seed = Zeroizing::new(quantum_leap::files::read_regular(
            &config.identity,
            32,
            true,
        )?);
        quantum_leap::crypto::identity(&seed)?;
        ZoneStore::load(&config.zone)?;
        Ok(config)
    }
}

// Atomic deployments can preserve mtime and length. Inode/device plus ctime
// distinguish those replacements and in-place edits with restored timestamps.
type Stamp = (SystemTime, u64, u64, u64, i64, i64);
fn stamp(path: &Path) -> io::Result<Stamp> {
    let metadata = fs::symlink_metadata(path)?;
    if !metadata.is_file() {
        return Err(invalid("zone must be a regular file"));
    }
    Ok((
        metadata.modified()?,
        metadata.len(),
        metadata.dev(),
        metadata.ino(),
        metadata.ctime(),
        metadata.ctime_nsec(),
    ))
}

fn read_zone_snapshot(path: &Path) -> io::Result<(Zone, Stamp)> {
    for _ in 0..3 {
        let before = stamp(path)?;
        let zone: Zone = read_json(path, protocol::MAX_ZONE)?;
        let after = stamp(path)?;
        if before != after {
            continue;
        }
        zone.validate()?;
        return Ok((zone, after));
    }
    Err(io::Error::new(
        io::ErrorKind::WouldBlock,
        "zone changed repeatedly while being read",
    ))
}

pub struct ZoneStore {
    path: PathBuf,
    zone: Zone,
    stamp: Option<Stamp>,
    last_error: Option<String>,
}

impl ZoneStore {
    pub fn load(path: &Path) -> io::Result<Self> {
        let (zone, stamp) = read_zone_snapshot(path)?;
        Ok(Self {
            path: path.to_owned(),
            zone,
            stamp: Some(stamp),
            last_error: None,
        })
    }
    fn reload(&mut self) {
        let result = (|| -> io::Result<()> {
            let current = stamp(&self.path)?;
            if self.stamp == Some(current) {
                return Ok(());
            }
            // Remember rejected edits too, preventing repeated parsing on every query.
            self.stamp = Some(current);
            let (next, snapshot) = read_zone_snapshot(&self.path)?;
            if next != self.zone && next.serial <= self.zone.serial {
                return Err(invalid("zone update must increase serial"));
            }
            self.zone = next;
            self.stamp = Some(snapshot);
            self.last_error = None;
            Ok(())
        })();
        if let Err(error) = result {
            let message = error.to_string();
            if self.last_error.as_ref() != Some(&message) {
                eprintln!("qldns-server: keeping last valid zone: {message}");
            }
            self.last_error = Some(message);
        }
    }
    pub fn answer(&mut self, request: &Request) -> Response {
        self.reload();
        self.zone.resolve(request)
    }
}

pub fn run(config_path: &Path) -> io::Result<()> {
    let config = Config::load(config_path)?;
    let seed = Zeroizing::new(quantum_leap::files::read_regular(
        &config.identity,
        32,
        true,
    )?);
    let seed_array: [u8; 32] = seed
        .as_slice()
        .try_into()
        .map_err(|_| invalid("invalid identity seed"))?;
    let zones = Arc::new(Mutex::new(ZoneStore::load(&config.zone)?));
    let handler = Arc::new(move |bytes: Vec<u8>| -> io::Result<Vec<u8>> {
        let request = Request::decode(&bytes)?;
        let answer = zones
            .lock()
            .map_err(|_| io::Error::other("zone lock poisoned"))?
            .answer(&request);
        let bytes = serde_json::to_vec(&answer).map_err(io::Error::other)?;
        if bytes.len() > protocol::MAX_RESPONSE {
            return Err(invalid("answer exceeds limit"));
        }
        Ok(bytes)
    });
    let socket = UdpSocket::bind(protocol::numeric_endpoint(&config.listen)?)?;
    eprintln!(
        "QLdns-server {} listening on {} over QL suite 2",
        env!("CARGO_PKG_VERSION"),
        socket.local_addr()?
    );
    transport::serve(
        socket,
        seed_array,
        transport::Limits {
            max_sessions: config.max_sessions,
            per_ip_sessions: config.per_ip_sessions,
            timeout: Duration::from_millis(config.timeout_ms),
        },
        Arc::new(AtomicBool::new(false)),
        handler,
    )
}

pub fn init(directory: &Path, listen: &str) -> io::Result<PathBuf> {
    protocol::numeric_endpoint(listen)?;
    fs::create_dir_all(directory)?;
    let directory = fs::canonicalize(directory)?;
    let names = ["server.seed", "server.pub", "server.json", "zones.json"];
    for name in names {
        if directory.join(name).exists() {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("{name} already exists"),
            ));
        }
    }
    quantum_leap::qldns::keygen(
        &directory.join("server.seed"),
        &directory.join("server.pub"),
    )?;
    let zone = Zone {
        version: 1,
        serial: 1,
        zones: vec!["ql".into()],
        negative_ttl: 30,
        records: vec![],
    };
    quantum_leap::qldns::write_json(&directory.join("zones.json"), &zone)?;
    let config = Config {
        version: 1,
        listen: listen.into(),
        identity: directory.join("server.seed"),
        zone: directory.join("zones.json"),
        max_sessions: 64,
        per_ip_sessions: 8,
        timeout_ms: 10000,
    };
    let path = directory.join("server.json");
    quantum_leap::qldns::write_json(&path, &config)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    #[test]
    fn zone_reload_keeps_last_good_and_rejects_rollback() {
        let dir = std::env::temp_dir().join(format!(
            "qldns-zone-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&dir).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let path = dir.join("zone.json");
        let mut zone = Zone {
            version: 1,
            serial: 7,
            zones: vec!["ql".into()],
            negative_ttl: 30,
            records: vec![],
        };
        quantum_leap::qldns::write_json(&path, &zone).unwrap();
        let mut store = ZoneStore::load(&path).unwrap();
        let query = Request::new("demo.ql").unwrap();
        assert_eq!(store.answer(&query).serial, 7);
        fs::write(&path, b"invalid").unwrap();
        assert_eq!(store.answer(&query).serial, 7);
        zone.serial = 8;
        fs::write(&path, serde_json::to_vec(&zone).unwrap()).unwrap();
        assert_eq!(store.answer(&query).serial, 8);
        let old_mtime = fs::metadata(&path).unwrap().modified().unwrap();
        let old_len = fs::metadata(&path).unwrap().len();
        zone.serial = 9;
        let replacement = dir.join("new.json");
        fs::write(&replacement, serde_json::to_vec(&zone).unwrap()).unwrap();
        fs::File::open(&replacement)
            .unwrap()
            .set_modified(old_mtime)
            .unwrap();
        assert_eq!(fs::metadata(&replacement).unwrap().len(), old_len);
        fs::rename(&replacement, &path).unwrap();
        assert_eq!(store.answer(&query).serial, 9);
        zone.serial = 6;
        fs::write(&path, serde_json::to_vec(&zone).unwrap()).unwrap();
        assert_eq!(store.answer(&query).serial, 9);
        fs::remove_dir_all(&dir).unwrap();
    }
}

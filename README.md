# QLdns-server 0.1.0

A native authoritative name server for the Quantum Leap ecosystem. It answers QL-aware clients with numeric service endpoints, the service’s ML-DSA public key and its exact QLH1 application profile.

**QLdns-server by Blaine Bouvier — CPAL-1.0.** Experimental software.

## What it does

- Public read queries with separate client identities; no client enrollment needed for resolution.
- Authoritative suffix-based zones with positive/negative TTLs.
- Atomic zone updates, increasing serials and retention of the last valid configuration.
- Cookie-gated public-key admission, bounded sessions and per-IP limits.
- Existing Quantum Leap suite 2: ML-KEM-768 + X25519, ML-DSA-65 and AES-256-GCM.
- Compiled Linux executables for x86-64 and ARM64, with static musl packaging,
  systemd/OpenRC definitions and staged installation.

The matching component is [QLdns-client](https://github.com/WebWalker3D/QLdns-client).
The shared implementation is pinned to an exact
[Quantum-Leap](https://github.com/WebWalker3D/Quantum-Leap) commit in Cargo.toml and
Cargo.lock. This repository contains the server application and its CLI;
cryptography and QL framing are shared with the transport.

## Build

Install the pinned Rust 1.100.1 toolchain, then:

```sh
git clone https://github.com/WebWalker3D/QLdns-server.git
cd QLdns-server
cargo build --locked --release
./target/release/qldns-server --help
```

The native executable has no Python runtime dependency. See the
[Linux installation guide](docs/QLDNS_INSTALL.md) for distro prerequisites,
static builds, binary archives, Debian packages and service setup. The optional
archive builder and packaging tests use Python only on the build machine.

## Quick start

```sh
qldns-server init --directory ./resolver --listen 127.0.0.1:5354
qldns-server check --config ./resolver/server.json
qldns-server serve --config ./resolver/server.json
```

Initialization creates a fresh server identity and an empty authoritative `.ql` zone. Add actual service records to `zones.json` before resolving names; an empty zone correctly returns `nxdomain`. The record must contain the real QCS server key, endpoint, service, scope and profile limits. Update the serial when changing the zone.

## Feather integration

[Feather PR #1](https://github.com/WebWalker3D/Feather/pull/1) adds the native
`ql://` browser transport and QLdns resolution. Configure either the local
client socket or the local client executable/configuration in Feather’s QL
registry. Feather uses the answer to open a separate authenticated QCS connection.
See [the protocol, record and IPC guide](docs/QLDNS.md) and
[Feather setup](https://github.com/WebWalker3D/Feather/blob/feat/ql-protocol/docs/QUANTUM_LEAP.md).

QLdns carries names and QL service identity/profile data. It does not modify
ordinary DNS settings. QCS still requires a provisioned browser client identity;
name resolution does not change content-server access policy. Distributed shadow
hosts, public name registration and recursive resolution are future work.

## Tests

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
python3 -m unittest discover -s tests -p 'test_qldns_packaging.py' -v
```

The shared QL repository tests real encrypted UDP exchanges, concurrent readers,
wrong pins, cookies, framing and deadlines. Feather’s `tests/qldns_loopback.py`
tests the native resolver and actual QCS worker together. Verification details and
actual platform coverage are recorded in [VERIFICATION.md](VERIFICATION.md).

## License and source

[CPAL-1.0](LICENSE), with Blaine Bouvier attribution in [ATTRIBUTION.md](ATTRIBUTION.md).
[Source availability](SOURCE.md) identifies the repositories and exact-version
retrieval process. Third-party notices accompany packaged native binaries.

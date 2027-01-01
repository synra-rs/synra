//! Disposable peer for a local Android Emulator. All approvals come from stdin.
//! No test routes or simulated input are built into the mobile app.
#[path = "android_peer/pull.rs"]
mod pull;
#[path = "android_peer/touch.rs"]
mod touch;

use anyhow::{Context, Result, ensure};
use std::{fs, io::BufRead, path::Path, sync::Arc, time::Duration};
use synra_host::{
    Host, HostConfig, Network, Pairing, PairingAction, PluginAction, PluginCard, RequestId,
    TransferAction, TransferState,
};

const ID: &str = "@synra-plugin/hotkey";

fn status(host: &Host) -> Result<()> {
    let s = host.snapshot();
    println!(
        "host={} paired={} transfers={} keys={:?}",
        s.local_id,
        s.paired_count,
        s.transfers.len(),
        host.simulated_keys()?
    );
    for peer in s.nearby.iter() {
        println!("mobile={peer} tcp={:?}", host.test_port(*peer));
    }
    if let Some(Pairing::Incoming(p)) = &s.pairing {
        println!("pair {} {} from {}", p.id, p.code, p.peer);
    }
    if let Some(Pairing::Outgoing(p)) = &s.pairing {
        println!("waiting {} {} for {}", p.id, p.code, p.peer);
    }
    for item in s.transfers.iter().take(4) {
        println!(
            "{} {} {:?} {} bytes from {}",
            if item.is_plugin() { "bundle" } else { "file" },
            item.id,
            item.status,
            item.total,
            item.peer
        );
    }
    if let Some(review) = &s.plugins.review {
        println!(
            "install {} {} {} {:?}",
            review.request, review.id, review.version, review.fingerprint
        );
    }
    if let Some(p) = s.plugins.installed.first() {
        println!(
            "{} approved={} active={} grants={:?}",
            p.key.id,
            p.approved,
            p.active,
            p.capabilities
                .iter()
                .filter(|c| c.granted)
                .map(|c| &c.name)
                .collect::<Vec<_>>()
        );
    }
    Ok(())
}

fn plugin(host: &Host) -> Result<PluginCard> {
    host.snapshot()
        .plugins
        .installed
        .iter()
        .find(|p| p.key.id.as_str() == ID)
        .cloned()
        .context("no Hotkey")
}

fn review(host: &Host, id: RequestId, expected: &Path) -> Result<()> {
    let s = host.snapshot();
    let item = s
        .transfers
        .iter()
        .find(|row| row.id == id && row.is_plugin() && row.status == TransferState::Received)
        .context("no matching package")?;
    let path = item.saved_path.as_deref().context("missing saved bundle")?;
    ensure!(
        fs::read(path)? == fs::read(expected)?,
        "package differs from local signed fixture"
    );
    host.manage_plugin(PluginAction::ReviewReceived(id))?;
    println!("received package matches local bytes");
    Ok(())
}

fn handle(host: &Host, cmd: &[&str], expected: &Path) -> Result<()> {
    let s = host.snapshot();
    match cmd {
        [] | ["status"] => return status(host),
        ["request", peer] => {
            let peer = peer.parse()?;
            ensure!(s.nearby.contains(&peer), "peer is no longer nearby");
            host.pairing(PairingAction::Start(peer))?;
        }
        ["pair", id, code] => {
            let Some(Pairing::Incoming(p)) = &s.pairing else {
                anyhow::bail!("no pairing")
            };
            ensure!(
                p.id.to_string() == *id && p.code.to_string() == *code,
                "check both codes"
            );
            host.pairing(PairingAction::Accept(p.id))?;
        }
        ["accept" | "decline" | "accept-file" | "decline-file", id] => {
            let id = id.parse()?;
            ensure!(
                s.transfers
                    .iter()
                    .any(|row| row.id == id && row.is_plugin() != cmd[0].ends_with("-file")),
                "wrong transfer kind"
            );
            host.transfer(if cmd[0].starts_with("accept") {
                TransferAction::Accept(id)
            } else {
                TransferAction::Decline(id)
            })?;
        }
        ["send-file", peer] => {
            host.send_plugin_fixture(peer.parse()?, expected, "@synra-plugin/synra")?
        }
        ["verify-file", id] => {
            let id: RequestId = id.parse()?;
            let row = s
                .transfers
                .iter()
                .find(|r| r.id == id && !r.is_plugin())
                .context("missing delivery")?;
            let mut file = fs::File::open(row.saved_path.as_ref().context("missing file")?)?;
            let size = file.metadata()?.len();
            let bytes = fs::read(expected)?;
            ensure!(size == bytes.len() as u64, "wrong file size");
            let mut received = vec![0; bytes.len()];
            std::io::Read::read_exact(&mut file, &mut received)?;
            ensure!(received == bytes, "file differs from local fixture");
            println!("received attachment matches local bytes");
        }
        ["local-review"] => host.manage_plugin(PluginAction::Review(expected.to_owned()))?,
        ["send", peer] => {
            let target = peer.parse()?;
            host.test_port(target)?;
            let plan = host.plan_sync_to(plugin(host)?.key, target)?;
            println!("waiting for recipient {}", plan.target());
            plan.confirm()?;
        }
        ["review", id] => review(host, id.parse()?, expected)?,
        ["install", id] => {
            let p = s.plugins.review.as_ref().context("no package in review")?;
            ensure!(
                p.request.to_string() == *id && p.id.as_str() == ID && p.fingerprint.is_some(),
                "expected signed Hotkey"
            );
            host.manage_plugin(PluginAction::Install(p.request))?;
        }
        ["grant" | "grant-keys"] => {
            let p = plugin(host)?;
            let grants = p
                .capabilities
                .into_iter()
                .filter(|cap| cmd[0] == "grant-keys" || cap.name != "platform:simulate-keys")
                .map(|cap| cap.name)
                .collect();
            host.manage_plugin(PluginAction::Consent(p.key, grants))?;
        }
        ["enable"] => host.manage_plugin(PluginAction::Enable(plugin(host)?.key))?,
        ["revoke"] => host.manage_plugin(PluginAction::Revoke(plugin(host)?.key))?,
        _ => anyhow::bail!(
            "status | request DEVICE | pair ID CODE | accept ID | decline ID | accept-file ID | decline-file ID | verify-file ID | send-file DEVICE | local-review | review ID | send DEVICE | install ID | grant | grant-keys | enable | revoke | quit"
        ),
    }
    Ok(())
}

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1);
    let port = args.next().context("expected local UDP port")?.parse()?;
    let expected = args.next().context("expected fixture path")?;
    let expected = Path::new(&expected);
    ensure!(expected.is_file(), "missing fixture");
    let mut selected = None;
    let touchpad = match args.next().as_deref() {
        None => false,
        Some("--touchpad") => true,
        Some("--synra") => {
            let path = fs::canonicalize(args.next().context("expected local file fixture")?)?;
            ensure!(path.is_file(), "expected regular fixture file");
            selected = Some(path);
            false
        }
        _ => anyhow::bail!("unknown option"),
    };
    let dir = tempfile::tempdir()?;
    let host = Arc::new(Host::start(HostConfig {
        directory: dir.path().to_owned(),
        network: Network::Loopback,
        display_name: Some("Synra Lab".into()),
    })?);
    host.record_simulated_keys()?;
    let file_test = selected.is_some();
    if let Some(path) = selected {
        host.record_selected_file(path)?;
    }
    let events = touchpad.then(|| touch::Recorder::new(&host)).transpose()?;
    let weak = Arc::downgrade(&host);
    let probe = std::thread::spawn(move || {
        while let Some(host) = weak.upgrade() {
            if host.query_test_port(port).is_err() {
                break;
            }
            drop(host);
            std::thread::park_timeout(Duration::from_secs(2));
        }
    });
    status(&host)?;
    for line in std::io::stdin().lock().lines() {
        let line = line?;
        if line.trim() == "quit" {
            break;
        }
        let words = line.split_whitespace().collect::<Vec<_>>();
        let outcome = match (&events, words.as_slice()) {
            (Some(log), ["touch", rest @ ..]) => touch::handle(&host, rest, log),
            (_, ["synra", rest @ ..]) if file_test => pull::handle(&host, rest),
            _ => handle(&host, &words, expected),
        };
        if let Err(error) = outcome {
            eprintln!("{error:#}");
        } else if !line.trim().is_empty() && line.trim() != "status" {
            println!("OK");
        }
    }
    host.shutdown(Duration::from_secs(8))?;
    probe.thread().unpark();
    probe.join().expect("test query worker");
    Ok(())
}

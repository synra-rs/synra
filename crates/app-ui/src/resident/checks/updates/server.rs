use super::*;
use crate::smoke::registry;

pub(super) fn serve(listener: TcpListener, rounds: usize) -> Result<()> {
    let (package, digest) =
        synra_host::published_fixture("@acme/note", "1.2.0", &["device:list"], false)?;
    let metadata = serde_json::json!({
        "name":"@acme/note","versions":[{"version":"1.2.0","tarball":"note.tgz","integrity":digest}]
    })
    .to_string();
    let index = "/plugins/@acme/note.json";
    for _ in 0..rounds {
        // One user check, then fresh metadata for download.
        reply(&listener, index, metadata.as_bytes())?;
        reply(&listener, index, metadata.as_bytes())?;
        reply(&listener, "/plugins/@acme/note.tgz", &package)?;
    }
    Ok(())
}

fn reply(listener: &TcpListener, path: &str, body: &[u8]) -> Result<()> {
    registry::respond(registry::request(listener, path)?, body)
}

use super::*;
use std::io::{BufRead, BufReader, Write};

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
    listener.set_nonblocking(true)?;
    let start = Instant::now();
    let mut socket = loop {
        match listener.accept() {
            Ok((stream, _)) => break stream,
            Err(e)
                if e.kind() == std::io::ErrorKind::WouldBlock
                    && start.elapsed() < Duration::from_secs(6) =>
            {
                std::thread::sleep(Duration::from_millis(15))
            }
            Err(e) => return Err(e.into()),
        }
    };
    socket.set_nonblocking(false)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    let mut reader = BufReader::new(&socket);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    ensure!(line.starts_with(&format!("GET {path} ")));
    loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 || line == "\r\n" {
            break;
        }
    }
    write!(
        socket,
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    socket.write_all(body)?;
    Ok(())
}

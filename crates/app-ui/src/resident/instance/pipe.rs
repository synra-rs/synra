//! The event is still a wake hint. Only the profile owner creates a pipe.
//! No background polling: clients wake the owner and wait for a matching reply.
use super::Signals;
use crate::opening::{HANDOFF_MS, Inbox, Open};
use anyhow::{Context, Result, bail, ensure};
use interprocess::{
    ConnectWaitMode,
    os::windows::{
        named_pipe::{DuplexPipeStream, PipeListener, PipeListenerOptions, pipe_mode::Bytes},
        security_descriptor::SecurityDescriptor,
    },
};
use std::{
    io::{ErrorKind, Read, Write},
    thread,
    time::{Duration, Instant},
};
use widestring::U16CString;
use winsafe::{ConvertSidToStringSid, HEVENT, HPROCESS, TokenInfo, co};

const MAX: usize = 20 * 1024;
const WAIT: Duration = Duration::from_millis(HANDOFF_MS);
const RETRY: Duration = Duration::from_millis(5);
type Pipe = DuplexPipeStream<Bytes>;

fn user(process: &HPROCESS) -> Result<String> {
    let token = process.OpenProcessToken(co::TOKEN::QUERY)?;
    let TokenInfo::User(info) = token.GetTokenInformation(co::TOKEN_INFORMATION_CLASS::User)?
    else {
        bail!("无法确认本机用户");
    };
    Ok(ConvertSidToStringSid(
        info.User.Sid().context("缺少本机用户")?,
    )?)
}

fn same_account(pipe: &Pipe) -> Result<()> {
    ensure!(
        pipe.client_session_id()? == pipe.server_session_id()?,
        "不同登录会话"
    );
    let peer = HPROCESS::OpenProcess(
        co::PROCESS::QUERY_LIMITED_INFORMATION,
        false,
        pipe.peer_process_id()?,
    )?;
    ensure!(
        user(&peer)? == user(&HPROCESS::GetCurrentProcess())?,
        "不同本机用户"
    );
    Ok(())
}

pub(super) struct Listener(PipeListener<Bytes, Bytes>);

impl Listener {
    pub fn bind(name: &str) -> Result<Self> {
        let sid = user(&HPROCESS::GetCurrentProcess())?;
        let acl = U16CString::from_str(format!("D:P(A;;GA;;;{sid})"))?;
        let descriptor = SecurityDescriptor::deserialize(&acl)?;
        let pipe = PipeListenerOptions::new()
            .path(name)
            .security_descriptor(Some(descriptor))
            .accept_remote(false)
            .nonblocking(true)
            .input_buffer_size_hint((MAX + 4) as u32)
            .create_duplex::<Bytes>()?;
        Ok(Self(pipe))
    }

    pub fn receive(&self, inbox: &Inbox, signals: &Signals) -> Result<()> {
        let mut pipe = match self.0.accept() {
            Ok(pipe) => pipe,
            Err(e) if e.kind() == ErrorKind::WouldBlock => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        same_account(&pipe)?;
        let deadline = Instant::now() + Duration::from_millis(250);
        let mut header = [0; 4];
        read(&mut pipe, &mut header, deadline)?;
        let size = u32::from_le_bytes(header) as usize;
        ensure!((1..=MAX).contains(&size), "打开请求过大");
        let mut body = vec![0; size];
        read(&mut pipe, &mut body, deadline)?;
        let request: Open = serde_json::from_slice(&body)?;
        let mut receipt = [0; 17];
        receipt[1..].copy_from_slice(request.id.as_uuid().as_bytes());
        let accepted = !signals.stopping() && inbox.admit(request).is_ok();
        receipt[0] = u8::from(accepted);
        pipe.write_all(&receipt)?;
        Ok(())
    }
}

fn read(pipe: &mut Pipe, mut bytes: &mut [u8], deadline: Instant) -> Result<()> {
    while !bytes.is_empty() {
        ensure!(Instant::now() < deadline, "等待打开请求超时");
        match pipe.read(bytes) {
            // interprocess can map ERROR_NO_DATA to EOF on a nonblocking
            // byte pipe. Only the deadline distinguishes a silent peer.
            Ok(0) => thread::sleep(RETRY),
            Ok(n) => bytes = &mut bytes[n..],
            // PIPE_NOWAIT reports ERROR_NO_DATA on an empty byte pipe.
            Err(e) if e.kind() == ErrorKind::WouldBlock || e.raw_os_error() == Some(232) => {
                thread::sleep(RETRY);
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(())
}

pub(super) fn deliver(name: &str, event: &HEVENT, open: &Open) -> Result<()> {
    let deadline = Instant::now() + WAIT;
    let body = serde_json::to_vec(open)?;
    ensure!(body.len() <= MAX, "打开请求过大");
    let mut pipe = loop {
        ensure!(Instant::now() < deadline, "原实例未能启动");
        match Pipe::connect_by_path_with_wait_mode(name, ConnectWaitMode::Timeout(Duration::ZERO)) {
            Ok(p) => break p,
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::NotFound | ErrorKind::WouldBlock | ErrorKind::TimedOut
                ) || e.raw_os_error() == Some(231) =>
            {
                thread::sleep(RETRY)
            }
            Err(e) => return Err(e.into()),
        }
    };
    same_account(&pipe)?;
    pipe.set_nonblocking(true)?;
    let mut frame = (body.len() as u32).to_le_bytes().to_vec();
    frame.extend(body);
    let sent = pipe.write_all(&frame);
    event.SetEvent()?;
    sent?;
    let mut receipt = [0; 17];
    read(&mut pipe, &mut receipt, deadline)?;
    pipe.assume_flushed();
    ensure!(
        receipt[0] == 1 && &receipt[1..] == open.id.as_uuid().as_bytes(),
        "原实例未受理请求"
    );
    Ok(())
}

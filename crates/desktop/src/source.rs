//! Resolve launch arguments before claiming a profile or starting GPUI.
use std::{path::PathBuf, sync::Arc};

use anyhow::{Result, bail, ensure};
use synra_host::{Catalog, HostConfig, Network, Profile};

use crate::live::HostSlot;

#[derive(Clone)]
pub(crate) enum Source {
    Local(Catalog),
    Live(HostConfig, Arc<HostSlot>),
}

impl Source {
    pub fn shutdown(&self) -> Result<()> {
        if let Self::Live(_, slot) = self {
            slot.shutdown()?;
        }
        Ok(())
    }

    fn live(directory: PathBuf) -> Self {
        Self::Live(
            HostConfig {
                directory,
                network: Network::Lan,
                display_name: None,
            },
            Arc::default(),
        )
    }
}

pub fn options() -> Result<Source> {
    let mut args = std::env::args_os().skip(1);
    let flag = args.next();
    let source = match flag.as_deref().and_then(|s| s.to_str()) {
        Some("--snapshot") => Source::Local(Catalog::Snapshot(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("需要快照路径"))?
                .into(),
        )),
        Some("--profile") => Source::live(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("需要资料目录"))?
                .into(),
        ),
        Some("--demo") => {
            let count = args
                .next()
                .map(|n| n.to_string_lossy().parse::<usize>())
                .transpose()?
                .unwrap_or(8);
            ensure!(count <= Catalog::MAX_SAMPLE, "最多 10000 条设备记录");
            Source::Local(Catalog::Sample(count))
        }
        None if flag.is_none() => Source::live(
            dirs::data_local_dir()
                .ok_or_else(|| anyhow::anyhow!("无法确定资料目录，请使用 --profile"))?
                .join("SynraNative"),
        ),
        _ => bail!("synra-desktop [--profile <dir> | --demo [0..10000] | --snapshot <file>]"),
    };
    ensure!(args.next().is_none(), "多余的启动参数");
    Ok(source)
}

pub fn reserve(config: &HostConfig, slot: &HostSlot) -> Result<()> {
    let Some(profile) = Profile::claim(config.clone())? else {
        bail!("该资料目录已经在使用中");
    };
    slot.reserve(profile);
    Ok(())
}

#[cfg(windows)]
pub fn smoke_lifecycle() -> bool {
    cfg!(feature = "smoke")
        && (std::env::args_os().skip(1).eq(["--smoke-lifecycle"]) || smoke_exit())
}

#[cfg(windows)]
pub fn smoke_exit() -> bool {
    cfg!(feature = "smoke") && std::env::args_os().skip(1).eq(["--smoke-exit"])
}

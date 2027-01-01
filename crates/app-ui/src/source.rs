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
    parse(std::env::args_os().skip(1))
}

fn parse(mut args: impl Iterator<Item = std::ffi::OsString>) -> Result<Source> {
    let flag = args.next();
    #[cfg(windows)]
    let mut external = None;
    let source = match flag.as_deref().and_then(|s| s.to_str()) {
        Some("--snapshot") => Source::Local(Catalog::Snapshot(
            args.next()
                .ok_or_else(|| anyhow::anyhow!("需要快照路径"))?
                .into(),
        )),
        Some("--profile") => {
            let directory = args.next().ok_or_else(|| anyhow::anyhow!("需要资料目录"))?;
            #[cfg(windows)]
            {
                external = args.next();
            }
            Source::live(directory.into())
        }
        #[cfg(windows)]
        Some("--open-link") => {
            let link = args
                .next()
                .ok_or_else(|| anyhow::anyhow!("缺少 Synra 链接"))?;
            ensure!(crate::opening::Open::is_link(&link), "需要 Synra 链接");
            external = Some(link);
            default_live()?
        }
        Some("--demo") => {
            let count = args
                .next()
                .map(|n| n.to_string_lossy().parse::<usize>())
                .transpose()?
                .unwrap_or(8);
            ensure!(count <= Catalog::MAX_SAMPLE, "最多 10000 条设备记录");
            Source::Local(Catalog::Sample(count))
        }
        #[cfg(windows)]
        Some(value) if !value.starts_with('-') => {
            external = flag;
            default_live()?
        }
        None if flag.is_none() => default_live()?,
        #[cfg(windows)]
        _ => bail!(
            "synra-desktop [--profile <dir>] [package.synra | synra://share?text=... | synra://device?id=...] | --demo [0..10000] | --snapshot <file>"
        ),
        #[cfg(not(windows))]
        _ => bail!("synra-desktop [--profile <dir> | --demo [0..10000] | --snapshot <file>]"),
    };
    ensure!(args.next().is_none(), "多余的启动参数");
    #[cfg(windows)]
    if let (Source::Live(_, slot), Some(path)) = (&source, external) {
        slot.opens.admit(crate::opening::Open::argument(&path)?)?;
    }
    Ok(source)
}

fn default_live() -> Result<Source> {
    Ok(Source::live(
        dirs::data_local_dir()
            .ok_or_else(|| anyhow::anyhow!("无法确定资料目录，请使用 --profile"))?
            .join("SynraNative"),
    ))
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

#[cfg(all(windows, test))]
#[test]
fn launch_parsing_does_not_reserve_a_profile_or_start_a_host() -> Result<()> {
    let parse_args = |args: &[&str]| parse(args.iter().map(std::ffi::OsString::from));
    let package = r"C:\示例 文件.synra";
    let Source::Live(config, slot) = parse_args(&["--profile", "test", package])? else {
        bail!("expected live source");
    };
    assert_eq!(config.directory, PathBuf::from("test"));
    assert!(
        slot.opens.peek().unwrap().target
            == crate::opening::Target::Package(PathBuf::from(package))
    );
    assert!(slot.get().is_none());
    let link = "synra://share?text=hello+world";
    let Source::Live(_, shared) = parse_args(&["--profile", "test", link])? else {
        bail!("expected live source");
    };
    assert!(shared.get().is_none());
    assert!(
        shared.opens.peek().unwrap().target == crate::opening::Target::Share("hello world".into())
    );
    assert!(parse_args(&["--open-link", link]).is_ok());
    for bad in [package, "--profile", "--demo", "https://example.test"] {
        assert!(parse_args(&["--open-link", bad]).is_err());
        assert!(parse_args(&["--open-link", link, bad]).is_err());
    }
    assert!(parse_args(&[link, package]).is_err());
    assert!(parse_args(&[package, package]).is_err());
    assert!(parse_args(&["--snapshot", "snapshot.db", package]).is_err());
    assert!(parse_args(&["--demo", "5", package]).is_err());
    assert!(parse_args(&["--profile", "test", "ordinary.txt"]).is_err());
    Ok(())
}

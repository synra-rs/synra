//! Clipboard and file export share one representation of a frozen selection.
//! No search term, host snapshot, directory or raw error is serialized.
use std::{
    fmt::Write as _,
    io::{self, Write as _},
    path::Path,
};

use gpui::{ClipboardItem, Context};
use synra_host::diagnostics::{Entry, Level};

use super::Diagnostics;

pub(super) fn label(level: Level) -> &'static str {
    match level {
        Level::Info => "信息",
        Level::Warning => "警告",
        Level::Error => "错误",
    }
}

pub(super) fn elapsed(ms: u64) -> String {
    format!(
        "{:02}:{:02}:{:02}.{:03}",
        ms / 3600000,
        ms / 60000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub(super) fn render<'a>(entries: impl Iterator<Item = &'a Entry>) -> String {
    let mut result = String::new();
    for entry in entries {
        let description = entry.event.describe();
        let _ = writeln!(
            result,
            "#{} +{} [{}] {} · {}",
            entry.id,
            elapsed(entry.elapsed_ms),
            label(description.level),
            description.message,
            description.detail
        );
    }
    result
}

fn write(path: &Path, text: &str) -> io::Result<()> {
    let folder = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.flush()?;
    file.persist_noclobber(path).map_err(|e| e.error)?;
    Ok(())
}

impl Diagnostics {
    pub(super) fn copy(&mut self, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(render(self.rows.visible.iter())));
        self.feedback = Some("已复制筛选结果");
        cx.notify();
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        if self.export.is_some() || self.rows.visible.is_empty() {
            return;
        }
        self.feedback = None;
        let entries = self.rows.visible.clone();
        let folder = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let picker = cx.prompt_for_new_path(&folder, Some("Synra-diagnostics.txt"));
        self.export = Some(cx.spawn(async move |weak, cx| {
            let result = match picker.await {
                Ok(Ok(Some(path))) => {
                    let job = cx
                        .background_executor()
                        .spawn(async move { write(&path, &render(entries.iter())) });
                    match job.await {
                        Ok(()) => Some("导出完成"),
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                            Some("文件已存在，请使用新名称")
                        }
                        Err(_) => Some("导出失败，请检查目录权限"),
                    }
                }
                Ok(Ok(None)) => None,
                _ => Some("无法打开保存对话框"),
            };
            let _ = weak.update(cx, |this, cx| {
                this.feedback = result;
                this.export = None;
                cx.notify();
            });
        }));
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use synra_host::diagnostics::Event;

    #[test]
    fn only_filtered_entries_reach_the_file_and_existing_files_survive() -> io::Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("local.txt");
        let mut rows = super::super::Rows::default();
        rows.append(vec![
            Entry {
                id: 1,
                elapsed_ms: 1,
                event: Event::Rename,
            },
            Entry {
                id: 2,
                elapsed_ms: 3723004,
                event: Event::Listener,
            },
        ]);
        rows.query = "  监听  ".trim().into();
        rows.filter(Some(Level::Error));
        let report = render(rows.visible.iter());
        assert!(report.starts_with("#2 +01:02:03.004 [错误] 设备监听异常"));
        assert_eq!(report.lines().count(), 1);
        write(&path, &report)?;
        assert_eq!(
            write(&path, "overwrite").unwrap_err().kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read_to_string(&path)?, report);
        assert_eq!(dir.path().read_dir()?.count(), 1);
        Ok(())
    }
}

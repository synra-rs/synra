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

pub(super) fn label(level: Level, lang: synra_host::Language) -> &'static str {
    match level {
        Level::Info => lang.text("信息", "Info"),
        Level::Warning => lang.text("警告", "Warning"),
        Level::Error => lang.text("错误", "Error"),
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

pub(super) fn render<'a>(
    lang: synra_host::Language,
    entries: impl Iterator<Item = &'a Entry>,
) -> String {
    let mut result = String::new();
    for entry in entries {
        let description = entry.event.describe_in(lang);
        let _ = writeln!(
            result,
            "#{} +{} [{}] {} · {}",
            entry.id,
            elapsed(entry.elapsed_ms),
            label(description.level, lang),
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
        let lang = crate::language::language(cx);
        cx.write_to_clipboard(ClipboardItem::new_string(render(
            lang,
            self.rows.visible.iter(),
        )));
        self.feedback = Some(Ok(lang.text("已复制筛选结果", "Filtered results copied")));
        cx.notify();
    }

    pub(super) fn save(&mut self, cx: &mut Context<Self>) {
        let lang = crate::language::language(cx);
        if self.export.is_some() || self.rows.visible.is_empty() {
            return;
        }
        self.feedback = None;
        let entries = self.rows.visible.clone();
        if let Some(dialogs) = cx.try_global::<crate::SystemDialogs>() {
            let save = dialogs.save_text.clone();
            let job = cx.background_executor().spawn(async move {
                save("Synra-diagnostics.txt".into(), render(lang, entries.iter()))
            });
            self.export = Some(cx.spawn(async move |weak, cx| {
                let result = job.await;
                let _ = weak.update(cx, |this, cx| {
                    this.export = None;
                    this.feedback = result.map(|ok| {
                        if ok {
                            Ok(lang.text("导出完成", "Export complete"))
                        } else {
                            Err(lang.text(
                                "导出失败，请重新选择位置",
                                "Export failed. Choose another location.",
                            ))
                        }
                    });
                    cx.notify();
                });
            }));
            cx.notify();
            return;
        }
        let folder = dirs::document_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_default();
        let picker = cx.prompt_for_new_path(&folder, Some("Synra-diagnostics.txt"));
        self.export = Some(cx.spawn(async move |weak, cx| {
            let result = match picker.await {
                Ok(Ok(Some(path))) => {
                    let job = cx
                        .background_executor()
                        .spawn(async move { write(&path, &render(lang, entries.iter())) });
                    match job.await {
                        Ok(()) => Some(Ok(lang.text("导出完成", "Export complete"))),
                        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                            Some(Err(lang.text(
                                "文件已存在，请使用新名称",
                                "File exists. Choose another name.",
                            )))
                        }
                        Err(_) => Some(Err(lang.text(
                            "导出失败，请检查目录权限",
                            "Export failed. Check folder permissions.",
                        ))),
                    }
                }
                Ok(Ok(None)) => None,
                _ => Some(Err(
                    lang.text("无法打开保存对话框", "Could not open the save dialog")
                )),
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
        let report = render(Default::default(), rows.visible.iter());
        assert!(report.starts_with("#2 +01:02:03.004 [错误] 设备监听异常"));
        assert_eq!(report.lines().count(), 1);
        rows.language = synra_host::Language::English;
        rows.filter(Some(Level::Error));
        assert!(rows.visible.is_empty());
        rows.query = "LISTENER".into();
        rows.filter(Some(Level::Error));
        let english = render(rows.language, rows.visible.iter());
        assert!(english.starts_with("#2 +01:02:03.004 [Error] Device listener error"));
        assert_eq!(english.lines().count(), 1);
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

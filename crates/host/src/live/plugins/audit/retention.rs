use super::*;
use synra_observe::audit::DEFAULT_RETENTION_DAYS;

const KEY: &str = "audit.retentionDays";
pub const MAX_AUDIT_DAYS: u32 = 3650;

pub(super) fn read_days(db: &SynraDb) -> Result<Option<u32>> {
    let row = db.config()?.into_iter().find(|r| r.key == KEY);
    Ok(match row {
        None => Some(DEFAULT_RETENTION_DAYS),
        // Never silently shorten retention if the preference is unreadable.
        Some(row) => serde_json::from_str::<u32>(&row.value)
            .ok()
            .filter(|days| (1..=MAX_AUDIT_DAYS).contains(days)),
    })
}

impl Trail {
    pub(super) fn prune(&mut self, db: &SynraDb) {
        self.last_sweep = Instant::now();
        let Some(days) = self.days else {
            self.status.lost();
            return;
        };
        if db
            .forget_audit_before(Retention { days }.cutoff_ms(now_ms()))
            .is_err()
        {
            self.status.lost();
        }
    }
}

impl Manager {
    pub(in crate::live::plugins) fn change_retention(
        &mut self,
        baseline: Option<u32>,
        days: u32,
    ) -> Result<()> {
        ensure!(
            (1..=MAX_AUDIT_DAYS).contains(&days),
            "保留天数应为 1 到 3650"
        );
        self.audit.days = read_days(&self.db)?;
        ensure!(self.audit.days == baseline, "保留天数已更改，请重新读取");
        self.db
            .set_config(KEY, &serde_json::json!(days), now_ms())?;
        self.audit.days = read_days(&self.db)?;
        ensure!(self.audit.days == Some(days), "请核对已保存的保留天数");
        self.audit.prune(&self.db);
        Ok(())
    }
}

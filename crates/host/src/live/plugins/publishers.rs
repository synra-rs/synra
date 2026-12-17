//! Publisher identity is independent from permission to run any plugin.
use anyhow::{Context, Result, ensure};
use synra_protocol::PluginId;
use synra_store::{
    ActiveVersion, PublisherRow, TRUST_REVOKED, TRUST_SEEN, TRUST_TRUSTED, sqlite::now_ms,
};

use super::Manager;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SigningKey {
    pub publisher: String,
    pub fingerprint: String,
    pub decision: KeyDecision,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyDecision {
    Seen,
    Trusted,
    Revoked,
}

impl SigningKey {
    pub(super) fn read(publishers: &[PublisherRow], version: &ActiveVersion) -> Option<Self> {
        let fingerprint = version.fingerprint.clone()?;
        let publisher = version.publisher_id.clone()?;
        let row = publishers
            .iter()
            .find(|p| p.publisher_id == publisher && p.fingerprint == fingerprint);
        let decision = match row.map(|p| p.trust.as_str()) {
            Some(TRUST_TRUSTED) => KeyDecision::Trusted,
            Some(TRUST_REVOKED) => KeyDecision::Revoked,
            _ => KeyDecision::Seen,
        };
        Some(Self {
            publisher,
            fingerprint,
            decision,
        })
    }
}

impl Manager {
    pub(super) fn publisher(
        &mut self,
        id: &PluginId,
        expected: &SigningKey,
        decision: KeyDecision,
    ) -> Result<()> {
        let version = self
            .db
            .active_plugin(id.as_str())?
            .context("没有可用的安装版本")?;
        let publishers = self.db.publishers()?;
        ensure!(
            SigningKey::read(&publishers, &version).as_ref() == Some(expected),
            "签名信息已变化，请重新核对指纹"
        );
        let trust = match decision {
            KeyDecision::Seen => TRUST_SEEN,
            KeyDecision::Trusted => {
                ensure!(
                    !publishers
                        .iter()
                        .any(|row| row.publisher_id == expected.publisher
                            && row.fingerprint != expected.fingerprint
                            && row.trust == TRUST_TRUSTED),
                    "该发布者已有其他受信任密钥，请先取消原密钥的信任"
                );
                TRUST_TRUSTED
            }
            KeyDecision::Revoked => TRUST_REVOKED,
        };
        let mut affected = Vec::new();
        if decision == KeyDecision::Revoked {
            for row in self.db.plugins()? {
                if self
                    .db
                    .active_plugin(&row.plugin_id)?
                    .is_some_and(|v| v.fingerprint.as_ref() == Some(&expected.fingerprint))
                {
                    affected.push(PluginId::try_from(row.plugin_id)?);
                }
            }
        }
        ensure!(
            self.db.set_publisher_trust(
                &expected.publisher,
                &expected.fingerprint,
                trust,
                now_ms()
            )?,
            "找不到对应的签名密钥"
        );
        // Retire every live instance before doing any further fallible I/O.
        for id in &affected {
            self.retire(id, false);
        }
        for id in affected {
            self.disable(&id, false)?;
        }
        Ok(())
    }
}

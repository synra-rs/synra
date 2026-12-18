//! Publisher identity is independent from permission to run any plugin.
use anyhow::{Result, ensure};
use synra_protocol::PluginId;
use synra_store::{
    ActiveVersion, PublisherRow, TRUST_REVOKED, TRUST_SEEN, TRUST_TRUSTED, sqlite::now_ms,
};

use super::{Manager, State};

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

impl From<&PublisherRow> for SigningKey {
    fn from(row: &PublisherRow) -> Self {
        Self {
            publisher: row.publisher_id.clone(),
            fingerprint: row.fingerprint.clone(),
            decision: match row.trust.as_str() {
                TRUST_TRUSTED => KeyDecision::Trusted,
                TRUST_REVOKED => KeyDecision::Revoked,
                _ => KeyDecision::Seen,
            },
        }
    }
}

impl SigningKey {
    pub(super) fn read(publishers: &[Self], version: &ActiveVersion) -> Option<Self> {
        let publisher = version.publisher_id.as_ref()?;
        let fingerprint = version.fingerprint.as_ref()?;
        // SynraDb::publishers orders records by publisher ID.
        if let Ok(index) = publishers.binary_search_by(|key| key.publisher.cmp(publisher))
            && &publishers[index].fingerprint == fingerprint
        {
            return Some(publishers[index].clone());
        }
        Some(Self {
            publisher: publisher.clone(),
            fingerprint: fingerprint.clone(),
            decision: KeyDecision::Seen,
        })
    }
}

impl Manager {
    pub(super) fn publisher(
        &mut self,
        state: &State,
        expected: &SigningKey,
        decision: KeyDecision,
    ) -> Result<()> {
        let publishers = self.db.publishers()?;
        ensure!(
            publishers
                .iter()
                .any(|row| row.publisher_id == expected.publisher
                    && SigningKey::from(row) == *expected),
            "签名信息已变化，请重新核对指纹"
        );
        ensure!(
            decision != expected.decision
                && (decision != KeyDecision::Trusted || expected.decision == KeyDecision::Seen),
            "请先核对并重置原有决定"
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
                ensure!(
                    !publishers
                        .iter()
                        .any(|p| p.fingerprint == expected.fingerprint && p.trust == TRUST_REVOKED),
                    "该密钥已被吊销"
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
        if !affected.is_empty() {
            state.stop_pointer_if(|request| affected.contains(&request.plugin_id));
        }
        for id in &affected {
            self.retire(id, false);
        }
        for id in affected {
            self.disable(&id, false)?;
        }
        Ok(())
    }
}

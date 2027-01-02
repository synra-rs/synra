use super::{Arc, Desk, RequestId};

impl Desk {
    /// Keep only directories created for a successfully received bundle. A normal
    /// file delivery belongs to the user's library and never gets a cleanup lease.
    pub(in crate::live::transfers) fn retain_package(
        &self,
        id: RequestId,
        area: tempfile::TempDir,
    ) -> std::io::Result<()> {
        let mut ledger = self.ledger.lock();
        let bundle = ledger
            .active
            .iter_mut()
            .find(|entry| entry.row.id == id)
            .and_then(|entry| entry.row.bundle.as_mut())
            .ok_or(std::io::ErrorKind::Interrupted)?;
        bundle.staging = Some(Arc::new(area));
        Ok(())
    }
}

//! Serial page observation. While a read is pending, the host keeps one
//! replaceable hint. Closing the page interrupts both the delay and the read.
use synra_host::{PageChanges, PageUpdate};

pub(crate) async fn observe<D: Future, R: Future<Output = PageUpdate>>(
    changes: &PageChanges,
    mut delay: impl FnMut() -> D,
    mut read: impl FnMut() -> Option<R>,
    mut publish: impl FnMut(PageUpdate),
) {
    while changes.changed().await {
        if changes.while_active(delay()).await.is_none() || !changes.coalesce() {
            break;
        }
        let Some(pending) = read() else { continue };
        let Some(update) = changes.while_active(pending).await else {
            break;
        };
        publish(update);
    }
}

use super::*;
use gpui::TestAppContext;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

#[gpui::test]
fn stale_or_dismissed_intents_never_read_a_provider(cx: &mut TestAppContext) {
    let (sender, receiver) = channel();
    let reads = Arc::new(AtomicUsize::new(0));
    let request = || {
        let reads = reads.clone();
        Intent::Share(Box::new(move || {
            reads.fetch_add(1, Ordering::SeqCst);
            None
        }))
    };
    assert!(!sender.send((0..9).map(|_| request()).collect()));
    assert!(sender.send(vec![request(), request()]));
    cx.update(|app| listen(app, &receiver));
    cx.run_until_parked();
    cx.update(|app| {
        let first = app.global::<Pending>().0[0].0;
        let second = app.global::<Pending>().0[1].0;
        assert!(take(app, second).is_none());
        drop(take(app, first));
        assert!(take(app, first).is_none());
        assert_eq!(reads.load(Ordering::SeqCst), 0);
        let Some(Intent::Share(copy)) = take(app, second) else {
            panic!()
        };
        copy();
        assert_eq!(reads.load(Ordering::SeqCst), 1);
        assert!(take(app, second).is_none());
    });
    drop(sender);
    cx.run_until_parked();
}

//! Explicit layout probes. These are not display refresh or presentation times.
use super::*;
use std::time::Instant;
use synra_host::diagnostics::Entry;

pub(super) async fn sample(
    main: Main,
    panel: &Entity<Diagnostics>,
    slot: &Arc<HostSlot>,
    cx: &mut AsyncApp,
) -> Result<()> {
    let count = panel.read_with(cx, |p, _| p.rows.visible.len());
    let mut frames = Vec::new();
    let mut previous = None;
    let mut max_rows = 0;
    let mut max_outside = 0;
    let mut max_builds = 0;
    for _ in 0..32 {
        scans(slot, 1, cx).await?;
        panel.update(cx, |p, cx| {
            p.built = Some(Vec::new());
            p.sync(cx);
            cx.notify();
        });
        draw(main, cx)?;
        let now = Instant::now();
        if let Some(start) = previous {
            frames.push(now.duration_since(start).as_micros());
        }
        previous = Some(now);
        panel.update(cx, |p, _| {
            let mut built = p.built.take().unwrap();
            max_builds = max_builds.max(built.len());
            built.sort_unstable();
            built.dedup();
            let viewport = p.list.viewport_bounds();
            let outside = built
                .iter()
                .filter(|&&index| {
                    p.list.bounds_for_item(index).is_none_or(|row| {
                        row.top() >= viewport.bottom() || row.bottom() <= viewport.top()
                    })
                })
                .count();
            max_rows = max_rows.max(built.len());
            max_outside = max_outside.max(outside);
        });
    }
    frames.sort_unstable();
    let p95 = frames[frames.len() * 95 / 100];
    let end_count = panel.read_with(cx, |p, _| p.rows.visible.len());
    ensure!(
        max_rows > 0 && max_rows < count,
        "unexpected list layout: {max_rows} of {count}"
    );
    println!(
        "diagnostic-probe rows={count}..{end_count} draws=32 maxBuilds={max_builds} maxRows={max_rows} maxOutside={max_outside} intervalP95us={p95} entryBytes={}",
        size_of::<Entry>()
    );
    Ok(())
}

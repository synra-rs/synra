//! Native viewport checks. A draw here measures GPUI layout, not monitor presentation.
use super::*;
use crate::screen::ROW_HEIGHT;
use gpui::Focusable;
use std::{sync::Arc, time::Instant};
use synra_host::{DeviceCard, DeviceId};

type Main = WindowHandle<Workspace>;

fn redraw(handle: Main, cx: &mut AsyncApp) -> Result<()> {
    AnyWindowHandle::from(handle).update(cx, |_, w, cx| w.draw(cx).clear(cx))?;
    Ok(())
}

fn replace(handle: Main, rows: &[DeviceCard], cx: &mut AsyncApp) -> Result<()> {
    handle.update(cx, |v, _, cx| {
        v.replace_devices(rows.into(), Arc::default());
        cx.notify();
    })?;
    redraw(handle, cx)
}

fn scroll(handle: Main, top: usize, cx: &mut AsyncApp) -> Result<()> {
    handle.update(cx, |v, _, cx| {
        let y = -(top as f32 * ROW_HEIGHT + 17.);
        v.scroll
            .0
            .borrow()
            .base_handle
            .set_offset(gpui::point(px(0.), px(y)));
        v.measured_rows = Some(Vec::new());
        cx.notify();
    })?;
    redraw(handle, cx)
}

fn viewport(v: &Workspace) -> (f32, f32) {
    let state = v.scroll.0.borrow();
    (
        -f32::from(state.base_handle.offset().y),
        f32::from(state.last_item_size.unwrap().item.height),
    )
}

fn sample(handle: Main, cx: &mut AsyncApp) -> Result<()> {
    let (count, (cards, keys)) =
        handle.read_with(cx, |v, _| (v.devices.len(), v.devices.summary_bytes()))?;
    let mut max_builds = 0;
    let mut max_rows = 0;
    let mut max_outside = 0;
    let mut elapsed = Vec::new();
    let mut last = Instant::now();
    for n in 0..32 {
        let top = count / 2 + n;
        scroll(handle, top, cx)?;
        let now = Instant::now();
        elapsed.push(now.duration_since(last).as_micros());
        last = now;
        handle.update(cx, |v, _, _| -> Result<()> {
            let mut built = v.measured_rows.take().unwrap();
            max_builds = max_builds.max(built.len());
            built.sort_unstable();
            built.dedup();
            let (offset, height) = viewport(v);
            let first = (offset / ROW_HEIGHT).floor() as usize;
            let end = ((offset + height) / ROW_HEIGHT).ceil() as usize;
            ensure!(
                first == top && end > first,
                "expected {top}, got {first}..{end}"
            );
            ensure!(
                (first..end).all(|index| built.contains(&index)),
                "visible row missing"
            );
            let outside = built.iter().filter(|i| !(first..end).contains(i)).count();
            max_outside = max_outside.max(outside);
            max_rows = max_rows.max(built.len());
            // GPUI measures a representative row independently of visible rows.
            ensure!(
                outside <= 1 && max_builds <= end - first + 4,
                "unbounded row builds: {max_builds}"
            );
            Ok(())
        })??;
    }
    let slow = elapsed.iter().filter(|&&us| us > 16_667).count();
    elapsed.sort_unstable();
    let p95 = elapsed[elapsed.len() * 95 / 100];
    println!(
        "device-probe rows={count} draws=32 maxBuilds={max_builds} maxRows={max_rows} maxOutside={max_outside} intervalP95us={p95} cardBytes={cards} indexBytes={keys} over16ms={slow}"
    );
    Ok(())
}

fn sample_search(handle: Main, count: usize, cx: &mut AsyncApp) -> Result<()> {
    let mut timings = Vec::new();
    for query in ["1", "12", "123", ""].into_iter().cycle().take(32) {
        let start = Instant::now();
        handle.update(cx, |v, _, cx| {
            v.devices.search(query);
            v.show_selection();
            cx.notify();
        })?;
        redraw(handle, cx)?;
        timings.push(start.elapsed().as_micros());
    }
    ensure!(handle.read_with(cx, |v, _| v.devices.len())? == count);
    timings.sort_unstable();
    let slow = timings.iter().filter(|&&us| us > 16_667).count();
    let p95 = timings[timings.len() * 95 / 100];
    println!("search-probe rows={count} draws=32 filterP95us={p95} over16ms={slow}");
    Ok(())
}

fn anchored(
    handle: Main,
    top: DeviceId,
    selected: Option<DeviceId>,
    cx: &mut AsyncApp,
) -> Result<()> {
    handle.read_with(cx, |v, _| -> Result<()> {
        let (offset, _) = viewport(v);
        let index = (offset / ROW_HEIGHT).floor() as usize;
        ensure!(
            v.devices.at(index).is_some_and(|d| d.device_id == top),
            "lost reading anchor"
        );
        ensure!(
            (offset % ROW_HEIGHT - 17.).abs() < 0.1,
            "row offset changed: {offset}"
        );
        ensure!(
            v.devices.current().map(|d| d.device_id) == selected,
            "retargeted device"
        );
        Ok(())
    })?
}

fn visible(handle: Main, index: usize, cx: &mut AsyncApp) -> Result<()> {
    handle.update(cx, |v, w, _| -> Result<()> {
        let (offset, height) = viewport(v);
        let y = index as f32 * ROW_HEIGHT;
        ensure!(v.list_focus.is_focused(w), "list lost focus");
        ensure!(
            v.devices.position() == Some(index),
            "expected {index}, got {:?}",
            v.devices.position()
        );
        ensure!(
            y >= offset && y + ROW_HEIGHT <= offset + height,
            "clipped selection {index} at {offset} + {height}"
        );
        Ok(())
    })?
}

pub(super) fn exercise(
    handle: Main,
    cx: &mut AsyncApp,
    key: &impl Fn(&mut AsyncApp, &'static str) -> Result<()>,
    draw: &impl Fn(&mut AsyncApp, &str) -> Result<()>,
) -> Result<()> {
    let mut rows: Vec<_> = handle.read_with(cx, |v, _| {
        (0..v.devices.len())
            .map(|i| v.devices.at(i).unwrap().clone())
            .collect()
    })?;
    for count in [80, 100, 1_000, rows.len()] {
        replace(handle, &rows[..count], cx)?;
        sample(handle, cx)?;
        sample_search(handle, count, cx)?;
    }

    handle.update(cx, |v, w, cx| {
        v.field.focus_handle(cx).focus(w, cx);
        v.devices.select_index(7);
    })?;
    key(cx, "end")?;
    ensure!(
        handle.read_with(cx, |v, _| v.devices.position() == Some(7))?,
        "text editing moved selection"
    );
    handle.update(cx, |v, w, cx| v.list_focus.focus(w, cx))?;
    key(cx, "end")?;
    visible(handle, rows.len() - 1, cx)?;
    let page = handle.read_with(cx, |v, _| (viewport(v).1 / ROW_HEIGHT) as usize)?;
    key(cx, "pageup")?;
    visible(handle, rows.len() - 1 - page, cx)?;
    key(cx, "pagedown")?;
    visible(handle, rows.len() - 1, cx)?;
    key(cx, "home")?;
    visible(handle, 0, cx)?;

    // Scroll independently of selection. Keyboard focus belongs to the list,
    // never a retained offscreen row.
    key(cx, "down")?;
    visible(handle, 1, cx)?;
    let mid = rows.len() / 2;
    scroll(handle, mid, cx)?;
    let built = handle.update(cx, |v, _, _| v.measured_rows.take().unwrap())?;
    ensure!(built.iter().all(|&i| i == 0 || i >= mid));
    ensure!(!built.contains(&1), "retained a focused offscreen row");
    let original = rows[1].device_id;
    let anchor = rows[mid].device_id;
    anchored(handle, anchor, Some(original), cx)?;
    let added = rows.pop().unwrap();
    replace(handle, &rows, cx)?;
    rows.insert(0, added);
    replace(handle, &rows, cx)?;
    anchored(handle, anchor, Some(original), cx)?;
    rows.rotate_right(415);
    replace(handle, &rows, cx)?;
    anchored(handle, anchor, Some(original), cx)?;
    let old = rows.iter().position(|d| d.device_id == anchor).unwrap();
    rows.remove(old);
    let successor = rows[old].device_id;
    replace(handle, &rows, cx)?;
    anchored(handle, successor, Some(original), cx)?;
    key(cx, "down")?;
    let position = rows.iter().position(|d| d.device_id == original).unwrap();
    visible(handle, position + 1, cx)?;

    let chosen = rows[old].device_id;
    rows.rotate_right(712);
    handle.update(cx, |v, _, cx| {
        v.devices.select(chosen);
        v.show_selection();
        v.replace_devices(rows.as_slice().into(), Arc::default());
        cx.notify();
    })?;
    redraw(handle, cx)?;
    visible(handle, old + 712, cx)?;
    draw(cx, "devices-reordered.png")?;
    rows.retain(|row| row.device_id != chosen);
    replace(handle, &rows, cx)?;
    key(cx, "enter")?;
    ensure!(handle.read_with(cx, |v, _| v.devices.current().is_none()
        && v.live.confirm.is_none())?);
    println!(
        "OK: device viewport, insertion, reorder, removed anchor, keyboard focus and stale selection"
    );
    Ok(())
}

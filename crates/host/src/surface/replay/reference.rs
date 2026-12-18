//! Feed the frozen pre-migration snapshots directly, bypassing Capture.
use super::{AREA, GuestBatch};
use serde_json::Value;
use synra_plugin_api::gestures::{Contact, Contacts, Kind, MAX_BATCH, Sample, Surface};

fn contact(p: &Value) -> Contact {
    Contact {
        id: p[0].as_u64().unwrap() as u32,
        x: p[1].as_f64().unwrap(),
        y: p[2].as_f64().unwrap(),
    }
}

pub(super) fn batches(trace: &Value) -> Vec<GuestBatch> {
    let frames = trace["reference"].as_array().unwrap();
    let mut previous = 0;
    let mut samples = vec![];
    for (i, frame) in frames.iter().enumerate() {
        let current = frame[1].as_array().unwrap();
        let points = match current.as_slice() {
            [] => Contacts::Empty,
            [a] => Contacts::One(contact(a)),
            [a, b] => Contacts::Two([contact(a), contact(b)]),
            _ => panic!("invalid reference"),
        };
        let kind = if current.len() > previous {
            Kind::Down
        } else if current.len() < previous {
            Kind::Up
        } else if frames
            .get(i + 1)
            .is_some_and(|f| f[1].as_array().unwrap().len() < current.len())
        {
            Kind::FinalPosition
        } else if i > 0 && frames[i - 1][1] == frame[1] {
            Kind::Hold
        } else {
            Kind::Move
        };
        let id = i as u64 + 1;
        samples.push(Sample {
            first_id: id,
            id,
            kind,
            points,
            time_us: frame[0].as_u64().unwrap() * 1000,
        });
        previous = current.len();
    }
    let area = Surface {
        view_id: 1,
        node: 4,
        generation: 6,
        scale: AREA.scale,
        width: f64::from(AREA.width) / AREA.scale,
        height: f64::from(AREA.height) / AREA.scale,
    };
    samples
        .chunks(MAX_BATCH)
        .map(|s| GuestBatch::new(area, s.to_vec()).unwrap())
        .collect()
}

pub(crate) use synra_host::rules::device_link;
pub(super) use synra_host::rules::parse_device_link as parse;

#[cfg(test)]
mod tests {
    use super::*;
    use synra_host::DeviceId;
    const BASE: &str = "synra://device";
    use crate::opening::{Inbox, Open, Target};

    #[test]
    fn device_links_survive_handoff_and_deduplicate_by_id() {
        let id = DeviceId::new();
        let inbox = Inbox::default();
        for raw in [device_link(id), format!("SYNRA://DEVICE/?id={id}")] {
            let open = Open::argument(raw.as_ref()).unwrap();
            let bytes = serde_json::to_vec(&open).unwrap();
            inbox
                .admit(serde_json::from_slice(&bytes).unwrap())
                .unwrap();
        }
        let first = inbox.peek().unwrap();
        assert!(inbox.take(first.id).unwrap().target == Target::Device(id));
        assert!(inbox.peek().is_none());
    }

    #[test]
    fn uncertain_device_links_drop_the_body_and_never_become_actions() {
        let id = "abcdef01-2345-4678-9abc-123456789abc";
        let nil = "00000000-0000-0000-0000-000000000000";
        for raw in [
            format!("{BASE}?id={nil}"),
            format!("{BASE}?id={}", id.to_uppercase()),
            format!("{BASE}?id={id}&id={id}"),
            format!("{BASE}?id={id}#pair"),
            format!("{BASE}?id={id}&pair=true"),
            format!("{BASE}/pair?id={id}"),
            format!("synra://user@device?id={id}"),
            format!("{BASE}?id=%61{}", &id[1..]),
            format!("{BASE}?id={id}\n"),
        ] {
            let open = Open::argument(raw.as_ref()).unwrap();
            assert!(open.target == Target::UnknownLink);
            assert!(!serde_json::to_string(&open).unwrap().contains("pair"));
        }
        let mut forged = Open::argument(device_link(DeviceId::new()).as_ref()).unwrap();
        forged.target = Target::Device(DeviceId::from_uuid(uuid::Uuid::nil()));
        assert!(Inbox::default().admit(forged).is_err());
    }
}

use super::*;
use gpui::{Render, TestAppContext, VisualTestContext, size};

struct Review {
    scroll: ScrollHandle,
    online: bool,
}

impl Render for Review {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let ui = current(cx);
        let details = column().children((0..20).map(|i| ui.text(format!("Detail {i}"))));
        let panel = Outgoing {
            encrypted: true,
            heading: "Confirm file transfer",
            peer: "12345678-1234-4123-8123-123456789abc".parse().unwrap(),
            name: "Studio laptop",
            details,
            online: self.online,
        };
        column().size_full().child(
            panel.render(
                &self.scroll,
                ui.button("cancel", "Cancel", ButtonStyle::Quiet),
                ui.button("send", "Send", ButtonStyle::Primary)
                    .debug_selector(|| "send-action".into()),
                cx,
            ),
        )
    }
}

#[gpui::test]
fn scrolling_keeps_warning_and_decisions_visible_in_a_compact_review(cx: &mut TestAppContext) {
    cx.update(|cx| cx.set_global(crate::language::Current(synra_host::Language::English)));
    let scroll = ScrollHandle::new();
    let review = cx.add_window(|_, _| Review {
        scroll: scroll.clone(),
        online: true,
    });
    let mut visual = VisualTestContext::from_window(review.into(), cx);
    visual.simulate_resize(size(px(350.), px(330.)));
    visual.update(|w, cx| w.draw(cx).clear(cx));
    let warning = visual.debug_bounds("outgoing-warning").unwrap();
    let actions = visual.debug_bounds("outgoing-actions").unwrap();
    assert!(scroll.bounds().size.height > px(0.));
    assert!(scroll.bounds().bottom() <= warning.top());
    assert!(warning.bottom() <= actions.top());
    assert!(actions.bottom() <= px(330.));
    assert!(visual.debug_bounds("send-action").is_some());
    assert!(scroll.max_offset().y > scroll.bounds().size.height);
    for key in ["pagedown", "end", "pageup", "home"] {
        visual.update(|w, cx| {
            crate::viewport::read_page(&scroll, key, w);
            w.draw(cx).clear(cx);
        });
        let bottom = -scroll.max_offset().y;
        match key {
            "end" => assert_eq!(scroll.offset().y, bottom),
            "home" => assert_eq!(scroll.offset().y, px(0.)),
            _ => assert!(scroll.offset().y > bottom && scroll.offset().y < px(0.)),
        }
        assert_eq!(visual.debug_bounds("outgoing-warning"), Some(warning));
        assert_eq!(visual.debug_bounds("outgoing-actions"), Some(actions));
    }
    review
        .update(cx, |v, _, cx| {
            v.online = false;
            cx.notify();
        })
        .unwrap();
    visual.update(|w, cx| w.draw(cx).clear(cx));
    assert!(visual.debug_bounds("send-action").is_none());
    assert!(visual.debug_bounds("outgoing-actions").is_some());
}

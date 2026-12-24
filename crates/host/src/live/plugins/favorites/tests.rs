use super::*;
use crate::{ActionIcon, Navigation, Shortcut};
use synra_protocol::PluginId;

fn plugin(name: &str) -> PluginCard {
    PluginCard {
        key: PluginKey {
            id: PluginId::parse(&format!("@test/{name}")).unwrap(),
            revision: 1,
        },
        description: None,
        title: "Same title".into(),
        version: "1".into(),
        source: None,
        directory: Default::default(),
        signer: None,
        publisher: "test".into(),
        approved: true,
        enabled: true,
        active: true,
        has_view: true,
        shares_files: false,
        missing_view_component: None,
        favorite: false,
        navigation: Navigation {
            home: Some(Shortcut {
                id: "open".into(),
                title: "Shortcut".into(),
                icon: ActionIcon::Application,
            }),
            default_visible: true,
            ..Default::default()
        },
        capabilities: vec![],
        failure: None,
    }
}

#[test]
fn explicit_choices_follow_ids_across_restart_and_upgrade() {
    let mut cards = [plugin("alpha"), plugin("beta")];
    let mut prefs = Favorites::default();
    prefs.apply(&mut cards);
    assert!(cards.iter().all(|p| p.favorite));
    prefs.set(&cards, &cards[0], false);
    let saved = serde_json::to_string(&prefs).unwrap();
    let mut prefs: Favorites = serde_json::from_str(&saved).unwrap();
    cards[0].key.revision += 1;
    cards[0].navigation.home.as_mut().unwrap().title = "Renamed".into();
    prefs.apply(&mut cards);
    assert!(!cards[0].favorite && cards[1].favorite);
    prefs.set(&cards, &cards[0], true);
    cards[0].navigation.default_visible = false;
    prefs.apply(&mut cards);
    assert_eq!(cards[0].navigation.position, Some(1));
    cards[0].navigation.home.as_mut().unwrap().id = "different".into();
    prefs.apply(&mut cards);
    assert!(!cards[0].favorite);
    prefs.clear("@test/alpha");
    assert!(prefs.pinned.is_empty());
    assert_eq!(prefs.order, [identity(&cards[1])]);
}

#[test]
fn reordering_does_not_change_catalog_or_dispatch_stale_keys() {
    let mut cards = [plugin("alpha"), plugin("beta"), plugin("gamma")];
    let mut prefs = Favorites::default();
    prefs.apply(&mut cards);
    let first = cards[0].key.clone();
    assert!(prefs.reorder(&cards, &first, true).is_err());
    prefs.reorder(&cards, &first, false).unwrap();
    cards[0].key.revision += 1;
    cards[1].active = false;
    prefs.apply(&mut cards);
    assert!(prefs.reorder(&cards, &first, false).is_err());
    assert_eq!(cards[1].navigation.position, None);
    prefs.reorder(&cards, &cards[2].key, true).unwrap();
    cards[1].active = true;
    prefs.apply(&mut cards);
    assert_eq!(cards[0].key.id, first.id);
    assert_eq!(
        cards.map(|p| p.navigation.position),
        [Some(2), Some(0), Some(1)]
    );
}

#[test]
fn a_share_handler_does_not_supply_navigation() {
    let mut cards = [plugin("files")];
    cards[0].navigation = Navigation::default();
    cards[0].shares_files = true;
    let mut prefs = Favorites::default();
    prefs.apply(&mut cards);
    assert!(!cards[0].favorite);
    prefs.set(&cards, &cards[0], true);
    prefs.apply(&mut cards);
    assert!(cards[0].favorite);
    cards[0].has_view = false;
    prefs.apply(&mut cards);
    assert!(!cards[0].favorite);
}

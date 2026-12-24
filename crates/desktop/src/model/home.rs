//! Home only projects navigation hints. Plugin code never chooses an entry point.
use synra_host::{PluginKey, PluginLibrary, Snapshot};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Guide {
    #[default]
    Waiting,
    DeviceError,
    PluginError,
    Connect,
    Install,
    Review(PluginKey),
    Pending,
    Manage,
    Offline,
    Ready,
}

#[derive(Default)]
pub(crate) struct Home {
    favorites: Vec<usize>,
    favorite_offset: usize,
    pub guide: Guide,
    pub marked_ready: bool,
}

impl Home {
    pub fn favorite_count(&self) -> usize {
        self.favorites.len()
    }

    pub fn favorite_page(&self, size: usize) -> (usize, &[usize]) {
        let page = self.favorite_offset / size;
        let start = page * size;
        (
            page,
            &self.favorites[start..(start + size).min(self.favorites.len())],
        )
    }

    pub fn show_favorites(&mut self, offset: usize) {
        self.favorite_offset = offset.min(self.favorites.len().saturating_sub(1));
    }

    pub fn refresh(&mut self, snapshot: &Snapshot, paused: bool) {
        let library = &snapshot.plugins;
        self.favorites.clear();
        if library.ready {
            self.favorites.extend(
                library
                    .installed
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p.has_view && p.favorite)
                    .map(|(i, _)| i),
            );
            self.favorites
                .sort_by_key(|&i| library.installed[i].navigation.position);
        }
        self.show_favorites(self.favorite_offset);
        self.guide = if snapshot.devices_unavailable() {
            Guide::DeviceError
        } else if snapshot.paired_count == 0 {
            Guide::Connect
        } else if library.error.is_some() {
            Guide::PluginError
        } else if !library.ready {
            Guide::Waiting
        } else if paused || library.review.is_some() {
            Guide::Manage
        } else {
            guide(
                library,
                snapshot.devices.iter().any(|d| {
                    d.paired && !d.blocked && (d.online || snapshot.nearby.contains(&d.device_id))
                }),
            )
        };
    }
}

fn guide(library: &PluginLibrary, reachable: bool) -> Guide {
    let cards = &library.installed;
    if cards.is_empty() {
        return Guide::Install;
    }
    let mut pending = cards.iter().filter(|p| {
        !p.approved
            && p.failure.is_none()
            && !p
                .signer
                .as_ref()
                .is_some_and(|s| library.fingerprint_revoked(&s.fingerprint))
    });
    if let Some(card) = pending.next() {
        return if pending.next().is_some() {
            Guide::Pending
        } else {
            Guide::Review(card.key.clone())
        };
    }
    if cards.iter().all(|p| !p.active) {
        Guide::Manage
    } else if !reachable {
        Guide::Offline
    } else {
        Guide::Ready
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_and_unpin_keep_the_last_page_in_range() {
        let mut home = Home {
            favorites: vec![0, 3, 4, 7, 9],
            ..Home::default()
        };
        assert_eq!(home.favorite_page(2), (0, &[0, 3][..]));
        home.show_favorites(3);
        assert_eq!(home.favorite_page(1), (3, &[7][..]));
        assert_eq!(home.favorite_page(2), (1, &[4, 7][..]));
        home.show_favorites(4);
        assert_eq!(home.favorite_page(2), (2, &[9][..]));
        home.favorites.pop();
        home.show_favorites(4);
        assert_eq!(home.favorite_page(2), (1, &[4, 7][..]));
        home.favorites.clear();
        home.show_favorites(2);
        assert_eq!(home.favorite_page(2), (0, &[][..]));
    }
}

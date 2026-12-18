//! Verify complete receiver sequences, independently of Android screen changes.
use anyhow::{Result, ensure};
use synra_core::input::Command::*;
use synra_host::PointerEvent::{self, *};

pub(super) fn check(trace: &str, log: &[PointerEvent]) -> Result<()> {
    let [Created, commands @ .., Released] = log else {
        anyhow::bail!("missing approval or final release: {log:?}");
    };
    match trace {
        "third" | "palm" => ensure!(commands.is_empty(), "unexpected input: {commands:?}"),
        "multi" => {
            let [
                Applied(RightClick),
                scroll @ ..,
                Applied(LeftClick),
                Applied(LeftDown),
                Applied(Move { dx, dy }),
            ] = commands
            else {
                anyhow::bail!("unexpected gesture order: {commands:?}");
            };
            ensure!(*dx > 0. && *dy == 0., "unexpected drag direction");
            ensure!(
                !scroll.is_empty()
                    && scroll.iter().all(
                        |event| matches!(event, Applied(Scroll {dx,dy}) if *dx == 0. && *dy > 0.)
                    ),
                "expected vertical scroll: {scroll:?}"
            );
        }
        "clicks" => ensure!(
            commands.len() == 24 && commands.iter().all(|e| matches!(e, Applied(LeftClick))),
            "expected 24 left clicks: {commands:?}"
        ),
        "motion" => {
            let mut signs = Vec::new();
            for event in commands {
                let Applied(Move { dx, dy }) = event else {
                    anyhow::bail!("unexpected command: {event:?}");
                };
                ensure!(*dy == 0., "unexpected vertical movement");
                if *dx != 0. && signs.last() != Some(&dx.is_sign_positive()) {
                    signs.push(dx.is_sign_positive());
                }
            }
            ensure!(
                signs == [true, false, true, false],
                "expected two round trips: {signs:?}"
            );
        }
        _ => anyhow::bail!("unknown trace"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_clicks_must_reach_the_receiver_exactly_once() {
        let mut log = vec![Created];
        log.extend((0..24).map(|_| Applied(LeftClick)));
        log.push(Released);
        check("clicks", &log).unwrap();
        log.remove(1);
        assert!(check("clicks", &log).is_err());
        log.insert(1, Applied(RightClick));
        assert!(check("clicks", &log).is_err());
    }

    #[test]
    fn failures_cannot_pass_as_clean_cancellation() {
        assert!(check("palm", &[Created, Released]).is_ok());
        assert!(check("third", &[Created, Applied(LeftClick), Released]).is_err());
        assert!(check("third", &[Created]).is_err());
        assert!(check("multi", &[Created, Applied(RightClick), Released]).is_err());
        assert!(check("motion", &[Created, Released]).is_err());
    }
}

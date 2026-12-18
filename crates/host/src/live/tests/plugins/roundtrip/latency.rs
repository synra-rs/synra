//! Profile a control command issued while a real SDK guest is under review.
use super::*;

#[test]
#[ignore = "requires the SDK guest built by scripts/roundtrip.ps1"]
fn command_during_review() -> Result<()> {
    let root = tempfile::tempdir()?;
    let config = profile(&root, "latency");
    let path = config.directory.clone();
    let host = Host::start(config)?;
    wait(&host, |s| s.plugins.ready);
    let package = prepare(root.path())?;
    std::thread::scope(|scope| -> Result<()> {
        let start = Instant::now();
        let worker = scope.spawn(|| host.manage_plugin(Review(package)));
        while !worker.is_finished() && start.elapsed() < Duration::from_secs(5) {
            if fs::read_dir(&path)?
                .flatten()
                .any(|f| f.file_name().to_string_lossy().starts_with(".review-"))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let control = Instant::now();
        host.manage_plugin(Refresh)?;
        let latency = control.elapsed();
        let overlap = !worker.is_finished();
        worker.join().unwrap()?;
        println!(
            "review_us={} refresh_us={} overlapped={overlap}",
            start.elapsed().as_micros(),
            latency.as_micros()
        );
        let current = wait(&host, |s| s.plugins.review.is_some());
        host.manage_plugin(Discard(current.plugins.review.as_ref().unwrap().request))
    })
}

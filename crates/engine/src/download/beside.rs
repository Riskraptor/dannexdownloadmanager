//! Work on the disk, or long sums, beside the runtime's own threads.

use super::Error;

/// `work`, waited for. The program's end drops what hadn't begun yet: that stops the download as
/// a pause does, and is no fault of it.
pub(super) async fn beside<T: Send + 'static>(
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, Error> {
    match tokio::task::spawn_blocking(work).await {
        Ok(done) => Ok(done),
        Err(e) if e.is_cancelled() => Err(Error::Cancelled),
        Err(e) => std::panic::resume_unwind(e.into_panic()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_end_stops_a_write_and_is_no_fault() {
        let runtime = || {
            tokio::runtime::Builder::new_current_thread()
                .build()
                .unwrap()
        };
        assert!(matches!(runtime().block_on(beside(|| 7)), Ok(7)));
        let ended = runtime();
        let its = ended.handle().clone();
        ended.shutdown_background();
        let got = runtime().block_on(async {
            let _there = its.enter();
            beside(|| 7).await
        });
        assert!(matches!(got, Err(Error::Cancelled)), "{got:?}");
    }
}

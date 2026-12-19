//! A check for updates, tried again when no answer comes: each try has a short limit of its own
//! and a fresh connection, so one lost packet costs a few seconds and not the whole wait; the
//! window says where it is ([`Step`]).

use std::future::Future;
use std::pin::pin;
use std::time::Duration;

use super::check::CheckError;

/// Where a check is, as the window says it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Step {
    /// The server was asked.
    #[default]
    Asking,
    /// Its answer takes longer than usual.
    Slow,
    /// None came in time: asked again.
    Again,
    /// There was no connection: tried again.
    NoConnection,
    /// A new version is out: its files and notes are on their way.
    Details,
}

/// One try: the pause before it, and how long it may take.
#[derive(Clone, Copy, Debug)]
pub struct Try {
    pub pause: Duration,
    pub limit: Duration,
}

/// How a check is tried.
#[derive(Clone, Copy, Debug)]
pub struct Plan {
    pub tries: &'static [Try],
    /// A first try without an answer for this long is a slow line.
    pub slow_after: Duration,
}

const fn secs(pause: u64, limit: u64) -> Try {
    Try {
        pause: Duration::from_secs(pause),
        limit: Duration::from_secs(limit),
    }
}

/// The window's and the automatic check's: an answer usually takes under a second. The last try
/// is long enough for a slow line, half a minute in all.
pub const PLAN: Plan = Plan {
    tries: &[secs(0, 6), secs(1, 8), secs(2, 13)],
    slow_after: Duration::from_secs(3),
};

/// Whether trying again may help: no answer, no connection, or a server that fails for a moment.
/// What was answered (a limit, the proxy's refusal, something else than a release) stands.
fn may_pass(e: &CheckError) -> bool {
    match e {
        CheckError::TimedOut | CheckError::Offline(_) => true,
        CheckError::Server(status) => *status >= 500,
        CheckError::Limited | CheckError::Proxy | CheckError::BadAnswer(_) => false,
    }
}

/// `ask`'s answer, asked again as `plan` says; `on` hears where it is.
pub async fn answer<T, F: Future<Output = Result<T, CheckError>>>(
    plan: Plan,
    on: impl Fn(Step),
    mut ask: impl FnMut() -> F,
) -> Result<T, CheckError> {
    let mut last = CheckError::TimedOut;
    for (n, t) in plan.tries.iter().enumerate() {
        if n == 0 {
            on(Step::Asking);
        } else {
            on(match last {
                CheckError::Offline(_) => Step::NoConnection,
                _ => Step::Again,
            });
            tokio::time::sleep(t.pause).await;
        }
        let mut asked = pin!(tokio::time::timeout(t.limit, ask()));
        let answered = if n == 0 {
            tokio::select! {
                r = &mut asked => r,
                () = tokio::time::sleep(plan.slow_after) => {
                    on(Step::Slow);
                    asked.await
                }
            }
        } else {
            asked.await
        };
        match answered.unwrap_or(Err(CheckError::TimedOut)) {
            Err(e) if may_pass(&e) => {
                tracing::info!("update check: try {} got no answer: {e:?}", n + 1);
                last = e;
            }
            other => return other,
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    const fn ms(pause: u64, limit: u64) -> Try {
        Try {
            pause: Duration::from_millis(pause),
            limit: Duration::from_millis(limit),
        }
    }
    const FAST: Plan = Plan {
        tries: &[ms(0, 200), ms(5, 200), ms(5, 200)],
        slow_after: Duration::from_millis(40),
    };

    /// Runs a check whose tries answer `answers` in turn (None: never), and what the window
    /// heard.
    async fn run(
        answers: &[Option<Result<u8, CheckError>>],
    ) -> (Result<u8, CheckError>, Vec<Step>, usize) {
        let (asked, steps) = (Cell::new(0), RefCell::new(Vec::new()));
        let got = answer(
            FAST,
            |s| steps.borrow_mut().push(s),
            || {
                let a = answers[asked.get()].clone();
                asked.set(asked.get() + 1);
                async move {
                    match a {
                        Some(a) => a,
                        None => std::future::pending().await,
                    }
                }
            },
        )
        .await;
        (got, steps.into_inner(), asked.get())
    }

    #[tokio::test]
    async fn an_answer_at_once_is_asked_for_once() {
        assert_eq!(run(&[Some(Ok(7))]).await, (Ok(7), vec![Step::Asking], 1));
    }

    /// A silent server: said to be slow, then asked again; its answer then counts.
    #[tokio::test]
    async fn no_answer_is_tried_again_soon() {
        let (got, steps, asked) = run(&[None, Some(Ok(7))]).await;
        assert_eq!((got, asked), (Ok(7), 2));
        assert_eq!(steps, [Step::Asking, Step::Slow, Step::Again]);
        let (got, _, asked) = run(&[None, None, None]).await;
        assert_eq!((got, asked), (Err(CheckError::TimedOut), 3));
    }

    #[tokio::test]
    async fn a_line_that_comes_back() {
        let off = || Some(Err(CheckError::Offline("dns".into())));
        let (got, steps, _) = run(&[off(), off(), Some(Ok(7))]).await;
        assert_eq!(got, Ok(7));
        assert_eq!(
            steps,
            [Step::Asking, Step::NoConnection, Step::NoConnection]
        );
        let (got, ..) = run(&[off(), off(), off()]).await;
        assert_eq!(got, Err(CheckError::Offline("dns".into())));
        let (got, ..) = run(&[Some(Err(CheckError::Server(502))), Some(Ok(7))]).await;
        assert_eq!(got, Ok(7));
    }

    /// What the server did say isn't asked again: its limit would only last longer.
    #[tokio::test]
    async fn an_answer_that_stands() {
        for e in [
            CheckError::Limited,
            CheckError::Proxy,
            CheckError::Server(404),
            CheckError::BadAnswer("x".into()),
        ] {
            let (got, _, asked) = run(&[Some(Err(e.clone()))]).await;
            assert_eq!((got, asked), (Err(e), 1));
        }
    }

    /// No wait longer than half a minute, and the first sign of a slow line well before the
    /// first try ends.
    #[test]
    fn the_plan() {
        let all: Duration = PLAN.tries.iter().map(|t| t.pause + t.limit).sum();
        assert!(all <= Duration::from_secs(30), "{all:?}");
        assert!(PLAN.slow_after * 2 <= PLAN.tries[0].limit);
        assert!(PLAN.tries.windows(2).all(|t| t[0].limit < t[1].limit));
    }
}

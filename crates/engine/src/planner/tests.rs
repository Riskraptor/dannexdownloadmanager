use super::*;
use proptest::prelude::*;

const MB: u64 = 1 << 20;

fn check_invariants(p: &Planner) {
    let mut expect = 0;
    let mut workers = std::collections::HashSet::new();
    for s in p.segments() {
        assert_eq!(s.start, expect, "segments contiguous: {:?}", p.segments());
        assert!(
            s.start <= s.cursor && s.cursor <= s.reserved && s.reserved <= s.end,
            "{s:?}"
        );
        assert!(s.start < s.end, "no empty segments: {s:?}");
        if let Some(w) = s.worker {
            assert!(workers.insert(w), "worker {w} holds two segments");
        }
        expect = s.end;
    }
    assert_eq!(expect, p.size());
}

#[test]
fn first_worker_gets_whole_file_second_splits_in_half() {
    let mut p = Planner::new(100 * MB, MB);
    assert_eq!(
        p.assign(0, None),
        Some(Assignment {
            from: 0,
            to: 100 * MB,
            written: 0,
            preempted: None
        })
    );
    assert_eq!(
        p.assign(1, None),
        Some(Assignment {
            from: 50 * MB,
            to: 100 * MB,
            written: 0,
            preempted: None
        })
    );
    assert_eq!(p.segments()[0].end, 50 * MB);
    check_invariants(&p);
}

#[test]
fn a_split_below_the_floor_is_left_to_the_connection_that_has_it() {
    let mut p = Planner::new(8 * MB, 12 * 1024);
    p.assign(0, None).unwrap();
    // A half of 4 MB arrives sooner where it is than on a new request worth 5 MB of waiting.
    p.set_split_floor(5 * MB);
    assert_eq!(p.assign(1, None), None);
    assert_eq!(p.segments().len(), 1, "nothing split");
    // Worth 3 MB of waiting: the 4 MB half is taken.
    p.set_split_floor(3 * MB);
    assert_eq!(p.assign(1, None).map(|a| a.from), Some(4 * MB));
    // An unassigned part (a connection that failed) is taken whatever the floor.
    p.release(1);
    p.set_split_floor(100 * MB);
    assert_eq!(p.assign(2, None).map(|a| a.from), Some(4 * MB));
    check_invariants(&p);
}

#[test]
fn reassigned_segment_reports_the_bytes_already_written() {
    let mut p = Planner::new(10 * MB, MB);
    p.assign(0, None).unwrap();
    assert_eq!(p.claim(0, 0, 3 * MB), Claim::Granted(3 * MB));
    assert_eq!(p.commit(0, 3 * MB), None);
    p.release(0); // the connection failed
    let a = p.assign(0, None).unwrap();
    assert_eq!(
        (a.from, a.written),
        (3 * MB, 3 * MB),
        "resume point and data before it"
    );
    check_invariants(&p);
}

#[test]
fn ramp_up_always_halves_the_largest() {
    let mut p = Planner::new(64 * MB, MB);
    for w in 0..8 {
        p.assign(w, None).unwrap();
        check_invariants(&p);
    }
    let starts: Vec<u64> = p.segments().iter().map(|s| s.start / MB).collect();
    // Largest first, lowest position on ties: 0|32 → 0|16|32|48 → 0|8|16|24|32|40|48|56.
    assert_eq!(starts, vec![0, 8, 16, 24, 32, 40, 48, 56]);
}

/// Row l.511: connections that start together get equal parts, however many they are, each
/// asking for its own alone. In halves, six got two parts of 16 MB and four of 8 MB, and the
/// first five asked for parts cut short a moment later.
#[test]
fn connections_that_start_together_share_equally() {
    let mut p = Planner::new(60 * MB, 12 * 1024);
    p.assign(0, None).unwrap();
    p.share(6, 0, 64 * 1024);
    check_invariants(&p);
    let mut asked: Vec<Assignment> = (1..6).map(|w| p.assign(w, None).unwrap()).collect();
    check_invariants(&p);
    asked.sort_by_key(|a| a.from);
    let parts: Vec<(u64, u64)> = asked.iter().map(|a| (a.from / MB, a.to / MB)).collect();
    assert_eq!(
        parts,
        vec![(10, 20), (20, 30), (30, 40), (40, 50), (50, 60)]
    );
    for a in &asked {
        assert!(
            p.segments().iter().any(|s| s.end == a.to),
            "{a:?} cut short"
        );
    }
    assert_eq!(p.segments()[0].end, 10 * MB);
}

/// After a resume the largest parts left are shared, whatever the old cuts were; what is done
/// stays so.
#[test]
fn a_resume_shares_what_is_left() {
    let seg = |start, cursor, end| SavedSegment {
        start: start * MB,
        cursor: cursor * MB,
        end: end * MB,
    };
    let saved = [seg(0, 32, 32), seg(32, 60, 64), seg(64, 70, 100)];
    let mut p = Planner::resume(100 * MB, 12 * 1024, &saved).unwrap();
    assert_eq!(p.parts_left(), 2);
    p.share(4, 0, 64 * 1024);
    check_invariants(&p);
    let left: Vec<u64> = p
        .segments()
        .iter()
        .map(|s| (s.end - s.cursor) / MB)
        .collect();
    assert_eq!(left, vec![0, 4, 10, 10, 10]);
    assert_eq!(p.downloaded(), 66 * MB);
    // A part too small for two shares stays whole.
    let mut p = Planner::new(100 * 1024, 12 * 1024);
    p.share(8, 0, 64 * 1024);
    assert_eq!(p.segments().len(), 1);
}

/// The connection already receiving keeps what it gets while the others' requests wait.
#[test]
fn a_share_leaves_the_first_connection_its_start() {
    let mut p = Planner::new(50 * MB, 12 * 1024);
    p.assign(0, None).unwrap();
    assert_eq!(p.claim(0, 0, MB), Claim::Granted(MB));
    p.commit(0, MB);
    p.share(4, 9 * MB, 64 * 1024);
    check_invariants(&p);
    let ends: Vec<u64> = p.segments().iter().map(|s| s.end / MB).collect();
    assert_eq!(ends, vec![20, 30, 40, 50]);
}

/// A server that takes two connections: the second starts in the middle of what the first is on
/// its way to, so the first one's answer, which runs to the end of the file, goes on into the
/// parts after its own instead of being dropped and asked for again.
#[test]
fn the_second_connection_starts_ahead_of_the_first() {
    let mut p = Planner::new(80 * MB, 12 * 1024);
    p.assign(0, None).unwrap();
    p.share(8, 0, 64 * 1024);
    assert_eq!(p.assign(1, None).unwrap().from, 40 * MB);
    assert_eq!(p.claim(0, 0, 10 * MB), Claim::Granted(10 * MB));
    assert!(p.absorb_next(0, 80 * MB));
    assert_eq!(p.segments()[0].end, 20 * MB);
    // Nobody before them: in order.
    let mut p = Planner::new(80 * MB, 12 * 1024);
    p.share(8, 0, 64 * 1024);
    assert_eq!(p.assign(0, None).unwrap().from, 0);
}

#[test]
fn finished_worker_takes_over_next_segment_not_yet_receiving() {
    let mut p = Planner::new(10 * MB, MB);
    p.assign(0, None).unwrap(); // [0, 10)
    let a1 = p.assign(1, None).unwrap(); // [5, 10), worker 1 still connecting
    assert_eq!(p.claim(0, 0, 5 * MB), Claim::Granted(5 * MB));
    assert_eq!(
        p.commit(0, 5 * MB),
        Some(5 * MB),
        "worker 0 reached the start marker"
    );

    let a = p.assign(0, Some(5 * MB)).unwrap();
    assert_eq!(
        a,
        Assignment {
            from: a1.from,
            to: a1.to,
            written: 0,
            preempted: Some(1)
        }
    );
    assert_eq!(
        p.claim(1, a1.from, 1),
        Claim::Lost,
        "preempted worker must re-ask"
    );
    check_invariants(&p);
}

#[test]
fn a_request_still_on_its_way_is_not_taken_over() {
    // With a grace, the pending connection keeps its segment until it has waited that long;
    // the free one splits instead.
    let grace = std::time::Duration::from_millis(60);
    let setup = || {
        let mut p = Planner::new(10 * MB, MB);
        p.set_preempt_after(grace);
        p.assign(0, None).unwrap(); // [0, 10)
        p.assign(1, None).unwrap(); // [5, 10), worker 1 still connecting
        assert_eq!(p.claim(0, 0, 5 * MB), Claim::Granted(5 * MB));
        assert_eq!(p.commit(0, 5 * MB), Some(5 * MB));
        p
    };
    let mut p = setup();
    let a = p.assign(0, Some(5 * MB)).unwrap();
    assert_eq!(a.preempted, None, "worker 1 only just got its segment");
    check_invariants(&p);
    // Once it has waited past the grace, IDM's rule applies.
    let mut p = setup();
    std::thread::sleep(grace + std::time::Duration::from_millis(10));
    let a = p.assign(0, Some(5 * MB)).unwrap();
    assert_eq!(a.preempted, Some(1));
    check_invariants(&p);
}

#[test]
fn finished_worker_splits_largest_when_next_already_receiving() {
    let mut p = Planner::new(10 * MB, MB);
    p.assign(0, None).unwrap();
    p.assign(1, None).unwrap(); // [5, 10)
    assert_eq!(p.claim(1, 5 * MB, 1024), Claim::Granted(1024)); // worker 1 is receiving
    p.claim(0, 0, 5 * MB);
    p.commit(0, 5 * MB);

    let a = p.assign(0, Some(5 * MB)).unwrap();
    assert_eq!(a.preempted, None);
    assert!(
        a.from > 5 * MB + 1024 && a.to == 10 * MB,
        "split worker 1's remainder: {a:?}"
    );
    check_invariants(&p);
}

#[test]
fn no_split_below_min_split() {
    let mut p = Planner::new(MB, MB);
    assert!(p.assign(0, None).is_some());
    assert_eq!(p.assign(1, None), None, "halves would be < min_split");
}

#[test]
fn split_shortens_the_owner_who_then_finishes_early() {
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap();
    assert_eq!(p.claim(0, 0, MB), Claim::Granted(MB)); // reserved = 1 MB, not committed yet
    let a = p.assign(1, None).unwrap();
    assert_eq!(a.from, MB + 7 * MB / 2 - (MB + 7 * MB / 2) % ALIGN); // half of the unclaimed part
    p.commit(0, MB);
    // Worker 0 asks for more than is left before the new boundary.
    assert_eq!(p.claim(0, MB, 100 * MB), Claim::Granted(a.from - MB));
    assert_eq!(p.commit(0, a.from), Some(a.from));
    check_invariants(&p);
}

#[test]
fn release_drops_uncommitted_claims() {
    let mut p = Planner::new(4 * MB, MB);
    p.assign(0, None).unwrap();
    p.claim(0, 0, 3000);
    p.commit(0, 1000);
    p.release(0);
    assert_eq!(p.segments()[0].reserved, 1000);
    assert_eq!(
        p.assign(7, None).unwrap().from,
        1000,
        "resumes from the committed cursor"
    );
}

#[test]
fn save_resume_round_trip() {
    let mut p = Planner::new(16 * MB, MB);
    p.assign(0, None).unwrap();
    p.assign(1, None).unwrap();
    p.claim(0, 0, 3 * MB);
    p.commit(0, 2 * MB);
    let saved = p.save();
    let mut r = Planner::resume(16 * MB, MB, &saved).unwrap();
    assert_eq!(r.downloaded(), 2 * MB);
    assert_eq!(r.active_workers(), 0);
    assert_eq!(r.assign(5, None).unwrap().from, 2 * MB);
    check_invariants(&r);
}

#[test]
fn resume_rejects_bad_state() {
    let s = |start, cursor, end| SavedSegment { start, cursor, end };
    assert!(Planner::resume(10, 1, &[s(0, 0, 5)]).is_err(), "short");
    assert!(
        Planner::resume(10, 1, &[s(0, 0, 5), s(6, 6, 10)]).is_err(),
        "gap"
    );
    assert!(
        Planner::resume(10, 1, &[s(0, 6, 5), s(5, 5, 10)]).is_err(),
        "cursor past end"
    );
    assert!(Planner::resume(10, 1, &[s(0, 0, 10)]).is_ok());
    assert!(Planner::resume(0, 1, &[]).is_ok());
}

#[test]
fn make_single_returns_the_file_to_the_first_connection() {
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap();
    p.assign(1, None).unwrap(); // [4, 8) — its range request will come back 200
    p.claim(0, 0, MB);
    assert!(p.make_single(0));
    assert_eq!(p.segments().len(), 1);
    assert_eq!(p.segments()[0].end, 8 * MB);
    assert_eq!(p.claim(1, 4 * MB, 1), Claim::Lost);
    assert_eq!(p.assign(2, None), None, "no more splitting");
    assert_eq!(p.claim(0, MB, 7 * MB), Claim::Granted(7 * MB));
    check_invariants(&p);
}

#[test]
fn make_single_refuses_when_others_have_data() {
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap();
    p.assign(1, None).unwrap();
    p.claim(1, 4 * MB, 10);
    p.commit(1, 4 * MB + 10);
    assert!(!p.make_single(0));
    assert!(!p.make_single(1), "worker 1 doesn't own byte 0");
}

#[test]
fn the_probe_takes_over_the_split_off_segments_nothing_arrived_for() {
    // The probe's plain GET runs to the end of the file while connections 1 and 2 split
    // its segment; their range requests got a 200 and they stopped (CI saw the probe then end
    // at its shortened boundary and the whole file fetched again).
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap(); // [0, 8)
    p.assign(1, None).unwrap(); // [4, 8)
    p.assign(2, None).unwrap(); // [2, 4) or [6, 8)
    p.release(1);
    p.release(2);
    assert!(p.holds(0) && !p.holds(1));
    let end0 = p.segments()[0].end;
    assert_eq!(p.claim(0, 0, end0), Claim::Granted(end0));
    assert_eq!(p.room(0, end0), Some(0));
    while p.absorb_next(0, 8 * MB) {
        check_invariants(&p);
    }
    assert_eq!(p.segments().len(), 1);
    assert_eq!(p.room(0, end0), Some(8 * MB - end0));
    assert_eq!(p.claim(0, end0, 8 * MB), Claim::Granted(8 * MB - end0));
    assert_eq!(p.commit(0, 8 * MB), Some(8 * MB));
    assert!(p.is_complete());
}

#[test]
fn a_segment_with_data_is_not_taken_over() {
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap();
    p.assign(1, None).unwrap(); // [4, 8)
    assert_eq!(p.claim(1, 4 * MB, 10), Claim::Granted(10));
    assert!(!p.absorb_next(0, 8 * MB), "connection 1 is receiving it");
    assert_eq!(p.claim(1, 4 * MB + 10, 10), Claim::Granted(10));
    assert!(
        !p.absorb_next(1, 8 * MB),
        "the last segment has nothing after it"
    );
    assert!(!p.absorb_next(7, 8 * MB), "no segment");
    check_invariants(&p);
}

/// #13: an answer reads on into the next segment only as far as it runs itself: a range
/// answer that ends before the next segment does leaves it to its own request.
#[test]
fn an_answer_reads_on_only_as_far_as_it_runs() {
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap(); // [0, 8)
    p.assign(1, None).unwrap(); // [4, 8)
    p.assign(2, None).unwrap(); // [2, 4): its request goes out
    let end0 = p.segments()[0].end;
    let next = p.segments()[1];
    let waiting = next.worker.expect("the next segment has a connection");
    assert_eq!(p.claim(0, 0, end0), Claim::Granted(end0));
    // An answer that stops short of the next segment's end: it stays the next one's.
    assert!(!p.absorb_next(0, next.end - 1));
    assert!(p.holds(waiting));
    // One that runs over it takes it, its connection's request not yet answered.
    assert!(p.absorb_next(0, next.end));
    check_invariants(&p);
    assert_eq!(p.room(0, end0), Some(next.end - end0));
    assert!(!p.holds(waiting), "its connection lost it");
    assert_eq!(p.claim(waiting, next.start, 10), Claim::Lost);
}

#[test]
fn room_shrinks_when_split() {
    let mut p = Planner::new(8 * MB, MB);
    p.assign(0, None).unwrap();
    assert_eq!(p.room(0, MB), Some(7 * MB));
    let a = p.assign(1, None).unwrap();
    assert_eq!(p.room(0, MB), Some(a.from - MB));
    assert_eq!(p.room(0, a.from + 5), Some(0));
    assert_eq!(p.room(9, 0), None);
}

#[test]
fn empty_file_is_complete() {
    let mut p = Planner::new(0, 1);
    assert!(p.is_complete());
    assert_eq!(p.assign(0, None), None);
}

// ---- paced splits (several servers) ----------------------------------------------------------

fn pace(speed: u64, setup_ms: u64) -> Option<Pace> {
    Some(Pace {
        speed,
        setup: std::time::Duration::from_millis(setup_ms),
    })
}

#[test]
fn a_fast_connection_takes_what_it_brings_while_the_slow_one_brings_the_rest() {
    let mut p = Planner::new(100 * MB, 16 * 1024);
    p.assign(0, None);
    p.set_speed(0, MB); // the main server: 1 MB/s
    // A mirror at 9 MB/s, its answers 0 ms away: it takes 9/10 of what is left.
    let a = p.assign_paced(1, None, pace(9 * MB, 0)).unwrap();
    let taken = a.to - a.from;
    assert!(
        (taken as f64 / (100 * MB) as f64 - 0.9).abs() < 0.001,
        "{taken}"
    );
    check_invariants(&p);
}

#[test]
fn a_paced_split_takes_from_the_segment_that_would_finish_last() {
    let mut p = Planner::new(100 * MB, 16 * 1024);
    p.assign(0, None);
    p.assign(1, None); // halves: 0..50 and 50..100 MB
    p.set_speed(0, 10 * MB); // 5 s left
    p.set_speed(1, MB); // 50 s left: the bottleneck
    let a = p.assign_paced(2, None, pace(MB, 0)).unwrap();
    assert!(a.from > 50 * MB, "from the slow one's segment: {a:?}");
    assert_eq!(a.to, 100 * MB);
}

#[test]
fn no_paced_split_when_the_holder_finishes_before_a_new_request_answers() {
    let mut p = Planner::new(MB, 1024);
    p.assign(0, None);
    p.set_speed(0, 4 * MB); // brings the whole MiB in 250 ms
    assert_eq!(p.assign_paced(1, None, pace(100 * MB, 300)), None);
    // A quicker answer makes it worth it.
    assert!(p.assign_paced(1, None, pace(100 * MB, 50)).is_some());
    check_invariants(&p);
}

#[test]
fn an_unmeasured_holder_counts_as_fast_as_the_newcomer() {
    let mut p = Planner::new(64 * MB, 4096);
    p.assign(0, None);
    let a = p.assign_paced(1, None, pace(2 * MB, 0)).unwrap();
    assert_eq!(a.from, 32 * MB, "an even split, aligned");
}

/// Time-stepped simulation: workers with fixed speeds fetch a file; paced splits finish no
/// later than halving (and far sooner when one server is much slower), every byte once.
fn simulate(speeds: &[u64], size: u64, paced: bool) -> f64 {
    let mut p = Planner::new(size, 16 * 1024);
    let mut pos: Vec<Option<u64>> = vec![None; speeds.len()];
    let mut after: Vec<Option<u64>> = vec![None; speeds.len()];
    let mut written = 0u64;
    let dt = 0.01;
    let mut t = 0.0;
    while !p.is_complete() && t < 10_000.0 {
        for (w, &speed) in speeds.iter().enumerate() {
            let w32 = w as u32;
            if pos[w].is_none() {
                let a = if paced {
                    p.assign_paced(w32, after[w].take(), pace(speed, 50))
                } else {
                    p.assign(w32, after[w].take())
                };
                pos[w] = a.map(|a| a.from);
            }
            let Some(at) = pos[w] else { continue };
            let want = ((speed as f64) * dt) as u64;
            match p.claim(w32, at, want.max(1)) {
                Claim::Granted(n) => {
                    written += n;
                    pos[w] = Some(at + n);
                    if let Some(end) = p.commit(w32, at + n) {
                        after[w] = Some(end);
                        pos[w] = None;
                    }
                }
                Claim::Lost => pos[w] = None,
            }
        }
        t += dt;
    }
    assert!(p.is_complete());
    assert_eq!(written, size, "every byte once");
    t
}

#[test]
fn paced_splits_finish_sooner_across_unequal_servers() {
    // The main server's 2 connections at 0.5 MB/s, a mirror's 4 at 5 MB/s.
    let speeds = [MB / 2, MB / 2, 5 * MB, 5 * MB, 5 * MB, 5 * MB];
    let halves = simulate(&speeds, 64 * MB, false);
    let paced = simulate(&speeds, 64 * MB, true);
    assert!(paced <= halves * 1.01, "paced {paced} s, halves {halves} s");
    // The ideal: 64 MB at 21 MB/s.
    let ideal = 64.0 / 21.0;
    assert!(paced < ideal * 1.25, "paced {paced} s, ideal {ideal} s");
    // Equal servers: no worse than halving.
    let equal = [2 * MB; 8];
    let h = simulate(&equal, 32 * MB, false);
    let q = simulate(&equal, 32 * MB, true);
    assert!(q <= h * 1.05, "paced {q} s, halves {h} s");
}

/// A connection that all but stopped keeps the least a request is worth, not the megabyte it
/// would hold the file up with.
#[test]
fn a_crawling_connection_keeps_little_of_its_part() {
    let mut p = Planner::new(MB, 64 * 1024);
    p.assign(0, None);
    p.set_speed(0, 16 * 1024); // 64 s for all of it
    let a = p.assign_paced(1, None, pace(2 * MB, 50)).unwrap();
    assert_eq!((a.from, a.to), (64 * 1024, MB));
    check_invariants(&p);
}

/// One server: connections of equal speed split no smaller parts than halving does (a request
/// costs the server one), a slow one is helped out of a part as small.
#[test]
fn one_server_gets_no_request_that_wins_nothing() {
    let split = |size: u64, holder: u64, floor: bool| {
        let mut p = Planner::new(size, 16 * 1024);
        p.assign(0, None);
        if floor {
            // What halving asks: 200 ms at 10 MB/s.
            p.set_split_floor(2 * MB);
            return p.assign(1, None).is_some();
        }
        p.set_speed(0, holder);
        p.set_least_gain(std::time::Duration::from_millis(100));
        p.assign_paced(1, None, pace(10 * MB, 200)).is_some()
    };
    for size in [MB, 3 * MB, 5 * MB, 20 * MB] {
        let halves = split(size, 0, true);
        assert_eq!(split(size, 10 * MB, false), halves, "{size} bytes left");
    }
    assert!(split(MB, MB / 2, false), "2 s more on the slow one");
}

/// Eight connections to one server, one of them slow: shared by speed, the file ends close to
/// when all of them together could bring it.
#[test]
fn one_slow_connection_doesnt_hold_the_file_up() {
    let mut speeds = [2 * MB; 8];
    speeds[3] = MB / 32;
    let halves = simulate(&speeds, 64 * MB, false);
    let paced = simulate(&speeds, 64 * MB, true);
    let ideal = 64.0 / (14.0 + 1.0 / 32.0);
    assert!(paced < halves, "paced {paced} s, halves {halves} s");
    assert!(paced < ideal * 1.1, "paced {paced} s, ideal {ideal} s");
}

// ---- randomized simulation -------------------------------------------------------------------

#[derive(Clone, Debug)]
enum Op {
    Assign(u32),
    /// A paced assignment (`assign_paced`): speed, setup ms.
    Paced(u32, u64, u64),
    Speed(u32, u64),
    Claim(u32, u64),
    Commit(u32),
    Release(u32),
    /// What is left shared out: into how many, the first one's start, the least of a share.
    Share(usize, u64, u64),
    /// A worker whose server holds only `[from, from + len)` (`assign_within`), paced.
    Within(u32, u64, u64, u64),
    /// A worker on a whole-file server while another holds `[a, a + n)` and fetches
    /// `[c, c + m)` (`assign_avoiding`).
    Avoiding(u32, u64, u64, u64, u64),
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        (0..8u32).prop_map(Op::Assign),
        (0..8u32, 1..100_000u64, 0..500u64).prop_map(|(w, v, t)| Op::Paced(w, v, t)),
        (0..8u32, 0..100_000u64).prop_map(|(w, v)| Op::Speed(w, v)),
        (0..8u32, 1..5000u64).prop_map(|(w, n)| Op::Claim(w, n)),
        (0..8u32).prop_map(Op::Commit),
        (0..8u32).prop_map(Op::Release),
        (1..10usize, 0..5000u64, 1..6000u64).prop_map(|(n, h, l)| Op::Share(n, h, l)),
        (0..8u32, 0..60_000u64, 1..30_000u64, 0..100_000u64)
            .prop_map(|(w, a, n, v)| Op::Within(w, a, n, v)),
        (
            0..8u32,
            0..60_000u64,
            1..30_000u64,
            0..60_000u64,
            1..30_000u64
        )
            .prop_map(|(w, a, n, c, m)| Op::Avoiding(w, a, n, c, m)),
    ]
}

#[derive(Default, Clone)]
struct Sim {
    pos: Option<u64>,
    pending: Option<(u64, u64)>,
    after: Option<u64>,
    /// What its server holds, when only that (`Op::Within`).
    bound: Option<(u64, u64)>,
}

struct World {
    p: Planner,
    written: Vec<bool>,
    w: Vec<Sim>,
}

impl World {
    fn write(&mut self, from: u64, n: u64) {
        for b in from..from + n {
            assert!(!self.written[b as usize], "byte {b} written twice");
            self.written[b as usize] = true;
        }
    }

    fn commit(&mut self, w: u32) {
        let s = &mut self.w[w as usize];
        if let Some((pos, n)) = s.pending.take() {
            s.pos = Some(pos + n);
            if let Some(end) = self.p.commit(w, pos + n) {
                s.after = Some(end);
                s.pos = None;
            }
        }
    }

    fn apply(&mut self, op: &Op) {
        match *op {
            Op::Assign(w) => {
                self.commit(w);
                let after = self.w[w as usize].after.take();
                self.w[w as usize].bound = None;
                self.w[w as usize].pos = self.p.assign(w, after).map(|a| a.from);
            }
            Op::Within(w, a, n, speed) => {
                self.commit(w);
                let after = self.w[w as usize].after.take();
                let size = self.p.size();
                let have = (a.min(size), (a + n).min(size));
                let got = self
                    .p
                    .assign_within(w, after, pace(speed.max(1), 20), &[have]);
                if let Some(g) = got {
                    assert!(have.0 <= g.from && g.to <= have.1, "{g:?} outside {have:?}");
                }
                self.w[w as usize].bound = got.map(|_| have);
                self.w[w as usize].pos = got.map(|g| g.from);
            }
            Op::Avoiding(w, a, n, c, m) => {
                self.commit(w);
                let after = self.w[w as usize].after.take();
                let size = self.p.size();
                let theirs = (a.min(size), (a + n).min(size));
                let coming = (c.min(size), (c + m).min(size));
                let theirs: Vec<_> = Some(theirs).filter(|(x, y)| y > x).into_iter().collect();
                let coming: Vec<_> = Some(coming).filter(|(x, y)| y > x).into_iter().collect();
                let got = self.p.assign_avoiding(w, after, None, &theirs, &coming);
                if let (Some(g), Some(&(x, y))) = (got, theirs.first())
                    && g.to - g.from >= 2 * self.p.min_split
                {
                    assert!(
                        g.to <= x || g.from >= y || g.from < x,
                        "{g:?} inside theirs {x}..{y}"
                    );
                }
                self.w[w as usize].bound = None;
                self.w[w as usize].pos = got.map(|g| g.from);
            }
            Op::Paced(w, speed, setup) => {
                self.commit(w);
                let after = self.w[w as usize].after.take();
                self.w[w as usize].pos = self
                    .p
                    .assign_paced(w, after, pace(speed, setup))
                    .map(|a| a.from);
                self.w[w as usize].bound = None;
            }
            Op::Speed(w, speed) => self.p.set_speed(w, speed),
            Op::Claim(w, n) => {
                let s = self.w[w as usize].clone();
                if let (Some(pos), None) = (s.pos, s.pending) {
                    match self.p.claim(w, pos, n) {
                        Claim::Granted(k) => {
                            if let Some((a, b)) = s.bound {
                                assert!(a <= pos && pos + k <= b, "{pos}+{k} outside {a}..{b}");
                            }
                            self.write(pos, k);
                            self.w[w as usize].pending = Some((pos, k));
                        }
                        Claim::Lost => self.w[w as usize].pos = None,
                    }
                }
            }
            Op::Commit(w) => self.commit(w),
            Op::Share(n, head, least) => self.p.share(n, head, least),
            Op::Release(w) => {
                // A failed write: the claimed bytes never reached disk.
                if let Some((pos, n)) = self.w[w as usize].pending.take() {
                    for b in pos..pos + n {
                        self.written[b as usize] = false;
                    }
                }
                self.p.release(w);
                self.w[w as usize] = Sim::default();
            }
        }
        check_invariants(&self.p);
    }

    fn finish(&mut self) {
        for _ in 0..100_000 {
            if self.p.is_complete() {
                break;
            }
            for w in 0..8u32 {
                self.commit(w);
                if self.w[w as usize].pos.is_none() {
                    self.apply(&Op::Assign(w));
                }
                self.apply(&Op::Claim(w, 4096));
                self.commit(w);
            }
        }
        assert!(self.p.is_complete(), "stuck: {:?}", self.p.segments());
        assert!(self.written.iter().all(|b| *b), "every byte written");
        assert_eq!(self.p.downloaded(), self.p.size());
    }
}

proptest! {
    #[test]
    fn random_workers_write_every_byte_exactly_once(
        size in 1..60_000u64,
        min_split in 1..3000u64,
        ops in prop::collection::vec(op(), 0..300),
        resume_at in prop::option::of(0..300usize),
    ) {
        let mut world = World {
            p: Planner::new(size, min_split),
            written: vec![false; size as usize],
            w: vec![Sim::default(); 8],
        };
        for (i, op) in ops.iter().enumerate() {
            if resume_at == Some(i) {
                // Simulated restart: uncommitted claims are lost.
                for w in 0..8 {
                    if let Some((pos, n)) = world.w[w].pending.take() {
                        for b in pos..pos + n {
                            world.written[b as usize] = false;
                        }
                    }
                }
                world.p = Planner::resume(size, min_split, &world.p.save()).unwrap();
                world.w = vec![Sim::default(); 8];
            }
            world.apply(op);
        }
        world.finish();
    }
}

#[test]
fn a_server_holding_parts_gets_work_only_inside_them() {
    // Nothing assigned yet: the unassigned file is cut round what the server holds.
    let mut p = Planner::new(100 * MB, 64 * 1024);
    let a = p
        .assign_within(0, None, None, &[(10 * MB, 20 * MB)])
        .unwrap();
    assert_eq!((a.from, a.to), (10 * MB, 20 * MB));
    check_invariants(&p);
    assert_eq!(p.segments().len(), 3, "before, the server's part, after");
    // A main connection takes the first open part; the server's part stays its own.
    let m = p.assign(1, None).unwrap();
    assert_eq!((m.from, m.to), (0, 10 * MB));
    // A second connection to it splits the first's part, as connections do.
    let b = p
        .assign_within(2, None, None, &[(10 * MB, 20 * MB)])
        .unwrap();
    assert!(b.from > 10 * MB && b.to == 20 * MB, "{b:?}");
    // It holds nothing: nothing.
    assert_eq!(p.assign_within(2, None, None, &[]), None);
    check_invariants(&p);
}

#[test]
fn a_server_holding_parts_takes_them_from_a_slower_connection() {
    let mut p = Planner::new(100 * MB, 64 * 1024);
    p.assign(0, None).unwrap();
    assert_eq!(p.claim(0, 0, MB), Claim::Granted(MB));
    p.commit(0, MB);
    p.set_speed(0, MB); // the internet: 1 MB/s
    // A peer at 100 MB/s, answering in 10 ms, holding the first 30 MB.
    let a = p
        .assign_within(1, None, pace(100 * MB, 10), &[(0, 30 * MB)])
        .unwrap();
    assert!(a.from > MB && a.from < MB + 64 * 1024 + 4096, "{a:?}");
    assert_eq!(a.to, 30 * MB);
    assert_eq!(a.from % 4096, 0, "a page boundary");
    // The internet connection stops where the peer begins; past the peer's part, a part of
    // its own waits.
    assert_eq!(p.room(0, MB), Some(a.from - MB));
    let rest = p.segments().last().unwrap();
    assert_eq!(
        (rest.start, rest.end, rest.worker),
        (30 * MB, 100 * MB, None)
    );
    check_invariants(&p);
}

#[test]
fn a_part_too_small_to_ask_for_is_left_unless_it_ends_the_segment() {
    let mut p = Planner::new(MB, 64 * 1024);
    // 4 KiB inside a 1 MB unassigned file: not worth a request.
    assert_eq!(p.assign_within(0, None, None, &[(4096, 8192)]), None);
    // The whole open part (a tail) is taken however small.
    let mut q = Planner::new(8192, 64 * 1024);
    let a = q.assign_within(0, None, None, &[(0, 8192)]).unwrap();
    assert_eq!((a.from, a.to), (0, 8192));
}

#[test]
fn a_whole_file_server_leaves_a_peer_what_it_has_and_fetches() {
    // The peer has the first 10 MB and is fetching the rest: the internet takes the far half.
    let mut p = Planner::new(100 * MB, 64 * 1024);
    let a = p
        .assign_avoiding(0, None, None, &[(0, 10 * MB)], &[(10 * MB, 100 * MB)])
        .unwrap();
    assert_eq!(
        (a.from, a.to),
        (55 * MB, 100 * MB),
        "half of what it hasn't got, the far one"
    );
    // The peer's connection takes what it has; the rest waits for it.
    let b = p.assign_within(1, None, None, &[(0, 10 * MB)]).unwrap();
    assert_eq!((b.from, b.to), (0, 10 * MB));
    check_invariants(&p);
    // Room outside what the peer has or fetches: taken first.
    let mut q = Planner::new(100 * MB, 64 * 1024);
    let c = q
        .assign_avoiding(0, None, None, &[(0, 10 * MB)], &[(10 * MB, 50 * MB)])
        .unwrap();
    assert_eq!((c.from, c.to), (50 * MB, 100 * MB));
    // No peer: as ever.
    let mut r = Planner::new(100 * MB, 64 * 1024);
    assert_eq!(
        r.assign_avoiding(0, None, None, &[], &[]).map(|a| a.from),
        Some(0)
    );
}

/// Found by the property test: a part too small to halve, past what the peer has, is taken from
/// where the peer's bytes end, not from its start (the peer's bytes come over the LAN).
#[test]
fn a_small_part_left_starts_after_what_the_peer_has() {
    let saved = [
        SavedSegment {
            start: 0,
            cursor: 27756,
            end: 27756,
        },
        SavedSegment {
            start: 27756,
            cursor: 27756,
            end: 34228,
        },
        SavedSegment {
            start: 34228,
            cursor: 34500,
            end: 34500,
        },
    ];
    let mut p = Planner::resume(34500, 861, &saved).unwrap();
    let a = p
        .assign_avoiding(0, None, None, &[(3112, 32507)], &[(32507, 34500)])
        .unwrap();
    assert_eq!((a.from, a.to), (32507, 34228));
    check_invariants(&p);
}

//! What a program's calls are on a connection: one step, one task or none, and a thread that may
//! block.

use futures_channel::oneshot;
use tokio::task::yield_now;

use super::{
  grove::{Grove, Path, do_a_job, drop_the_jobs, program},
  post, post_with,
};
use crate::memory::Pool;

/// A connection to a grove, and the answer to `query` when everything that can has run. No clock
/// has moved.
async fn asked(grove: &Grove, query: &str) -> Path {
  let mut path = Path::new(&program(grove), &Pool::new(u64::MAX));
  path.pipe().send(&post(query));
  path.settle().await;
  path
}

fn body(path: &Path) -> String {
  let text = path.pipe().text();
  let (_, body) = text.split_once("\r\n\r\n").expect("it was answered");
  body.to_owned()
}

/// The answers of a call go in as one step, so the level below has all of its parents. Taken a pass
/// full at a time, that level would come in eight calls.
#[tokio::test(start_paused = true)]
async fn a_thousand_answers_are_one_level() {
  let grove = Grove::default();
  let query = "{ trees(from: 0, count: 1000) { below(count: 1) { late } } }";
  let path = asked(&grove, query).await;
  let calls = grove.book().calls.clone();
  assert_eq!(calls, [("trees", 1), ("below", 1_000), ("late", 1_000)]);
  assert_eq!(body(&path).matches("late").count(), 1_000);
  assert_eq!(grove.book().lives, 0);
}

/// What is read off its parent is asked of nobody. So a thousand such fields are in the response
/// behind the step that gave their parents, where a pass asks for 128 of any other and comes back.
#[tokio::test(start_paused = true)]
async fn what_is_read_costs_no_call() {
  let polls = async |field: &str| {
    let mut path = Path::new(&program(&Grove::default()), &Pool::new(u64::MAX));
    let query = format!("{{ trees(from: 0, count: 1000) {{ {field} }} }}");
    path.pipe().send(&post(&query));
    let mut polls = 0;
    while path.pipe().text().is_empty() {
      polls += usize::from(path.poll());
      yield_now().await;
    }
    assert_eq!(body(&path).matches(field).count(), 1_000);
    polls
  };
  let (read, asked) = (polls("id").await, polls("view").await);
  assert!(read + 1_000 / 128 <= asked, "{read} polls, and {asked}");
}

/// A pass takes 128 answers. If the last of them ends a round and begins another, the host hears of
/// the end before it is asked for more. Otherwise it would take the first 128 fields of the new
/// round for all of them, and make two calls.
#[tokio::test(start_paused = true)]
async fn a_round_that_ends_with_the_last_answer_of_a_pass() {
  let grove = Grove::default();
  let other = asked(&grove, "{ quick }").await;
  let (opens, gate) = oneshot::channel();
  grove.book().gate = Some(gate);
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  let query = "{ pair { first(count: 300) { late } rest(count: 300) { late } } }";
  path.pipe().send(&post(query));
  // The poll behind the one that sends both calls takes the answer of `first`. It stops with 128
  // of the trees below the first one asked for `late`, and more to come.
  for _ in 0..100 {
    if grove.book().calls.iter().any(|(call, _)| *call == "first") {
      break;
    }
    yield_now().await;
    path.poll();
  }
  path.poll();
  // `rest` answers: an error, by which the first one and all below it are given up, and 300 trees
  // for the second.
  opens.send(()).unwrap();
  yield_now().await;
  (0..127).for_each(|_| path.revoke(other.ticket()));
  path.settle().await;
  let mut calls = grove.book().calls.clone();
  calls.retain(|(call, _)| *call == "late");
  assert_eq!(calls, [("late", 300)]);
}

/// Nothing else happens on the connection, and no time passes: the answer wakes it by itself.
#[tokio::test(start_paused = true)]
async fn a_call_that_is_ready_at_once_needs_nobody() {
  let grove = Grove::default();
  let query = "{ trees(from: 1, count: 2) { ready } }";
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  path.pipe().send(&post(query));
  // The answer to who is asking comes by a task. Behind that there is none.
  path.settle().await;
  assert_eq!(
    body(&path),
    r#"{"data":{"trees":[{"ready":1},{"ready":2}]}}"#
  );
}

#[tokio::test(start_paused = true)]
async fn a_panic_at_the_first_poll_is_of_its_call() {
  let grove = Grove::default();
  let path = asked(&grove, "{ trees(from: 1, count: 2) { boom ready } }").await;
  let body = body(&path);
  assert!(
    body.ends_with(r#""data":{"trees":[{"boom":null,"ready":1},{"boom":null,"ready":2}]}}"#),
    "{body}"
  );
  assert_eq!(body.matches("internal error").count(), 2, "{body}");
  assert!(!body.contains("secret"), "{body}");
  assert_eq!(grove.book().lives, 0);
}

/// Nobody will ever do it. Whoever waits is told so, as for one that panicked.
#[tokio::test(start_paused = true)]
async fn a_call_that_the_runtime_drops_has_no_answer() {
  let grove = Grove::default();
  let query = "{ trees(from: 1, count: 2) { blocks ready } }";
  let mut path = asked(&grove, query).await;
  assert_eq!(path.pipe().text(), "");
  drop_the_jobs();
  path.settle().await;
  let body = body(&path);
  assert_eq!(body.matches("internal error").count(), 1, "{body}");
  assert_eq!(grove.book().lives, 0);
}

/// Its client goes while its next event waits for a thread. The task that waits for that event has not
/// heard of it when a thread is free, and yet nobody asks the source any more.
#[tokio::test(start_paused = true)]
async fn an_event_that_nobody_wants_is_not_begun() {
  let grove = Grove::default();
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  path
    .pipe()
    .send(&streams("subscription { counts(count: 9) }"));
  path.settle().await;
  for _ in ["it opens", "an event"] {
    assert!(do_a_job(|_| 0));
    path.settle().await;
  }
  assert_eq!(events(&path), [r#"{"data":{"counts":0}}"#]);
  assert_eq!(grove.book().calls, [("counts", 1)]);
  path.pipe().reset();
  // Nothing else of the runtime runs from here on.
  while path.poll() {}
  assert!(path.is_over());
  assert!(do_a_job(|_| 0), "a thread is free");
  assert_eq!(grove.book().calls, [("counts", 1)]);
}

/// The other call has answered, and its fields are asked for, while the thread is held.
#[tokio::test(start_paused = true)]
async fn a_call_that_blocks_holds_up_itself_alone() {
  let grove = Grove::default();
  let query = "{ trees(from: 1, count: 2) { blocks below(count: 1) { ready } } }";
  let mut path = asked(&grove, query).await;
  assert_eq!(path.pipe().text(), "");
  assert_eq!(
    grove.book().calls,
    [("trees", 1), ("below", 2), ("ready", 2)]
  );
  assert!(do_a_job(|_| 0));
  path.settle().await;
  assert_eq!(
    body(&path),
    r#"{"data":{"trees":[{"blocks":2,"below":[{"ready":3}]},{"blocks":3,"below":[{"ready":6}]}]}}"#
  );
}

/// A client that goes takes its calls along. The thread that blocks goes on, and nobody hears it.
#[tokio::test(start_paused = true)]
async fn calls_end_with_their_operation() {
  let grove = Grove::default();
  // The dice say that `late` waits.
  grove.book().dice = 5;
  let mut path = asked(
    &grove,
    "{ one(id: 1) { late } trees(from: 1, count: 1) { blocks } }",
  )
  .await;
  while !grove.book().calls.contains(&("blocks", 1)) {
    assert!(
      path.poll() || do_a_job(|_| 0) || {
        tokio::time::sleep(core::time::Duration::from_millis(1)).await;
        true
      }
    );
  }
  path.pipe().reset();
  path.settle().await;
  while do_a_job(|_| 0) {}
  path.settle().await;
  assert!(path.is_over());
  assert_eq!(grove.book().lives, 0);
}

fn streams(query: &str) -> String {
  post_with(query, "Accept: text/event-stream\r\n")
}

/// The events of a stream of events, without its framing.
fn events(path: &Path) -> Vec<String> {
  let text = path.pipe().text();
  let lines = text.lines().filter_map(|line| line.strip_prefix("data: "));
  lines.map(str::to_owned).collect()
}

#[tokio::test(start_paused = true)]
async fn a_subscription_gives_its_events() {
  let grove = Grove::default();
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  let query = "subscription { grows(from: 1, count: 3) { late odd } }";
  path.pipe().send(&streams(query));
  path.settle().await;
  let events = events(&path);
  assert_eq!(events.len(), 3, "{events:?}");
  assert_eq!(events[0], r#"{"data":{"grows":{"late":10,"odd":1}}}"#);
  assert!(events[1].contains(r#""code":"EVEN""#), "{}", events[1]);
  assert_eq!(events[2], r#"{"data":{"grows":null}}"#);
  assert_eq!(grove.book().lives, 0);
}

/// Each event is one job, and the next one waits for the last response.
#[tokio::test(start_paused = true)]
async fn the_events_of_a_source_that_blocks() {
  let grove = Grove::default();
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  path
    .pipe()
    .send(&streams("subscription { counts(count: 2) }"));
  let mut jobs = 0;
  path.settle().await;
  while do_a_job(|count| {
    assert_eq!(count, 1);
    0
  }) {
    jobs += 1;
    path.settle().await;
  }
  // One opens it, and one finds its end.
  assert_eq!(jobs, 4);
  assert_eq!(
    events(&path),
    [r#"{"data":{"counts":0}}"#, r#"{"data":{"counts":1}}"#]
  );
}

#[tokio::test(start_paused = true)]
async fn a_source_that_fails_ends_its_stream() {
  // One that does not open says why. The stream of one that had opened ends, and no more.
  let barren = r#"{"errors":[{"message":"nothing grows here","extensions":{"code":"BARREN"}}]}"#;
  for (from, expected) in [(13, barren), (65, r#"{"data":{"grows":{"id":65}}}"#)] {
    let grove = Grove::default();
    let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
    let query = format!("subscription {{ grows(from: {from}, count: 9) {{ id }} }}");
    path.pipe().send(&streams(&query));
    path.settle().await;
    let text = path.pipe().text();
    assert_eq!(events(&path), [expected], "{text}");
    assert!(text.ends_with("\r\n0\r\n\r\n"), "{text}");
    assert_eq!(grove.book().lives, 0);
  }
}

#[tokio::test(start_paused = true)]
async fn the_cause_of_a_failure_stays_here() {
  let grove = Grove::default();
  let path = asked(&grove, "{ one(id: 13) { id } }").await;
  assert!(!path.pipe().text().contains("secret"));
  assert_eq!(grove.book().reports, ["Query.one: a secret"]);
}

/// The second request has more fields than one pass resolves. The pass that ends it hears nothing new
/// and asks who sends the third one, behind everything that it asks for. The answer is there at
/// once. The client reads nothing, so nothing else makes another pass.
#[tokio::test(start_paused = true)]
async fn a_question_that_is_answered_at_once_needs_nobody() {
  let grove = Grove::default();
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  let many: String = (0..200).map(|at| format!("f{at}: quick ")).collect();
  path.pipe().room = 0;
  path.pipe().send(&post("{ quick }"));
  path.pipe().send(&post(&format!("{{ {many} }}")));
  path.pipe().send(&post("{ one(id: 1) { id } }"));
  path.settle().await;
  assert_eq!(grove.book().calls, [("one", 1)]);
  assert_eq!(path.pipe().text(), "");
}

/// Without memory a part of a request is told so, and a program is asked nothing. One that comes
/// whole needs none.
#[tokio::test(start_paused = true)]
async fn a_request_without_memory() {
  let grove = Grove::default();
  let pool = Pool::new(16_384);
  let mut other = pool.charge();
  other.set(1);
  let whole = post("{ quick }");
  let (some, rest) = whole.split_at(50);
  let mut path = Path::new(&program(&grove), &pool);
  path.pipe().send(&whole);
  path.settle().await;
  assert_eq!(body(&path), r#"{"data":{"quick":1}}"#);
  let mut path = Path::new(&program(&grove), &pool);
  path.pipe().send(some);
  path.settle().await;
  let text = path.pipe().text();
  assert!(text.starts_with("HTTP/1.1 503 "), "{text}");
  assert_eq!(pool.used(), 1);

  other.set(0);
  let mut path = Path::new(&program(&grove), &pool);
  path.pipe().send(some);
  path.settle().await;
  assert!(pool.used() > 0, "it keeps what it has");
  path.pipe().send(rest);
  path.settle().await;
  assert_eq!(body(&path), r#"{"data":{"quick":1}}"#);
  assert_eq!(
    pool.used(),
    0,
    "it waits for its next request, and has nothing"
  );
}

/// The one that opens the source has a view of its own, and each event begins another.
#[tokio::test(start_paused = true)]
async fn each_event_reads_in_a_view_of_its_own() {
  let grove = Grove::default();
  let mut path = Path::new(&program(&grove), &Pool::new(u64::MAX));
  let query = "subscription { grows(from: 1, count: 2) { view late more: view } }";
  path.pipe().send(&streams(query));
  path.settle().await;
  assert_eq!(
    events(&path),
    [
      r#"{"data":{"grows":{"view":2,"late":10,"more":2}}}"#,
      r#"{"data":{"grows":{"view":3,"late":20,"more":3}}}"#,
    ]
  );
}

/// The error of a field beside it leaves a call without a parent that waits. It ends there and then,
/// though its operation runs on.
#[tokio::test(start_paused = true)]
async fn a_call_ends_with_its_last_parent() {
  let grove = Grove::default();
  grove.book().holds = true;
  let (opens, gate) = oneshot::channel();
  grove.book().gate = Some(gate);
  let query = "{ one(id: 1) { late must } trees(from: 1, count: 1) { rest(count: 1) { id } } }";
  let mut path = asked(&grove, query).await;
  assert_eq!(grove.book().lives, 2, "`late` and `rest` are out");
  assert!(do_a_job(|_| 0));
  assert_eq!(grove.book().calls.last(), Some(&("must", 1)));
  path.settle().await;
  assert_eq!(grove.book().lives, 1, "`rest` alone");
  assert_eq!(path.pipe().text(), "", "the operation runs");
  opens.send(()).unwrap();
  path.settle().await;
  let body = body(&path);
  assert!(
    body.ends_with(r#""data":{"one":null,"trees":[{"rest":[{"id":1}]}]}}"#),
    "{body}"
  );
}

/// A client that does not read its result takes room from all that has not begun.
#[tokio::test(start_paused = true)]
async fn a_result_that_waits_is_counted() {
  let grove = Grove::default();
  let pool = Pool::new(3 * 16_384);
  let program = program(&grove);
  let mut slow = Path::new(&program, &pool);
  slow.pipe().room = 0;
  slow
    .pipe()
    .send(&post("{ trees(from: 0, count: 5000) { id } }"));
  slow.settle().await;
  assert!(pool.used() > 5_000 * 7, "{}", pool.used());
  let hello = |path: &mut Path| path.pipe().send(&post("{ quick }")[..50]);
  let mut other = Path::new(&program, &pool);
  hello(&mut other);
  other.settle().await;
  assert!(other.pipe().text().starts_with("HTTP/1.1 503 "));

  slow.pipe().room = usize::MAX;
  slow.pipe().wake();
  slow.settle().await;
  assert_eq!(pool.used(), 0);
  let mut other = Path::new(&program, &pool);
  hello(&mut other);
  other.settle().await;
  assert_eq!(other.pipe().text(), "");
}

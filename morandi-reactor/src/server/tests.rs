use std::io;

use super::{After, after};

#[test]
fn after_an_error() {
  let own = [
    io::ErrorKind::ConnectionAborted,
    io::ErrorKind::ConnectionReset,
    io::ErrorKind::Interrupted,
  ];
  for kind in own {
    assert_eq!(after(&kind.into()), After::Again, "{kind:?}");
  }
  let others = [
    io::ErrorKind::OutOfMemory,
    io::ErrorKind::PermissionDenied,
    io::ErrorKind::InvalidInput,
    io::ErrorKind::Other,
  ];
  for kind in others {
    assert_eq!(after(&kind.into()), After::Wait, "{kind:?}");
  }
  assert_eq!(after(&io::Error::from_raw_os_error(24)), After::Wait);
}

#[cfg(feature = "tokio")]
#[tokio::test]
async fn nodelay_is_set() {
  use agnostic_net::{TcpStream as _, tokio::TcpListener};

  use super::Accepts;

  let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
  let address = listener.local_addr().unwrap();
  let listener = TcpListener::from(listener);
  let _client = tokio::net::TcpStream::connect(address).await.unwrap();
  let (socket, _) = Accepts::accept(&listener).await.unwrap();
  let stream = Accepts::prepare(&listener, socket).unwrap();
  assert!(stream.nodelay().unwrap());
}

#[cfg(all(unix, feature = "tokio"))]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn spool_unlink_failure_holds_quota_and_retries_on_shutdown() {
  use core::{num::NonZeroU64, time::Duration};
  use std::{
    fs,
    os::unix::fs::PermissionsExt as _,
    sync::{Arc, Mutex},
  };

  use bytes_1::Bytes;
  use futures_channel::oneshot;
  use futures_util::future::ready;
  use graphql_http_proto::RequestContext;
  use morandi_proto::{
    FieldRequest, Owned, SourceField,
    session::{FieldCx, SourceCx},
  };
  use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::{TcpListener, TcpStream},
    time::{sleep, timeout},
  };

  use crate::{
    Answer, AsyncHandler, AuthRequest, Authorized, BoxFuture, Denial, Options, Server,
    SourceAnswer, Uploads, shutdown,
    tests::{
      forms::Place,
      schema::{Member, TestApp, TestSpace, TestValue, schemas},
    },
  };

  struct GateHandler {
    gates: Arc<Mutex<Vec<oneshot::Receiver<()>>>>,
  }

  impl AsyncHandler<TestApp> for GateHandler {
    fn begin(&self, _: &RequestContext<TestApp>, uploads: &Uploads) -> (TestSpace, TestValue) {
      (
        TestSpace {
          uploads: uploads.clone(),
        },
        TestValue::Null,
      )
    }

    fn field(
      &self,
      _: &mut FieldCx<'_, Bytes, TestSpace, RequestContext<TestApp>>,
      _: &FieldRequest<'_, 'static, Bytes, TestValue, Owned<Bytes>>,
    ) -> Answer<TestValue> {
      let gate = self.gates.lock().unwrap().remove(0);
      Answer::Later(Box::pin(async move {
        let _ = gate.await;
        Ok(TestValue::Text("ok".to_owned()))
      }))
    }

    fn source(
      &self,
      _: &mut SourceCx<'_, Bytes, TestSpace, RequestContext<TestApp>>,
      _: &SourceField<'_, 'static, Bytes, TestValue, Owned<Bytes>>,
    ) -> SourceAnswer<TestValue> {
      SourceAnswer::Now(Err(crate::FieldError::new("unused")))
    }

    fn authenticate(
      &self,
      _: AuthRequest,
    ) -> BoxFuture<'static, Result<Authorized<Member>, Denial>> {
      Box::pin(ready(Ok(Authorized::new(Member::named("shared")))))
    }
  }

  fn multipart_upload(payload: &[u8]) -> Vec<u8> {
    let ops = r#"{"query":"mutation ($f: Upload!) { upload(file: $f) }","variables":{"f":null}}"#;
    let map = r#"{"0":["variables.f"]}"#;
    let mut body = Vec::new();
    body.extend_from_slice(
      format!(
        "--b\r\nContent-Disposition: form-data; name=\"operations\"\r\n\r\n{ops}\r\n\
         --b\r\nContent-Disposition: form-data; name=\"map\"\r\n\r\n{map}\r\n\
         --b\r\nContent-Disposition: form-data; name=\"0\"; filename=\"a.bin\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
      )
      .as_bytes(),
    );
    body.extend_from_slice(payload);
    body.extend_from_slice(b"\r\n--b--\r\n");
    let head = format!(
      "POST /graphql HTTP/1.1\r\nHost: x\r\n\
       Content-Type: multipart/form-data; boundary=b\r\n\
       GraphQL-Require-Preflight: 1\r\n\
       Content-Length: {}\r\nConnection: close\r\n\r\n",
      body.len()
    );
    let mut req = head.into_bytes();
    req.extend_from_slice(&body);
    req
  }

  let quota: u64 = 4_096;
  let file_bytes: usize = 3_072;
  let upload_req = multipart_upload(&vec![b'A'; file_bytes]);

  // Case 1: unlink fails while dir is 0o500 -> quota stays held; after restoring 0o700, disk stays
  // within quota and shutdown cleans up the remaining file and directory cleanly.
  {
    let place = Place::new();
    let (g1_tx, g1_rx) = oneshot::channel();
    let (g2_tx, g2_rx) = oneshot::channel();
    let machine = graphql_http_proto::Options::new()
      .with_upload_total_max(quota)
      .with_upload_wait_spool(Duration::from_millis(20));
    let options = Options::new()
      .with_machine(machine)
      .with_spool_total(NonZeroU64::new(quota).unwrap())
      .with_spool_share(NonZeroU64::new(quota).unwrap())
      .with_spool_dir(place.path().to_owned())
      .resolve()
      .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = Server::new(
      options,
      schemas(),
      GateHandler {
        gates: Arc::new(Mutex::new(vec![g1_rx, g2_rx])),
      },
    );
    let (trigger, shutdown_rx) = shutdown();
    let serves = tokio::spawn(server.serve(
      agnostic_net::tokio::TcpListener::from(listener),
      shutdown_rx,
    ));

    let spool_dir = timeout(Duration::from_secs(5), async {
      loop {
        if let Some(dir) = place.directories().into_iter().next() {
          return dir;
        }
        sleep(Duration::from_millis(5)).await;
      }
    })
    .await
    .expect("spool dir created");

    let mut c1 = TcpStream::connect(addr).await.unwrap();
    c1.write_all(&upload_req).await.unwrap();
    let file1 = timeout(Duration::from_secs(5), async {
      loop {
        if let Some(f) = place.files().into_iter().next()
          && fs::metadata(&f).map_or(0, |m| m.len()) == file_bytes as u64
        {
          return f;
        }
        sleep(Duration::from_millis(10)).await;
      }
    })
    .await
    .expect("file1 spooled");

    fs::set_permissions(&spool_dir, fs::Permissions::from_mode(0o500)).unwrap();
    let _ = g1_tx.send(());
    let mut r1 = Vec::new();
    timeout(Duration::from_secs(5), c1.read_to_end(&mut r1))
      .await
      .unwrap()
      .unwrap();
    drop(c1);
    sleep(Duration::from_millis(150)).await;

    let still_there = file1.exists();
    fs::set_permissions(&spool_dir, fs::Permissions::from_mode(0o700)).unwrap();
    if !still_there {
      trigger.trigger(Duration::ZERO);
      let _ = serves.await;
      return;
    }

    let mut c2 = TcpStream::connect(addr).await.unwrap();
    c2.write_all(&upload_req).await.unwrap();
    sleep(Duration::from_millis(150)).await;
    let total_disk_bytes: u64 = place
      .files()
      .iter()
      .map(|f| fs::metadata(f).map_or(0, |m| m.len()))
      .sum();
    assert!(
      total_disk_bytes <= quota,
      "disk usage {total_disk_bytes} exceeded quota {quota}"
    );
    let _ = g2_tx.send(());
    let mut r2 = Vec::new();
    let _ = timeout(Duration::from_secs(5), c2.read_to_end(&mut r2)).await;
    drop(c2);

    trigger.trigger(Duration::ZERO);
    let outcome = timeout(Duration::from_secs(5), serves)
      .await
      .unwrap()
      .unwrap();
    assert!(outcome.is_ok(), "{outcome:?}");
    assert!(!spool_dir.exists());
  }

  // Case 2: unlink still fails at shutdown -> `Server::serve` returns an `io::Error`.
  {
    let place = Place::new();
    let (g1_tx, g1_rx) = oneshot::channel();
    let machine = graphql_http_proto::Options::new()
      .with_upload_total_max(quota)
      .with_upload_wait_spool(Duration::from_millis(20));
    let options = Options::new()
      .with_machine(machine)
      .with_spool_total(NonZeroU64::new(quota).unwrap())
      .with_spool_share(NonZeroU64::new(quota).unwrap())
      .with_spool_dir(place.path().to_owned())
      .resolve()
      .unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = Server::new(
      options,
      schemas(),
      GateHandler {
        gates: Arc::new(Mutex::new(vec![g1_rx])),
      },
    );
    let (trigger, shutdown_rx) = shutdown();
    let serves = tokio::spawn(server.serve(
      agnostic_net::tokio::TcpListener::from(listener),
      shutdown_rx,
    ));

    let spool_dir = timeout(Duration::from_secs(5), async {
      loop {
        if let Some(dir) = place.directories().into_iter().next() {
          return dir;
        }
        sleep(Duration::from_millis(5)).await;
      }
    })
    .await
    .expect("spool dir created");

    let mut c1 = TcpStream::connect(addr).await.unwrap();
    c1.write_all(&upload_req).await.unwrap();
    let _file1 = timeout(Duration::from_secs(5), async {
      loop {
        if let Some(f) = place.files().into_iter().next()
          && fs::metadata(&f).map_or(0, |m| m.len()) == file_bytes as u64
        {
          return f;
        }
        sleep(Duration::from_millis(10)).await;
      }
    })
    .await
    .expect("file1 spooled");

    fs::set_permissions(&spool_dir, fs::Permissions::from_mode(0o500)).unwrap();
    let _ = g1_tx.send(());
    let mut r1 = Vec::new();
    timeout(Duration::from_secs(5), c1.read_to_end(&mut r1))
      .await
      .unwrap()
      .unwrap();
    drop(c1);

    trigger.trigger(Duration::ZERO);
    let outcome = timeout(Duration::from_secs(5), serves)
      .await
      .unwrap()
      .unwrap();
    fs::set_permissions(&spool_dir, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(
      outcome
        .expect_err("serve must report leftover spool deletion failure")
        .kind(),
      io::ErrorKind::PermissionDenied
    );
  }
}

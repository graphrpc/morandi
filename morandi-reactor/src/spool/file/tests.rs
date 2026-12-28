use std::{
  fs,
  io::{self, ErrorKind},
  sync::Arc,
};

use bytes_1::Bytes;
use graphql_http_proto::SpoolError;

use super::{SpoolFile, why};
use crate::{
  spool::tests::{permit, running, spool},
  tests::forms::{Place, octets},
};

/// The file `named` in a spool of its own in `place`, whose first octet is the part's `first`.
fn file(place: &Place, first: u64) -> SpoolFile {
  let spool = spool(place, 1_000_000);
  let path = spool.directory().join("0-0-0");
  SpoolFile::new(
    spool,
    permit(),
    running(),
    Box::from(&b"share"[..]),
    path,
    first,
  )
}

fn read(file: &SpoolFile, at: u64, len: usize) -> io::Result<Vec<u8>> {
  let mut into = vec![0; len];
  file.read(at, &mut into).map(|()| into)
}

#[test]
fn place_is_the_same_for_both() {
  let place = Place::new();
  let file = file(&place, 4_096);
  let written = octets(1, 5_904);
  file.write(4_096, &[Bytes::from(written.clone())]).unwrap();
  assert_eq!(read(&file, 4_096, 5_904).unwrap(), written);
  assert_eq!(read(&file, 5_000, 100).unwrap(), written[904..1_004]);
  let length = fs::metadata(&place.files()[0]).unwrap().len();
  assert_eq!(length, 5_904);
  assert!(read(&file, 4_095, 1).is_err());
  let short = read(&file, 4_097, 5_904).unwrap_err();
  assert_eq!(short.kind(), ErrorKind::UnexpectedEof);
}

#[test]
fn writes_land_where_they_say() {
  let place = Place::new();
  let file = file(&place, 0);
  let all = octets(2, 20_000);
  let mut at = 0;
  for len in [1, 7_000, 12, 4_096, 8_891] {
    // Each write is of two pieces.
    let half = at + len / 2;
    let pieces = [&all[at..half], &all[half..at + len]].map(Bytes::copy_from_slice);
    file.write(u64::try_from(at).unwrap(), &pieces).unwrap();
    at += len;
  }
  assert_eq!(at, all.len());
  assert_eq!(read(&file, 0, all.len()).unwrap(), all);
}

#[test]
fn a_gap_is_refused() {
  let place = Place::new();
  let file = file(&place, 5);
  let piece = [Bytes::from_static(b"octets")];
  for at in [0, 4, 6] {
    assert!(file.write(at, &piece).is_err());
  }
  assert!(place.files().is_empty());
  file.write(5, &piece).unwrap();
  for at in [5, 10, 12] {
    assert!(file.write(at, &piece).is_err());
  }
  assert_eq!(fs::read(&place.files()[0]).unwrap(), b"octets");
}

#[test]
fn a_file_that_exists_is_not_ours() {
  let place = Place::new();
  let file = file(&place, 0);
  let directory = place.directories().remove(0);
  let planted = directory.join("0-0-0");
  fs::write(&planted, b"planted").unwrap();
  let refused = file.write(0, &[Bytes::from_static(b"octets")]);
  assert_eq!(why(&refused.unwrap_err()), SpoolError::Failed);
  drop(file);
  assert_eq!(fs::read(&planted).unwrap(), b"planted");
}

#[cfg(unix)]
#[test]
fn the_modes() {
  use std::os::unix::fs::PermissionsExt as _;

  let place = Place::new();
  let file = file(&place, 0);
  file.write(0, &[Bytes::from_static(b"octets")]).unwrap();
  let mode = |path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
  let (directories, files) = (place.directories(), place.files());
  assert_eq!(mode(&directories[0]), 0o700);
  assert_eq!(mode(&files[0]), 0o600);
}

#[test]
fn the_drop_deletes_and_gives_back() {
  let place = Place::new();
  let spool = spool(&place, 10);
  let path = spool.directory().join("0-0-0");
  let file = SpoolFile::new(
    Arc::clone(&spool),
    permit(),
    running(),
    Box::from(&b"a"[..]),
    path,
    0,
  );
  assert!(file.take(6));
  assert!(!file.take(5));
  file.write(0, &[Bytes::from_static(b"octets")]).unwrap();
  assert_eq!(spool.ledger().taken(), (6, 1));
  drop(file);
  assert_eq!(spool.ledger().taken(), (0, 0));
  assert!(place.files().is_empty());
}

#[test]
fn the_errors_have_their_names() {
  for kind in [
    ErrorKind::StorageFull,
    ErrorKind::QuotaExceeded,
    ErrorKind::FileTooLarge,
  ] {
    assert_eq!(why(&kind.into()), SpoolError::Full, "{kind:?}");
  }
  assert_eq!(why(&ErrorKind::NotFound.into()), SpoolError::Failed);
}

#[cfg(unix)]
#[test]
fn a_failed_deletion_keeps_its_charge_until_retried() {
  use std::os::unix::fs::PermissionsExt as _;

  let place = Place::new();
  let spool = spool(&place, 10);
  let path1 = spool.directory().join("0-0-0");
  let file1 = SpoolFile::new(
    Arc::clone(&spool),
    permit(),
    running(),
    Box::from(&b"a"[..]),
    path1.clone(),
    0,
  );
  assert!(file1.take(6));
  file1.write(0, &[Bytes::from_static(b"octets")]).unwrap();
  assert_eq!(spool.ledger().taken(), (6, 1));

  // Block unlink inside the spool directory (skip assertion if running as root).
  fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o500)).unwrap();
  drop(file1);
  let still_there = path1.exists();
  fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o700)).unwrap();
  if !still_there {
    return;
  }

  // Ledger charge remains held while `path1` is still on disk.
  assert_eq!(spool.ledger().taken(), (6, 1));

  // Creating the next file retries the failed deletion and refunds the old charge.
  let path2 = spool.directory().join("0-0-1");
  let file2 = SpoolFile::new(
    Arc::clone(&spool),
    permit(),
    running(),
    Box::from(&b"a"[..]),
    path2,
    0,
  );
  assert!(file2.take(4));
  assert_eq!(spool.ledger().taken(), (10, 1));
  file2.write(0, &[Bytes::from_static(b"four")]).unwrap();
  assert!(!path1.exists());
  assert_eq!(spool.ledger().taken(), (4, 1));
  drop(file2);
  assert_eq!(spool.ledger().taken(), (0, 0));
  assert!(spool.finish().is_ok());
  assert!(place.directories().is_empty());
}

#[cfg(unix)]
#[test]
fn finish_reports_remaining_deletion_error() {
  use std::os::unix::fs::PermissionsExt as _;

  let place = Place::new();
  let spool = spool(&place, 10);
  let path1 = spool.directory().join("0-0-0");
  let file1 = SpoolFile::new(
    Arc::clone(&spool),
    permit(),
    running(),
    Box::from(&b"a"[..]),
    path1.clone(),
    0,
  );
  assert!(file1.take(6));
  file1.write(0, &[Bytes::from_static(b"octets")]).unwrap();

  fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o500)).unwrap();
  drop(file1);
  if !path1.exists() {
    fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o700)).unwrap();
    return;
  }

  let error = spool
    .finish()
    .expect_err("finish must report failed file deletion");
  assert_eq!(error.kind(), ErrorKind::PermissionDenied);
  fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o700)).unwrap();
}

#[cfg(unix)]
#[test]
fn normal_retries_rotate_a_bounded_batch_and_finish_drains_all() {
  use std::os::unix::fs::PermissionsExt as _;

  let place = Place::new();
  let spool = spool(&place, 64);
  let mut files = Vec::new();
  let mut paths = Vec::new();
  for idx in 0..20_u32 {
    let path = spool.directory().join(format!("0-0-{idx}"));
    let file = SpoolFile::new(
      Arc::clone(&spool),
      permit(),
      running(),
      Box::from(&b"a"[..]),
      path.clone(),
      0,
    );
    assert!(file.take(1));
    file.write(0, &[Bytes::from_static(b"x")]).unwrap();
    files.push(file);
    paths.push(path);
  }

  fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o500)).unwrap();
  drop(files);
  if !paths[0].exists() {
    fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o700)).unwrap();
    return;
  }
  assert_eq!(spool.ledger().taken(), (20, 1));

  // While deletion still fails, one normal retry rotates a bounded batch without dropping charges.
  assert!(spool.retry_stuck().is_some());
  assert_eq!(spool.ledger().taken(), (20, 1));

  // Restore permissions: one normal retry removes only the bounded batch (16 of 20).
  fs::set_permissions(spool.directory(), fs::Permissions::from_mode(0o700)).unwrap();
  assert!(spool.retry_stuck().is_none());
  assert_eq!(spool.ledger().taken(), (4, 1));
  let remaining = paths.iter().filter(|path| path.exists()).count();
  assert_eq!(remaining, 4);
  assert!(
    !paths[19].exists(),
    "tail entry should rotate forward and be retried on the next batch"
  );

  // `finish` drains every remaining stuck file and removes the directory.
  assert!(spool.finish().is_ok());
  assert_eq!(spool.ledger().taken(), (0, 0));
  assert!(place.directories().is_empty());
}

#[cfg(unix)]
#[test]
fn spool_drop_bounds_synchronous_fallback_retries() {
  use std::os::unix::fs::PermissionsExt as _;

  let place = Place::new();
  let spool = spool(&place, 64);
  let dir = spool.directory().to_path_buf();
  let mut files = Vec::new();
  let mut paths = Vec::new();
  for idx in 0..20_u32 {
    let path = dir.join(format!("0-0-{idx}"));
    let file = SpoolFile::new(
      Arc::clone(&spool),
      permit(),
      running(),
      Box::from(&b"a"[..]),
      path.clone(),
      0,
    );
    assert!(file.take(1));
    file.write(0, &[Bytes::from_static(b"x")]).unwrap();
    files.push(file);
    paths.push(path);
  }

  fs::set_permissions(&dir, fs::Permissions::from_mode(0o500)).unwrap();
  drop(files);
  if !paths[0].exists() {
    fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
    return;
  }

  // Dropping the spool without `finish` retries only one bounded batch (16 of 20).
  fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
  drop(spool);
  let remaining = paths.iter().filter(|path| path.exists()).count();
  assert_eq!(remaining, 4);
}

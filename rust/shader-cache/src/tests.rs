use super::*;
use std::sync::Barrier;

fn store(dir: &tempfile::TempDir) -> PathBuf {
    dir.path().join("shaders_400.db")
}

#[test]
fn versioned_names() {
    assert_eq!(versioned(Path::new("/c/shaders_400.db"), 7), Path::new("/c/shaders_400.v7.db"));
    assert_eq!(versioned(Path::new("/c/shaders"), 7), Path::new("/c/shaders.v7"));
}

#[test]
fn name_versions() {
    assert_eq!(name_version(b"shaders_400.v130.db", b"shaders_400."), 130);
    assert_eq!(name_version(b"shaders_400.v130.db-wal", b"shaders_400."), 130);
    assert_eq!(name_version(b"shaders_400.db", b"shaders_400."), 0);
    assert_eq!(name_version(b"other.v9.db", b"shaders_400."), 0);
}

#[test]
fn older_versions_go_newer_stay() {
    let dir = tempfile::tempdir().unwrap();
    for name in [
        "shaders_400.db",
        "shaders_400.v5.db",
        "shaders_400.v5.db-wal",
        "shaders_400.v7.db",
        "shaders_400.v7.db-lock",
        "shaders_400.v9.db",
        "shaders_500.v1.db",
    ] {
        File::create(dir.path().join(name)).unwrap();
    }
    remove_other_versions(&dir.path().join("shaders_400."), &dir.path().join("shaders_400.v7.db"));
    let mut left: Vec<_> =
        std::fs::read_dir(dir.path()).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    left.sort();
    assert_eq!(left, ["shaders_400.v7.db", "shaders_400.v7.db-lock", "shaders_400.v9.db", "shaders_500.v1.db"]);
}

#[test]
fn reader_needs_a_store() {
    let dir = tempfile::tempdir().unwrap();
    assert!(Reader::open(&store(&dir), 3).is_none());
}

#[test]
fn write_then_read() {
    let dir = tempfile::tempdir().unwrap();
    let writer = Arc::new(Writer::open(&store(&dir), 3).unwrap());
    let reader = Reader::open(&store(&dir), 3).unwrap();
    assert!(store(&dir).with_file_name("shaders_400.v3.db").exists());

    assert_eq!(reader.get(b"k"), None);
    set(&writer, b"k", Some(b"value"));
    flush();
    assert_eq!(reader.get(b"k").as_deref(), Some(&b"value"[..]));

    set(&writer, b"k", Some(b"replaced"));
    flush();
    assert_eq!(reader.get(b"k").as_deref(), Some(&b"replaced"[..]));

    set(&writer, b"k", None);
    flush();
    assert_eq!(reader.get(b"k"), None);
}

#[test]
fn versions_do_not_share() {
    let dir = tempfile::tempdir().unwrap();
    let old = Writer::open(&store(&dir), 3).unwrap();
    old.write(b"k", Some(b"v3"));
    drop(old);
    let new = Writer::open(&store(&dir), 4).unwrap();
    new.write(b"k", Some(b"v4"));
    // the newer writer removed the older store
    assert!(!dir.path().join("shaders_400.v3.db").exists());
    assert_eq!(Reader::open(&store(&dir), 4).unwrap().get(b"k").as_deref(), Some(&b"v4"[..]));
}

#[test]
fn many_threads_read_while_one_writes() {
    let dir = tempfile::tempdir().unwrap();
    let writer = Arc::new(Writer::open(&store(&dir), 1).unwrap());
    for i in 0u32..64 {
        writer.write(&i.to_le_bytes(), Some(&i.to_be_bytes()));
    }
    let reader = Arc::new(Reader::open(&store(&dir), 1).unwrap());
    let threads = 3 * READER_CONNECTIONS;
    let start = Arc::new(Barrier::new(threads));
    let handles: Vec<_> = (0..threads)
        .map(|_| {
            let (reader, writer, start) = (reader.clone(), writer.clone(), start.clone());
            thread::spawn(move || {
                start.wait();
                for round in 0..50u32 {
                    for i in 0u32..64 {
                        assert_eq!(reader.get(&i.to_le_bytes()).as_deref(), Some(&i.to_be_bytes()[..]));
                    }
                    set(&writer, &(1000 + round).to_le_bytes(), Some(b"x"));
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }
    flush();
    assert!(reader.idle.lock().unwrap().len() <= READER_CONNECTIONS);
    assert_eq!(reader.get(&1049u32.to_le_bytes()).as_deref(), Some(&b"x"[..]));
}

#[test]
fn c_interface() {
    let dir = tempfile::tempdir().unwrap();
    let path = std::ffi::CString::new(store(&dir).as_os_str().as_bytes()).unwrap();
    unsafe {
        let writer = mullion_cache_writer_open(path.as_ptr(), 2);
        assert!(!writer.is_null());
        let reader = mullion_cache_reader_open(path.as_ptr(), 2);
        assert!(!reader.is_null());
        mullion_cache_writer_set(writer, b"key".as_ptr(), 3, b"abc".as_ptr(), 3);
        // the queue keeps the writer after the caller lets go of it
        mullion_cache_writer_close(writer);
        mullion_cache_flush();
        let (mut value, mut length) = (std::ptr::null_mut(), 0usize);
        assert!(mullion_cache_reader_get(reader, b"key".as_ptr(), 3, &mut value, &mut length));
        assert_eq!(std::slice::from_raw_parts(value, length), b"abc");
        mullion_cache_free(value, length);
        assert!(!mullion_cache_reader_get(reader, b"nope".as_ptr(), 4, &mut value, &mut length));
        mullion_cache_reader_close(reader);
    }
}

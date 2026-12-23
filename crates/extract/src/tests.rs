use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use super::*;

fn run(
    archive: &Path,
    dest: &Path,
    password: Option<&str>,
    subfolder: Subfolder,
) -> (Result<Report, Error>, Vec<PathBuf>) {
    let mut seen = Vec::new();
    let mut on_file = |p: &Path| seen.push(p.to_path_buf());
    let mut policy = Policy {
        dest: dest.to_path_buf(),
        subfolder,
        password: password.map(str::to_owned),
        limits: Limits::default(),
        tool: find_7zip(),
        on_file: &mut on_file,
        cancel: None,
    };
    let r = extract(archive, &mut policy);
    (r, seen)
}

fn zip_of(path: &Path, entries: &[(&str, &[u8])], aes: Option<&str>) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (name, data) in entries {
        let opts = zip::write::SimpleFileOptions::default();
        let opts = match aes {
            Some(p) => opts.with_aes_encryption(zip::AesMode::Aes256, p),
            None => opts,
        };
        z.start_file(*name, opts).unwrap();
        z.write_all(data).unwrap();
    }
    z.finish().unwrap();
}

/// No leftover staging folder beside the destination.
fn no_staging(dest: &Path) {
    let left: Vec<_> = std::fs::read_dir(dest)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().starts_with(".ddm-extract-"))
        .collect();
    assert!(left.is_empty(), "staging left behind: {left:?}");
}

#[test]
fn entry_paths_stay_inside() {
    let d = 64;
    assert_eq!(
        safe::rel_path("a/b.txt", d).unwrap(),
        Path::new("a").join("b.txt")
    );
    assert_eq!(
        safe::rel_path("a\\b.txt", d).unwrap(),
        Path::new("a").join("b.txt")
    );
    assert_eq!(
        safe::rel_path("./a//b", d).unwrap(),
        Path::new("a").join("b")
    );
    for bad in [
        "../evil",
        "a/../../b",
        "..\\evil",
        "/abs",
        "\\abs",
        "C:\\x",
        "C:x",
        "x:ads",
        "a.txt:Zone.Identifier",
        "",
        "./",
    ] {
        assert!(safe::rel_path(bad, d).is_err(), "{bad} should be refused");
    }
    // Device names and trailing dots become safe names, not refusals.
    let con = safe::rel_path("CON.txt", d).unwrap();
    assert_ne!(con, Path::new("CON.txt"));
    assert!(safe::rel_path(&"a/".repeat(65), d).is_err());
}

#[test]
fn volume_names() {
    let v = volume_key("Movie.2024.part02.rar").unwrap();
    assert_eq!(
        (v.base.as_str(), v.kind, v.index),
        ("Movie.2024", VolumeKind::RarPart, 2)
    );
    assert_eq!(volume_key("a.PART1.RAR").unwrap().index, 1);
    let old = volume_key("a.rar").unwrap();
    assert_eq!((old.kind, old.index), (VolumeKind::RarOld, 1));
    assert_eq!(volume_key("a.r00").unwrap().index, 2);
    assert_eq!(volume_key("a.r01").unwrap().index, 3);
    let s = volume_key("pics.7z.003").unwrap();
    assert_eq!(
        (s.base.as_str(), s.kind, s.index),
        ("pics", VolumeKind::Split, 3)
    );
    assert!(volume_key("a.zip").is_none());
    assert!(volume_key("report.pdf").is_none());
    assert_eq!(base_name(Path::new("photos.tar.gz")), "photos");
    assert_eq!(base_name(Path::new("movie.part1.rar")), "movie");
}

#[test]
fn zip_smart_folder_and_marks() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("two.zip");
    zip_of(&a, &[("one.txt", b"1"), ("sub/two.txt", b"22")], None);
    let dest = t.path().join("out");
    let (r, seen) = run(&a, &dest, None, Subfolder::Smart);
    let r = r.unwrap();
    // Two things at the top: a folder named after the archive.
    assert_eq!(r.folder, dest.join("two"));
    assert_eq!(std::fs::read(dest.join("two/sub/two.txt")).unwrap(), b"22");
    assert_eq!((r.files, seen.len()), (2, 2));
    no_staging(&dest);

    // One folder at the top: straight into the destination; a second run keeps the first.
    let b = t.path().join("one.zip");
    zip_of(&b, &[("app/readme.txt", b"hi"), ("app/bin/x", b"x")], None);
    let (r, _) = run(&b, &dest, None, Subfolder::Smart);
    assert_eq!(r.unwrap().folder, dest);
    assert!(dest.join("app/readme.txt").is_file());
    let (r, _) = run(&b, &dest, None, Subfolder::Smart);
    assert_eq!(r.unwrap().renamed, 1);
    assert!(dest.join("app (1)/readme.txt").is_file());
    no_staging(&dest);
}

#[test]
fn zip_aes_passwords() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("secret.zip");
    zip_of(&a, &[("s.txt", b"secret")], Some("pw1"));
    let dest = t.path().join("out");
    assert!(matches!(
        run(&a, &dest, None, Subfolder::Never).0,
        Err(Error::NeedsPassword)
    ));
    assert!(matches!(
        run(&a, &dest, Some("nope"), Subfolder::Never).0,
        Err(Error::WrongPassword)
    ));
    no_staging(&dest);
    run(&a, &dest, Some("pw1"), Subfolder::Never).0.unwrap();
    assert_eq!(std::fs::read(dest.join("s.txt")).unwrap(), b"secret");
}

#[test]
fn hostile_zip_entries_are_left_out() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("evil.zip");
    let f = std::fs::File::create(&a).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let opts = zip::write::SimpleFileOptions::default();
    for name in ["../outside.txt", "ok.txt", "C:/drive.txt"] {
        z.start_file(name, opts).unwrap();
        z.write_all(b"x").unwrap();
    }
    z.add_symlink("link", "../../etc", opts).unwrap();
    z.finish().unwrap();
    let dest = t.path().join("out");
    let (r, _) = run(&a, &dest, None, Subfolder::Never);
    let r = r.unwrap();
    assert!(dest.join("ok.txt").is_file());
    assert!(!t.path().join("outside.txt").exists());
    assert!(!dest.join("link").exists());
    let why: Vec<_> = r.skipped.iter().map(|(n, w)| format!("{n}: {w}")).collect();
    assert_eq!(r.skipped.len(), 3, "{why:?}");
}

#[test]
fn limits_stop_a_bomb() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("big.zip");
    let zeros = vec![0u8; 3 << 20];
    zip_of(&a, &[("z1", &zeros), ("z2", &zeros)], None);
    let dest = t.path().join("out");
    let mut on_file = |_: &Path| {};
    let mut policy = Policy {
        dest: dest.clone(),
        subfolder: Subfolder::Never,
        password: None,
        limits: Limits {
            total: 4 << 20,
            entries: 100,
            depth: 8,
        },
        tool: None,
        on_file: &mut on_file,
        cancel: None,
    };
    assert!(matches!(
        extract(&a, &mut policy),
        Err(Error::TooBig { .. })
    ));
    // Nothing half-written is left in place.
    assert!(!dest.join("z1").exists());
    no_staging(&dest);
}

/// 7-Zip's own archives (`7z a`): plain, encrypted, or split in 100 KB volumes.
fn seven_of(tool: &Path, src: &Path, archive: &Path, extra: &[&str]) {
    let ok = std::process::Command::new(tool)
        .arg("a")
        .arg("-bso0")
        .arg("-bsp0")
        .args(extra)
        .arg(archive)
        .arg(src.join("*"))
        .status()
        .unwrap()
        .success();
    assert!(ok, "7-Zip couldn't make {}", archive.display());
}

#[test]
fn sevenz_plain_encrypted_and_split_through_7zip() {
    let Some(tool) = find_7zip() else {
        eprintln!("7-Zip not found: skipped (no_7zip_says_so covers its absence)");
        return;
    };
    let t = tempfile::tempdir().unwrap();
    let src = t.path().join("src");
    std::fs::create_dir_all(src.join("inner")).unwrap();
    std::fs::write(src.join("a.txt"), b"alpha").unwrap();
    // Not compressible: the split below makes several volumes.
    let mut x = 0x9E37_79B9_7F4A_7C15u64;
    let noise: Vec<u8> = (0..300_000)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x as u8
        })
        .collect();
    std::fs::write(src.join("inner/b.bin"), &noise).unwrap();
    let plain = t.path().join("plain.7z");
    seven_of(&tool, &src, &plain, &[]);
    let dest = t.path().join("o1");
    let r = run(&plain, &dest, None, Subfolder::Smart).0.unwrap();
    assert_eq!(std::fs::read(r.folder.join("a.txt")).unwrap(), b"alpha");
    assert_eq!(std::fs::read(r.folder.join("inner/b.bin")).unwrap(), noise);
    no_staging(&dest);

    let enc = t.path().join("enc.7z");
    seven_of(&tool, &src, &enc, &["-ps3cret"]);
    let dest = t.path().join("o2");
    assert!(matches!(
        run(&enc, &dest, None, Subfolder::Smart).0,
        Err(Error::NeedsPassword | Error::WrongPassword)
    ));
    assert!(matches!(
        run(&enc, &dest, Some("bad"), Subfolder::Smart).0,
        Err(Error::WrongPassword)
    ));
    run(&enc, &dest, Some("s3cret"), Subfolder::Smart)
        .0
        .unwrap();
    no_staging(&dest);

    // 7-Zip's "Split to volumes": split.7z.001, .002…
    let split = t.path().join("split.7z");
    seven_of(&tool, &src, &split, &["-v100k"]);
    let first = t.path().join("split.7z.001");
    assert!(t.path().join("split.7z.003").is_file());
    let dest = t.path().join("o3");
    let r = run(&first, &dest, None, Subfolder::Smart).0.unwrap();
    assert_eq!(r.folder, dest.join("split"));
    assert_eq!(std::fs::read(r.folder.join("inner/b.bin")).unwrap(), noise);
    std::fs::remove_file(t.path().join("split.7z.002")).unwrap();
    let dest = t.path().join("o4");
    assert!(matches!(
        run(&first, &dest, None, Subfolder::Smart).0,
        Err(Error::MissingVolume(2))
    ));
    no_staging(&dest);
}

#[test]
fn no_7zip_says_so() {
    // A 7z (and a RAR) without 7-Zip: NoTool, which the app words as "7z and RAR archives need
    // 7-Zip"; nothing is left behind.
    let t = tempfile::tempdir().unwrap();
    for (name, head) in [
        ("x.7z", &[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C, 0, 4][..]),
        ("y.rar", &b"Rar!\x1A\x07\x01\x00"[..]),
    ] {
        let a = t.path().join(name);
        std::fs::write(&a, head).unwrap();
        let dest = t.path().join("out");
        let mut on_file = |_: &Path| {};
        let mut policy = Policy {
            dest: dest.clone(),
            subfolder: Subfolder::Smart,
            password: None,
            limits: Limits::default(),
            tool: None,
            on_file: &mut on_file,
            cancel: None,
        };
        assert!(
            matches!(extract(&a, &mut policy), Err(Error::NoTool)),
            "{name}"
        );
        no_staging(&dest);
    }
}

#[test]
fn tar_gz_and_links() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("pack.tar.gz");
    let f = std::fs::File::create(&a).unwrap();
    let gz = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
    let mut b = tar::Builder::new(gz);
    let mut h = tar::Header::new_gnu();
    h.set_size(5);
    h.set_mode(0o755);
    h.set_cksum();
    b.append_data(&mut h, "pack/run.sh", &b"hello"[..]).unwrap();
    let mut l = tar::Header::new_gnu();
    l.set_entry_type(tar::EntryType::Symlink);
    l.set_size(0);
    b.append_link(&mut l, "pack/evil", "/etc/passwd").unwrap();
    b.into_inner().unwrap().finish().unwrap();
    let dest = t.path().join("out");
    let r = run(&a, &dest, None, Subfolder::Smart).0.unwrap();
    assert_eq!(std::fs::read(dest.join("pack/run.sh")).unwrap(), b"hello");
    assert!(std::fs::symlink_metadata(dest.join("pack/evil")).is_err());
    assert_eq!(r.skipped.len(), 1);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let m = std::fs::metadata(dest.join("pack/run.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(m & 0o777, 0o755);
    }
}

#[test]
fn single_gz() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("report.csv.gz");
    let mut gz = flate2::write::GzEncoder::new(
        std::fs::File::create(&a).unwrap(),
        flate2::Compression::fast(),
    );
    gz.write_all(b"a,b\n1,2\n").unwrap();
    gz.finish().unwrap();
    let dest = t.path().join("out");
    run(&a, &dest, None, Subfolder::Smart).0.unwrap();
    assert_eq!(
        std::fs::read(dest.join("report.csv")).unwrap(),
        b"a,b\n1,2\n"
    );
}

#[test]
fn not_an_archive() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("notes.zip");
    std::fs::write(&a, b"just text").unwrap();
    assert!(matches!(
        run(&a, t.path(), None, Subfolder::Smart).0,
        Err(Error::Unsupported)
    ));
}

#[test]
fn external_7zip_goes_through_the_same_checks() {
    // RAR archives can't be made without RAR's own compressor, so the external path is checked
    // with a zip handed to 7-Zip the same way. Skipped where 7-Zip isn't installed.
    let Some(tool) = find_7zip() else {
        eprintln!("7-Zip not found: skipped");
        return;
    };
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("via7z.zip");
    zip_of(&a, &[("x/one.txt", b"1"), ("x/two.txt", b"2")], Some("pw"));
    let staging = safe::Staging::new(&t.path().join("out")).unwrap();
    let mut w = safe::Writer::new(staging.path(), Limits::default(), None);
    assert!(matches!(
        external::extract(&tool, &a, &mut w, None),
        Err(Error::NeedsPassword)
    ));
    assert!(matches!(
        external::extract(&tool, &a, &mut w, Some("bad")),
        Err(Error::WrongPassword)
    ));
    external::extract(&tool, &a, &mut w, Some("pw")).unwrap();
    let mut seen = 0;
    let (r, placed) = staging
        .place("via7z", Subfolder::Smart, &mut |_| seen += 1)
        .unwrap();
    assert_eq!((placed, seen), (2, 2));
    assert!(r.folder.join("x").join("two.txt").is_file());
}

/// What 7-Zip wrote keeps its names up to what the disk takes: one longer than DDM gives its own
/// downloads was called unsafe, and the file (or the folder with all in it) deleted.
#[test]
fn long_names_are_kept() {
    let t = tempfile::tempdir().unwrap();
    let (folder, file) = ("d".repeat(240), format!("{}.txt", "f".repeat(246)));
    let root = std::path::absolute(t.path()).unwrap();
    std::fs::create_dir(root.join(&folder)).unwrap();
    std::fs::write(root.join(&folder).join("in it"), b"kept").unwrap();
    std::fs::write(root.join(&file), b"kept too").unwrap();
    assert!(safe::check_tree(&root, 64).unwrap().is_empty());
    assert_eq!(
        std::fs::read(root.join(&folder).join("in it")).unwrap(),
        b"kept"
    );
    assert_eq!(std::fs::read(root.join(&file)).unwrap(), b"kept too");

    // And so do a ZIP's, which DDM reads itself; a second of the same name is numbered within
    // what the disk takes.
    let a = t.path().join("long.zip");
    zip_of(&a, &[(file.as_str(), b"kept too")], None);
    let dest = t.path().join("out");
    run(&a, &dest, None, Subfolder::Never).0.unwrap();
    assert!(dest.join(&file).is_file());
    run(&a, &dest, None, Subfolder::Never).0.unwrap();
    let names: Vec<String> = std::fs::read_dir(&dest)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().any(|n| n.ends_with("ff (1).txt")));
    assert!(names.iter().all(|n| n.len() <= 255));
}

/// A name that isn't safe is made safe; what it names stays.
#[test]
fn unsafe_names_are_changed_not_deleted() {
    let t = tempfile::tempdir().unwrap();
    // Shown the other way round: it looks like a PDF.
    let turned = "invoice\u{202E}fdp.exe";
    std::fs::create_dir(t.path().join("a\u{200B}b")).unwrap();
    std::fs::write(t.path().join("a\u{200B}b").join(turned), b"one").unwrap();
    // Its safe name is taken already.
    std::fs::write(t.path().join("ab"), b"two").unwrap();
    assert!(safe::check_tree(t.path(), 64).unwrap().is_empty());
    assert_eq!(std::fs::read(t.path().join("ab")).unwrap(), b"two");
    assert_eq!(
        std::fs::read(t.path().join("ab (1)").join("invoicefdp.exe")).unwrap(),
        b"one"
    );
}

/// Too deep a folder goes, and what is beside it stays.
#[test]
fn only_what_is_too_deep_is_left_out() {
    let t = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(t.path().join("a/b/c")).unwrap();
    std::fs::write(t.path().join("a/b/file"), b"x").unwrap();
    let out = safe::check_tree(t.path(), 2).unwrap();
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(t.path().join("a/b").is_dir());
}

/// One entry that can't be where it says (a file stands where its folder should be) is left out
/// and said; the others are extracted.
#[test]
fn one_odd_entry_does_not_stop_the_others() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("odd.zip");
    zip_of(
        &a,
        &[
            ("notes", b"a file"),
            ("notes/inside.txt", b"nowhere to go"),
            ("after.txt", b"still here"),
        ],
        None,
    );
    let dest = t.path().join("out");
    let r = run(&a, &dest, None, Subfolder::Never).0.unwrap();
    assert_eq!(r.files, 2);
    assert_eq!(r.skipped.len(), 1, "{:?}", r.skipped);
    assert_eq!(
        std::fs::read(dest.join("after.txt")).unwrap(),
        b"still here"
    );
    no_staging(&dest);
}

/// A tar whose one entry is left out and says it holds `size` bytes of nothing.
fn tar_of_nothing(path: &Path, size: u64) {
    let f = std::fs::File::create(path).unwrap();
    let gz = flate2::write::GzEncoder::new(f, flate2::Compression::fast());
    let mut b = tar::Builder::new(gz);
    let mut h = tar::Header::new_gnu();
    h.set_entry_type(tar::EntryType::Char);
    h.set_path("device").unwrap();
    h.set_size(size);
    h.set_cksum();
    b.append(&h, std::io::repeat(0).take(size)).unwrap();
    b.into_inner().unwrap().finish().unwrap();
}

/// What is left out counts against the limits as it is read past, and a cancel stops it.
#[test]
fn entries_left_out_are_held_to_the_limits_too() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("nothing.tar.gz");
    tar_of_nothing(&a, 8 << 20);
    let stop = std::sync::atomic::AtomicBool::new(false);
    let go = |total: u64| {
        let mut on_file = |_: &Path| {};
        extract(
            &a,
            &mut Policy {
                dest: t.path().join("out"),
                subfolder: Subfolder::Never,
                password: None,
                limits: Limits {
                    total,
                    entries: 10,
                    depth: 8,
                },
                tool: None,
                on_file: &mut on_file,
                cancel: Some(&stop),
            },
        )
    };
    assert_eq!(go(16 << 20).unwrap().skipped.len(), 1);
    assert!(matches!(go(1 << 20), Err(Error::TooBig { .. })));
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    assert!(matches!(go(16 << 20), Err(Error::Cancelled)));
}

/// Letters whose lower case takes more bytes than they do: the places found in a lower-case copy
/// were not the name's own.
#[test]
fn volumes_of_names_with_other_letters() {
    let v = volume_key("\u{130}\u{130}\u{130}\u{130}.part1.rar").unwrap();
    assert_eq!(v.base, "\u{130}\u{130}\u{130}\u{130}");
    assert_eq!(volume_key("\u{130}.7z.002").unwrap().index, 2);
    assert_eq!(
        base_name(Path::new("\u{130}\u{130}.TAR.GZ")),
        "\u{130}\u{130}"
    );
}

/// A damaged file in a locked ZIP whose other files the password opens: damage, not a wrong
/// password.
#[test]
fn damage_is_not_called_a_wrong_password() {
    let t = tempfile::tempdir().unwrap();
    let a = t.path().join("locked.zip");
    let data = vec![7u8; 4096];
    zip_of(
        &a,
        &[("one", &data), ("two", &data), ("three", &data)],
        Some("made up"),
    );
    let at = {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&a).unwrap()).unwrap();
        let e = z.by_index_raw(1).unwrap();
        // Past the salt and the password's check, which are right.
        e.data_start().unwrap() + e.compressed_size() / 2
    };
    let mut bytes = std::fs::read(&a).unwrap();
    bytes[at as usize] ^= 0xff;
    std::fs::write(&a, bytes).unwrap();
    let dest = t.path().join("out");
    let r = run(&a, &dest, Some("made up"), Subfolder::Never).0;
    assert!(matches!(r, Err(Error::Damaged(_))), "{r:?}");
    let r = run(&a, &dest, Some("another"), Subfolder::Never).0;
    assert!(matches!(r, Err(Error::WrongPassword)), "{r:?}");
}

/// A ZIP is tested file by file: which of them is damaged, and where; and mended with those
/// bytes of the same archive from elsewhere, never with another's.
#[test]
fn a_damaged_zip_says_where_and_is_mended() {
    use std::io::Cursor;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.zip");
    let (one, two, three) = (vec![1u8; 9000], vec![2u8; 70_000], b"three".to_vec());
    zip_of(
        &path,
        &[("one.bin", &one), ("two.bin", &two), ("three.txt", &three)],
        None,
    );
    assert_eq!(check(&path, None, None).unwrap(), Checked::Whole);
    let whole = std::fs::read(&path).unwrap();
    let find = |name: &[u8]| whole.windows(name.len()).position(|w| w == name).unwrap();

    // The second file's data is hit, in the middle.
    let mut hurt = whole.clone();
    let at = find(b"two.bin") + 7 + 20;
    for b in &mut hurt[at..at + 8] {
        *b ^= 0x5A;
    }
    std::fs::write(&path, &hurt).unwrap();
    let Checked::Damaged(parts) = check(&path, None, None).unwrap() else {
        panic!("damaged");
    };
    assert_eq!(parts.len(), 1);
    assert_eq!(parts[0].name, "two.bin");
    assert_eq!(parts[0].start as usize, find(b"two.bin") - 30);
    assert_eq!(parts[0].end as usize, find(b"three.txt") - 30);

    // Another archive, then a copy as damaged as this one: neither mends it.
    let other = dir.path().join("b.zip");
    zip_of(&other, &[("one.bin", &two)], None);
    let mut other = Cursor::new(std::fs::read(&other).unwrap());
    assert_eq!(
        mend(&path, &mut other, &parts, None).unwrap(),
        Mended::Another
    );
    let mut longer = whole.clone();
    let last = longer.len() - 30;
    longer[last] ^= 1;
    assert_eq!(
        mend(&path, &mut Cursor::new(longer), &parts, None).unwrap(),
        Mended::Another
    );
    assert_eq!(
        mend(&path, &mut Cursor::new(hurt.clone()), &parts, None).unwrap(),
        Mended::Same
    );
    assert_eq!(std::fs::read(&path).unwrap(), hurt, "left as it was");

    assert_eq!(
        mend(&path, &mut Cursor::new(whole.clone()), &parts, None).unwrap(),
        Mended::Changed
    );
    assert_eq!(std::fs::read(&path).unwrap(), whole);
    assert_eq!(check(&path, None, None).unwrap(), Checked::Whole);

    // Locked files aren't tested; a file that isn't an archive at all is damaged.
    zip_of(&path, &[("one.bin", &one)], Some("secret"));
    assert_eq!(check(&path, None, None).unwrap(), Checked::Untested);
    std::fs::write(&path, b"<html>an error page</html>").unwrap();
    assert_eq!(
        check(&path, None, None).unwrap(),
        Checked::Damaged(Vec::new())
    );
}

/// Files picked out of a ZIP: those alone, each at its path, a name taken already numbered, and
/// only from the archive that was listed.
#[test]
fn some_files_come_out_alone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.zip");
    let big = vec![7u8; 100_000];
    zip_of(
        &path,
        &[
            ("docs/read me.txt", b"hello"),
            ("big.bin", &big),
            ("docs/other.txt", b"not this one"),
        ],
        None,
    );
    let bytes = std::fs::read(&path).unwrap();
    let find = |name: &[u8]| bytes.windows(name.len()).position(|w| w == name).unwrap() as u64;
    let want = |name: &str, size| Wanted {
        name: name.into(),
        at: find(name.as_bytes()) - 30,
        size,
    };
    let wanted = [
        want("big.bin", big.len() as u64),
        want("docs/read me.txt", 5),
    ];
    let dest = dir.path().join("out");
    std::fs::create_dir_all(&dest).unwrap();
    std::fs::write(dest.join("big.bin"), b"someone else's").unwrap();
    let (mut placed, mut unpacked, mut read) = (Vec::new(), 0, Vec::new());
    let mut on = |s: Step<'_>| match s {
        Step::Placed { which, path } => placed.push((which, path.to_path_buf())),
        Step::Unpacked(n) => unpacked += n,
        Step::Reading { which, until } => read.push((which, until)),
    };
    let open = || std::fs::File::open(&path).unwrap();
    pick(open(), &wanted, &dest, None, &mut on).unwrap();
    assert_eq!(
        placed,
        [
            (1, dest.join("docs").join("read me.txt")),
            (0, dest.join("big (1).bin")),
        ]
    );
    // Beside each other in the archive: one piece of it, up to the file not wanted.
    let end = find(b"docs/other.txt") - 30;
    assert_eq!(read, [(1, end), (0, end)]);
    assert_eq!(unpacked, 5 + big.len() as u64);
    assert_eq!(std::fs::read(&placed[0].1).unwrap(), b"hello");
    assert_eq!(std::fs::read(&placed[1].1).unwrap(), big);
    assert!(!dest.join("docs").join("other.txt").exists());
    no_staging(&dest);

    // Another size, another place, a name that would leave the folder.
    let mut bad = wanted[1].clone();
    bad.size = 6;
    assert!(pick(open(), &[bad], &dest, None, &mut |_| {}).is_err());
    let mut bad = wanted[1].clone();
    bad.at += 1;
    assert!(pick(open(), &[bad], &dest, None, &mut |_| {}).is_err());
    let mut bad = wanted[1].clone();
    bad.name = "../out.txt".into();
    assert!(pick(open(), &[bad], &dest, None, &mut |_| {}).is_err());
    assert!(!dir.path().join("out.txt").exists());
    no_staging(&dest);
}

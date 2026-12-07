//! Security: files from strangers must never panic, hang or balloon memory.
//! Every case here is a file someone could hand to Sable on purpose.

use sable_core::prelude::*;
use sable_io::{open_any, raster, save_project};
use std::path::Path;
use std::time::{Duration, Instant};

/// A small deterministic generator, so a failure can be reproduced.
struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn open_bytes(name: &str, bytes: &[u8]) -> bool {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(name);
    std::fs::write(&path, bytes).unwrap();
    let started = Instant::now();
    let ok = open_any(&path).is_ok();
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "{name} took {:?}",
        started.elapsed()
    );
    ok
}

fn seed_project() -> Vec<u8> {
    let mut doc = sable_core::samples::sample("Still Life").unwrap();
    doc.comps.push(doc.capture_comp("one"));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.sable");
    save_project(&doc, &path).unwrap();
    std::fs::read(path).unwrap()
}

fn seed_png() -> Vec<u8> {
    let mut p = Pixmap::filled(24, 16, Rgba::rgb(10, 200, 90)).unwrap();
    p.set(3, 3, Rgba::BLACK);
    raster::encode_png(&p).unwrap()
}

fn psd_header(width: u32, height: u32) -> Vec<u8> {
    let mut b = b"8BPS".to_vec();
    b.extend_from_slice(&1u16.to_be_bytes());
    b.extend_from_slice(&[0; 6]);
    b.extend_from_slice(&3u16.to_be_bytes());
    b.extend_from_slice(&height.to_be_bytes());
    b.extend_from_slice(&width.to_be_bytes());
    b.extend_from_slice(&8u16.to_be_bytes());
    b.extend_from_slice(&3u16.to_be_bytes());
    for _ in 0..3 {
        b.extend_from_slice(&0u32.to_be_bytes());
    }
    b
}

#[test]
fn damaged_copies_of_real_files_never_panic() {
    let seeds: [(&str, Vec<u8>); 2] = [("a.sable", seed_project()), ("a.png", seed_png())];
    let mut rng = Lcg(0xC0FFEE);
    for (name, seed) in &seeds {
        for round in 0..60 {
            let mut bytes = seed.clone();
            match round % 4 {
                0 => bytes.truncate((rng.next() as usize) % bytes.len()),
                1 => {
                    for _ in 0..8 {
                        let i = (rng.next() as usize) % bytes.len();
                        bytes[i] ^= 1 << (rng.next() % 8);
                    }
                }
                2 => {
                    let i = (rng.next() as usize) % bytes.len();
                    let n = ((rng.next() as usize) % 32).min(bytes.len() - i);
                    bytes[i..i + n].fill(0xFF);
                }
                _ => bytes.extend((0..64).map(|_| rng.next() as u8)),
            }
            // Either outcome is fine; reaching the end without a panic or a
            // hang is the assertion.
            open_bytes(name, &bytes);
        }
    }
}

#[test]
fn random_noise_with_every_openable_extension_is_refused_cleanly() {
    let mut rng = Lcg(7);
    for ext in sable_io::OPENABLE_EXTENSIONS {
        for len in [0usize, 1, 7, 64, 4096] {
            let bytes: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            assert!(
                !open_bytes(&format!("noise.{ext}"), &bytes),
                "{len} random bytes opened as .{ext}"
            );
        }
    }
}

#[test]
fn a_psd_that_claims_an_enormous_canvas_is_refused_without_allocating_it() {
    for (w, h) in [(300_000, 300_000), (30_000, 30_000), (u32::MAX, u32::MAX)] {
        assert!(!open_bytes("huge.psd", &psd_header(w, h)), "{w}x{h}");
    }
}

#[test]
fn a_png_that_claims_an_enormous_canvas_is_refused() {
    let mut png = seed_png();
    // IHDR width and height sit at bytes 16..24 of every PNG.
    png[16..20].copy_from_slice(&40_000u32.to_be_bytes());
    png[20..24].copy_from_slice(&40_000u32.to_be_bytes());
    assert!(!open_bytes("huge.png", &png));
}

#[test]
fn a_project_with_absurd_sizes_or_counts_is_refused() {
    let seed = seed_project();
    // The manifest is JSON inside the container. Rewrite the canvas width to
    // nines, keeping the byte length so the container stays well formed.
    let needle = b"\"width\":";
    let at = seed
        .windows(needle.len())
        .position(|w| w == needle)
        .expect("the manifest names the canvas width")
        + needle.len();
    let mut bytes = seed.clone();
    let digits = bytes[at..]
        .iter()
        .take_while(|b| b.is_ascii_digit())
        .count();
    assert!(digits >= 2, "found the width digits");
    bytes[at..at + digits].fill(b'9');
    assert!(!open_bytes("wide.sable", &bytes), "a 99..9 pixel canvas");
}

#[test]
fn exported_slice_names_cannot_climb_out_of_the_folder() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("out");
    let doc = Document::new(16, 16, Some(Rgba::WHITE)).unwrap();
    let evil = |name: &str| sable_core::regions::Region {
        name: name.into(),
        x: 0,
        y: 0,
        width: 4,
        height: 4,
        background: None,
    };
    let names = [
        "../../escape",
        "..\\..\\escape",
        "/etc/passwd",
        "C:\\Windows\\evil",
        "con",
        "a\0b",
        "....//x",
    ];
    let regions: Vec<_> = names.iter().map(|n| evil(n)).collect();
    let written = sable_io::export_regions(
        &doc,
        &regions,
        &out,
        sable_io::ExportFormat::Png,
        Rgba::WHITE,
    )
    .unwrap();
    assert_eq!(written.len(), names.len());
    for p in &written {
        assert!(p.starts_with(&out), "{} left the folder", p.display());
        assert_eq!(p.parent(), Some(out.as_path()), "{}", p.display());
    }
    // Nothing was created beside or above the output folder.
    let siblings: Vec<_> = std::fs::read_dir(dir.path()).unwrap().collect();
    assert_eq!(siblings.len(), 1);
    let _ = Path::new("");
}

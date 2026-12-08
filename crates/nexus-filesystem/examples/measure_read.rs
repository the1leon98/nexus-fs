//! Measures listing and hashing. Run it in release mode:
//!
//! `cargo run --release -p nexus-filesystem --example measure_read`

use std::error::Error;
use std::fs;
use std::io::{BufWriter, Write};
use std::time::Instant;

use nexus_filesystem::{
    Links, NormalizedPath, RootHandle, canonical_dir, hash_file, read_dir, stat,
};

fn main() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let path = NormalizedPath::parse(temp.path().to_str().ok_or("temp path")?)?;
    let root = RootHandle::open(&canonical_dir(&path)?)?;

    fs::create_dir(temp.path().join("many"))?;
    for index in 0..50_000 {
        fs::write(temp.path().join(format!(r"many\file-{index:05}.txt")), "")?;
    }
    for _ in 0..3 {
        let start = Instant::now();
        let count = read_dir(&root.scope("many", Links::Deny)?)?
            .filter(Result::is_ok)
            .count();
        println!("listed {count} files in {:?}", start.elapsed());
    }
    let start = Instant::now();
    for index in 0..1000 {
        stat(&root.scope(&format!(r"many\file-{index:05}.txt"), Links::Deny)?)?;
    }
    println!("resolved and queried 1000 files in {:?}", start.elapsed());

    // 1 GiB: all numbers below 2^28 as little-endian 32-bit integers.
    let mut expected = blake3::Hasher::new();
    let mut file = BufWriter::with_capacity(1 << 20, fs::File::create(temp.path().join("big"))?);
    let mut block = Vec::new();
    for start in (0u32..1 << 28).step_by(1 << 18) {
        block.clear();
        block.extend((start..start + (1 << 18)).flat_map(u32::to_le_bytes));
        expected.update(&block);
        file.write_all(&block)?;
    }
    file.flush()?;
    let start = Instant::now();
    let hash = hash_file(&root.scope("big", Links::Deny)?)?;
    println!("hashed 1 GiB in {:?}: {}", start.elapsed(), hash.to_hex());
    println!(
        "same as the data that was written: {}",
        hash == expected.finalize()
    );
    Ok(())
}

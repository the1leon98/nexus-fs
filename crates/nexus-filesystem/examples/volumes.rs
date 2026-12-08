//! Prints all volumes, or the volume of each path given as an argument.
//!
//! `cargo run -p nexus-filesystem --example volumes -- "D:\Projects"`

use std::error::Error;

use nexus_filesystem::{NormalizedPath, list_volumes, volume_for_path};

fn main() -> Result<(), Box<dyn Error>> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    if paths.is_empty() {
        for volume in list_volumes()? {
            println!("{volume:#?}");
        }
    }
    for path in paths {
        match volume_for_path(&NormalizedPath::parse(&path)?) {
            Ok(volume) => println!("{path}: {:?} {:?}", volume.mount_points, volume.fs_type),
            Err(error) => println!("{path}: {error}"),
        }
    }
    Ok(())
}

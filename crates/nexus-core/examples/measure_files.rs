//! Measures `files.list` through the core. Run it in release mode:
//!
//! `cargo run --release -p nexus-core --example measure_files`

use std::error::Error;
use std::fs;
use std::time::Instant;

use nexus_core::{
    ClientInfo, Core, CoreConfig, Principal, Request, RequestContext, Response, SessionId,
};
use nexus_protocol::{FileFilter, FileSort, FilesListParams, RootsAddParams, SortOrder};

#[tokio::main]
async fn main() -> Result<(), Box<dyn Error>> {
    let temp = tempfile::tempdir()?;
    let folder = temp.path().join("root");
    for (name, count) in [("5000", 5_000), ("50000", 50_000)] {
        fs::create_dir_all(folder.join(name))?;
        for index in 0..count {
            fs::write(folder.join(name).join(format!("file-{index:05}.txt")), "")?;
        }
    }
    let core = Core::start(
        CoreConfig::new("measure", temp.path().join("data")),
        nexus_core::memory_store(),
    )
    .await?;
    let context = RequestContext::new(
        Principal::UserCli,
        SessionId::new(),
        ClientInfo::new("measure", "0.0.0"),
    );
    let request = Request::RootsAdd(RootsAddParams {
        path: folder.to_str().ok_or("temp path")?.to_owned(),
        display_name: None,
    });
    let Response::RootsAdd(root) = core.handle(&context, request).await? else {
        return Err("wrong response".into());
    };

    for name in ["5000", "50000"] {
        for sort in [FileSort::Name, FileSort::Size, FileSort::Kind] {
            let mut slowest = 0.0_f64;
            for _ in 0..10 {
                let request = Request::FilesList(FilesListParams {
                    root_id: root.root_id,
                    rel_path: name.to_owned(),
                    sort,
                    order: SortOrder::Asc,
                    filter: FileFilter::default(),
                    limit: Some(1000),
                    cursor: None,
                });
                let start = Instant::now();
                core.handle(&context, request).await?;
                slowest = slowest.max(start.elapsed().as_secs_f64() * 1000.0);
            }
            println!("{name} files by {sort:?}: slowest of 10 calls {slowest:.1} ms");
        }
    }
    core.shutdown().await;
    temp.close()?;
    Ok(())
}

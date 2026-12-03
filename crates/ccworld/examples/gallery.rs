//! Writes the gallery, one GIF per animation and `README.md`, into the directory named by the
//! first argument. Run it through `make gallery`; it needs the `gallery` feature.

use std::io::{self, Write};
use std::path::PathBuf;

fn main() -> io::Result<()> {
    let Some(out) = std::env::args_os().nth(1).map(PathBuf::from) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: gallery <out-dir>",
        ));
    };
    ccworld::gallery::run(&out)?;
    writeln!(io::stderr(), "gallery: {}", out.join("README.md").display())
}

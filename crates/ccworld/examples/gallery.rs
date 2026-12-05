//! Writes the gallery, one GIF per animation and `README.md`, into the directory named by the
//! first argument. Run it through `make gallery`; it needs the `gallery` feature.
//! With `--readme <out-dir>` it writes only the pictures of the project README
//! (`make readme-media`).

use std::io::{self, Write};
use std::path::PathBuf;

fn main() -> io::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let usage = || {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: gallery [--readme] <out-dir>",
        )
    };
    match args.as_slice() {
        [flag, out] if flag == "--readme" => ccworld::gallery::run_readme(&PathBuf::from(out)),
        [out] => {
            let out = PathBuf::from(out);
            ccworld::gallery::run(&out)?;
            writeln!(io::stderr(), "gallery: {}", out.join("README.md").display())
        }
        _ => Err(usage()),
    }
}

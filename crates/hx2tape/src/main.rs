//! `hx2tape <folder>...`: translate every `.hxc` script under the folders
//! (a mod, say) into Mixtape, in place: each `x.hxc` becomes `x.tape` next to
//! it and the `.hxc` is removed. A script that doesn't translate is left as
//! it is. `--check` only reports, changing nothing.

use std::path::{Path, PathBuf};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().any(|a| a == "--check");
    let dirs: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if dirs.is_empty() {
        eprintln!("usage: hx2tape [--check] <folder>...");
        std::process::exit(2);
    }
    let (mut ok, mut failed) = (0, 0);
    for d in dirs {
        let mut files = Vec::new();
        collect(Path::new(d), &mut files);
        for p in files {
            let src = match std::fs::read(&p) {
                Ok(b) => String::from_utf8_lossy(&b).trim_start_matches('\u{feff}').to_owned(),
                Err(e) => {
                    eprintln!("{}: {e}", p.display());
                    failed += 1;
                    continue;
                }
            };
            match hx2tape::translate(&src, &p.display().to_string()) {
                Ok(tape) => {
                    ok += 1;
                    if !check {
                        let out = p.with_extension("tape");
                        if let Err(e) = std::fs::write(&out, tape).and_then(|_| std::fs::remove_file(&p)) {
                            eprintln!("{}: {e}", out.display());
                        }
                    }
                }
                Err(e) => {
                    failed += 1;
                    eprintln!("{}: stays .hxc: {e}", p.display());
                }
            }
        }
    }
    println!("{ok} translated, {failed} left as .hxc");
    if failed > 0 {
        std::process::exit(1);
    }
}

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.flatten().map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            collect(&p, out);
        } else if p.extension().is_some_and(|e| e == "hxc") {
            out.push(p);
        }
    }
}

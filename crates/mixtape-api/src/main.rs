//! `cargo run -p mixtape-api -- docs [dir]`: write the Mixtape API reference pages
//! (one per namespace) from the manifest, into `docs/api/` by default.
//! `cargo run -p mixtape-api -- help <name>`: print what the console's `help` prints.

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("docs") => {
            let dir = std::path::PathBuf::from(args.get(1).map(String::as_str).unwrap_or("docs/api"));
            if let Err(e) = std::fs::create_dir_all(&dir) {
                eprintln!("{}: {e}", dir.display());
                std::process::exit(1);
            }
            let mut index = String::from("# Mixtape API reference\n\nGenerated from `crates/mixtape-api/manifest/` by `cargo run -p mixtape-api -- docs`. Don't edit these pages by hand.\n\n");
            for ns in mixtape_api::manifest() {
                let file = if ns.namespace.is_empty() { "globals".to_owned() } else { ns.namespace.clone() };
                let path = dir.join(format!("{file}.md"));
                if let Err(e) = std::fs::write(&path, mixtape_api::markdown(ns)) {
                    eprintln!("{}: {e}", path.display());
                    std::process::exit(1);
                }
                let title = if ns.namespace.is_empty() { "Global functions".to_owned() } else { format!("`{}`", ns.namespace) };
                index.push_str(&format!("- [{title}]({file}.md): {}\n", ns.doc));
            }
            if let Err(e) = std::fs::write(dir.join("README.md"), index) {
                eprintln!("{e}");
                std::process::exit(1);
            }
            println!("wrote {} pages to {}", mixtape_api::manifest().len(), dir.display());
        }
        Some("help") => {
            let q = args[1..].join(" ");
            match mixtape_api::help(&q) {
                Some(h) => println!("{h}"),
                None => {
                    println!("no Mixtape API name `{q}`{}", mixtape_api::closest(&q).map(|c| format!(": did you mean `{c}`?")).unwrap_or_default());
                    std::process::exit(1);
                }
            }
        }
        _ => {
            eprintln!("usage: mixtape-api docs [dir] | mixtape-api help <name>");
            std::process::exit(2);
        }
    }
}

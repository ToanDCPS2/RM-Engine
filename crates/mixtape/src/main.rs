//! `mixtape <file.tape>`: run a script (its top level, then `main()` if it
//! has one). `mixtape --check <file.tape>...` only compiles.

use mixtape::{NoHost, Vm};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let check = args.iter().any(|a| a == "--check");
    let files: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();
    if files.is_empty() {
        eprintln!("usage: mixtape [--check] <file.tape>...");
        std::process::exit(2);
    }
    let mut failed = false;
    for path in files {
        let src = match std::fs::read_to_string(path) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("error: can't read {path}: {e}");
                failed = true;
                continue;
            }
        };
        let name = std::path::Path::new(path).file_name().map_or(path.clone(), |n| n.to_string_lossy().into_owned());
        let mut vm = Vm::new();
        vm.step_limit = Some(500_000_000);
        let r = if check {
            vm.compile(&name, &src).map(|_| ())
        } else {
            vm.load(&mut NoHost, &name, &src).and_then(|id| vm.call(&mut NoHost, id, "main", &[]).map(|_| ()))
        };
        if let Err(e) = r {
            eprint!("{}", e.render());
            failed = true;
        } else if check {
            println!("{name}: ok");
        }
    }
    std::process::exit(if failed { 1 } else { 0 });
}

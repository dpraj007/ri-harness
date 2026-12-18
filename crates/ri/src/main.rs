//! The `ri` program. Everything it does is in `ri_cli`.

fn main() {
    let code: i32 = ri_cli::process::main_entry();
    std::process::exit(code);
}

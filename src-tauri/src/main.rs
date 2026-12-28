// Prevents additional console window on Windows in release, DO NOT REMOVE!!
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // kubectl, helm, and the built-in client run `kuberniva cloud-token …` for a short-lived
    // token to a managed cluster; no window opens.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().is_some_and(|arg| arg == "cloud-token") {
        std::process::exit(kuberniva_lib::run_token_command(&args[1..]));
    }
    kuberniva_lib::run();
}

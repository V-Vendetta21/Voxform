#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod shell;

fn main() {
    let args: Vec<_> = std::env::args_os().collect();
    if args.len() == 3 && args[1] == "--release-microphone" {
        return voxform_app::everywhere::release_left_over(args[2].as_ref());
    }
    shell::run();
}

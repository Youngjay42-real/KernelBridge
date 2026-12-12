#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    kernelbridge_desktop_lib::run();
}

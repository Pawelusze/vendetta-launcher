#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    cobble_lib::init_bench();
    cobble_lib::run();
}

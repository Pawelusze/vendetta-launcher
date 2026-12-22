fn main() {
    println!("cargo:rerun-if-env-changed=COBBLE_MS_CLIENT_ID");
    tauri_build::build()
}

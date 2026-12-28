fn main() {
    println!("cargo:rerun-if-env-changed=TRU_CLIENT_ID");
    tauri_build::build();
}

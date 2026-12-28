fn main() {
    println!("cargo:rerun-if-env-changed=TRI_CLIENT_ID");
    tauri_build::build();
}

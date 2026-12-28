fn main() {
    println!("cargo:rerun-if-env-changed=TRI_CLIENT_ID");
    println!("cargo:rerun-if-env-changed=TRI_DISCORD_ID");
    tauri_build::build();
}

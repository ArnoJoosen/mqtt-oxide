//! Gives the Windows program its icon and version. Does nothing on other systems.

#[cfg(windows)]
fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=packaging/windows/mqttoxide.ico");
    winresource::WindowsResource::new()
        .set_icon("packaging/windows/mqttoxide.ico")
        .set("ProductName", "MQTT Oxide")
        .set("FileDescription", "MQTT Oxide")
        .compile()
}

#[cfg(not(windows))]
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
}

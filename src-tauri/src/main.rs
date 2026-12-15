// En Windows, oculta la consola en las versiones de producción.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(target_os = "linux")]
    nvidia_workaround();
    bastion_lib::run()
}

/// WebKitGTK's DMA-BUF renderer leaves the window blank (grey) with the
/// proprietary NVIDIA driver. Fall back to the shared-memory renderer when that
/// driver is loaded, unless the user already chose a value.
#[cfg(target_os = "linux")]
fn nvidia_workaround() {
    const VAR: &str = "WEBKIT_DISABLE_DMABUF_RENDERER";
    let nvidia = std::path::Path::new("/proc/driver/nvidia/version").exists();
    if nvidia && std::env::var_os(VAR).is_none() {
        // Runs before any other thread exists, so changing the environment is safe.
        std::env::set_var(VAR, "1");
    }
}

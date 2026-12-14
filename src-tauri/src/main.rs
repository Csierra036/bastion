// En Windows, oculta la consola en las versiones de producción.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    bastion_lib::run()
}

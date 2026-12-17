//! Embeds the app icon in the Windows executable. Other targets need nothing from here.

fn main() {
  println!("cargo:rerun-if-changed=../../packaging/windows/visr.ico");
  // The target, not the host, decides: this script runs on the machine doing the build.
  if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
    return;
  }
  // Without a description, Task Manager and the taskbar's jump list name the app after its file.
  winresource::WindowsResource::new()
    .set_icon("../../packaging/windows/visr.ico")
    .set("ProductName", "Visr")
    .set("FileDescription", "Visr")
    .compile()
    .expect("the Windows icon resource should compile with the toolchain's resource compiler");
}

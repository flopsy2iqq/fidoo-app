fn main() {
    // The light engine is shared with the firmware, so it is written in C.
    println!("cargo:rerun-if-changed=light");
    let parts = ["kit", "text", "nature", "space", "motion", "scenes", "games", "typing", "lamp", "light"];
    cc::Build::new()
        .files(parts.map(|n| format!("light/{n}.c")))
        .std("c11")
        // All modes share one signature, and few of them need all of it.
        .flag_if_supported("-Wno-unused-parameter")
        .compile("light");
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico").set("ProductName", "Fidoo App").set("FileDescription", "Fidoo App");
        res.compile().expect("Windows resources");
    }
}

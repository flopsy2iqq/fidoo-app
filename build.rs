/// The date of the firmware from `FIDOO_YEAR`, `FIDOO_MONTH` and `FIDOO_DAY`, for example "26-12-23".
fn firmware_date() -> String {
    const HEADER: &str = "firmware/qk61/fidoo.h";
    println!("cargo:rerun-if-changed={HEADER}");
    let text = std::fs::read_to_string(HEADER).expect(HEADER);
    let number = |name: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix("#define FIDOO_")?.strip_prefix(name));
        line.expect(name).trim().to_owned()
    };
    ["YEAR", "MONTH", "DAY"].map(number).join("-")
}

fn main() {
    println!("cargo:rustc-env=FIDOO_FIRMWARE_DATE={}", firmware_date());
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

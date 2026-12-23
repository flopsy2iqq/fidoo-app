fn main() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    #[cfg(windows)]
    {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/icon.ico").set("ProductName", "Fidoo App").set("FileDescription", "Fidoo App");
        res.compile().expect("Windows resources");
    }
}

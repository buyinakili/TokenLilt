fn main() -> std::io::Result<()> {
    println!("cargo:rerun-if-changed=Cargo.toml");
    winresource::WindowsResource::new()
        .set("ProductName", "TokenLilt")
        .set("FileDescription", "TokenLilt")
        .compile()
}

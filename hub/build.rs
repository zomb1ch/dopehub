fn main() {
    println!("cargo:rerun-if-changed=assets/dopehub.ico");
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let mut resource = winresource::WindowsResource::new();
    let icon = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("assets").join("dopehub.ico");
    // Resource compilers on Windows do not cope well with spaces/apostrophes in
    // include paths, so embed a copy from a short temp directory.
    let short_dir = std::env::temp_dir().join("dopehub-build-assets");
    let short_icon = short_dir.join("dopehub.ico");
    let icon_for_rc = std::fs::create_dir_all(&short_dir)
        .and_then(|_| std::fs::copy(&icon, &short_icon))
        .map(|_| short_icon)
        .unwrap_or(icon);
    resource.set_icon(&icon_for_rc.to_string_lossy());
    resource.set("ProductName", "DopeHub");
    resource.set("FileDescription", "DopeHub - modular application hub");
    resource.set("CompanyName", "DopeHub");
    resource.set("LegalCopyright", "MIT License");
    resource.set("OriginalFilename", "DopeHub.exe");
    resource.set("ProductVersion", env!("CARGO_PKG_VERSION"));
    resource.set("FileVersion", env!("CARGO_PKG_VERSION"));
    if let Err(error) = resource.compile() {
        // The icon is cosmetic: never block a build if a resource compiler is
        // unavailable, but keep the warning visible in the build log.
        println!("cargo:warning=Windows resources were not embedded: {error}");
    }
}

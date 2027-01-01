//! Packs the built programs into the setup. What isn't built yet is left out, and the setup says so.
use std::path::Path;

fn main() {
    let root = Path::new(&std::env::var("CARGO_MANIFEST_DIR").unwrap()).parent().unwrap().to_path_buf();
    // PCBASH_PROGRAMS: another folder with the built programs, for a quick test
    let from = std::env::var_os("PCBASH_PROGRAMS").map_or(root.join("target/release"), Into::into);
    println!("cargo:rerun-if-env-changed=PCBASH_PROGRAMS");
    let programs = ["pcbash.exe", "pcbash-service.exe", "pcbash-sandbox.exe"].map(|f| (f, from.join(f)));
    // PCBASH_SETTINGS: the settings program from somewhere else
    println!("cargo:rerun-if-env-changed=PCBASH_SETTINGS");
    let settings = std::env::var_os("PCBASH_SETTINGS").map_or(root.join("settings/target/release/pcbash-settings.exe"), Into::into);
    let more = [("pcbash-settings.exe", settings)];
    let driver = std::env::var_os("PCBASH_DRIVER").map_or(root.join("driver/target/pcbash.sys"), Into::into);
    let pack = |p: &Path| {
        println!("cargo:rerun-if-changed={}", p.display());
        p.is_file().then(|| format!("include_bytes!(r\"{}\")", p.display()))
    };
    println!("cargo:rerun-if-env-changed=PCBASH_DRIVER");
    let mut t = String::from("pub const PROGRAMS: &[(&str, &[u8])] = &[");
    for (name, p) in programs.iter().chain(&more) {
        if let Some(b) = pack(p) {
            t += &format!("(\"{name}\", {b}),\n");
        }
    }
    t += "];\npub const DRIVER: Option<&[u8]> = ";
    t += &pack(&driver).map_or("None".into(), |b| format!("Some({b})"));
    t += ";\n";
    std::fs::write(Path::new(&std::env::var("OUT_DIR").unwrap()).join("files.rs"), t).unwrap();

    let mut r = winresource::WindowsResource::new();
    r.set("ProductName", "Siyaji").set("FileDescription", "Siyaji setup").set("CompanyName", "Siyaji contributors");
    let icon = root.join("design/icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    if icon.is_file() {
        r.set_icon(&icon.to_string_lossy());
    }
    // "asInvoker": it asks for administrator rights itself, once, and Windows doesn't guess from the name "setup"
    r.set_manifest(r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
</assembly>"#);
    r.compile().expect("the Windows resources");
}

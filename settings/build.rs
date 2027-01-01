//! The program's file details, its icon, and what Windows must know: same theme for the dialogs, sharp at every scaling, no administrator.
#[path = "src/raster.rs"]
#[allow(dead_code)]
mod raster;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=src/raster.rs");
    let ico = std::path::Path::new(&std::env::var("OUT_DIR").unwrap()).join("pcbash.ico");
    std::fs::write(&ico, raster::ico()).expect("the icon");
    let mut r = winresource::WindowsResource::new();
    r.set_icon(ico.to_str().unwrap()).set("ProductName", "Siyaji").set("FileDescription", "Siyaji").set("CompanyName", "Siyaji contributors");
    r.set_manifest(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>"#,
    );
    r.compile().expect("the Windows resources");
}

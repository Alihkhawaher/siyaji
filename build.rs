fn main() {
    if std::env::var("CARGO_CFG_WINDOWS").is_err() {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set("ProductName", "Siyaji").set("FileDescription", "Siyaji").set("CompanyName", "Siyaji contributors");
    // Only said when it is there: Cargo builds everything again each time for a file that is missing. Without these lines it looks at all files
    // of the project, so it also notices when the icon comes.
    if std::path::Path::new("design/icon.ico").is_file() {
        println!("cargo:rerun-if-changed=build.rs");
        println!("cargo:rerun-if-changed=design/icon.ico");
        r.set_icon("design/icon.ico");
    }
    // version 6 of the common controls: the Accept window is a TaskDialog
    r.set_manifest(
        r#"<assembly xmlns="urn:schemas-microsoft-com:asm.v1" manifestVersion="1.0">
<dependency><dependentAssembly><assemblyIdentity type="win32" name="Microsoft.Windows.Common-Controls" version="6.0.0.0" processorArchitecture="*" publicKeyToken="6595b64144ccf1df" language="*"/></dependentAssembly></dependency>
<trustInfo xmlns="urn:schemas-microsoft-com:asm.v3"><security><requestedPrivileges><requestedExecutionLevel level="asInvoker" uiAccess="false"/></requestedPrivileges></security></trustInfo>
<application xmlns="urn:schemas-microsoft-com:asm.v3"><windowsSettings><dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2</dpiAwareness></windowsSettings></application>
</assembly>"#,
    );
    r.compile().expect("the Windows resources");
}

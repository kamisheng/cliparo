use super::*;
use serde_json::{Value, json};
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tauri_plugin_updater::Error;

fn app() -> tauri::App<MockRuntime> {
    let mut ctx = mock_context(noop_assets());
    let config: Value = serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
    let updater = config["plugins"]["updater"].clone();
    assert_eq!(updater["requireSignedVersion"], true);
    ctx.config_mut().plugins.0.insert("updater".into(), updater);
    ctx.package_info_mut().version = "0.4.0".parse().unwrap();
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(ctx)
        .unwrap()
}

fn release(version: &str) -> Value {
    json!({
        "version": version,
        "url": format!("{RELEASES}v{version}/Cliparo_aarch64.app.tar.gz"),
        "signature": "invalid",
    })
}

#[test]
fn only_newer_stable_releases_from_this_repository_are_offered() {
    let app = app();
    let updater = builder(app.handle()).build().unwrap();
    for version in ["0.3.9", "0.4.0", "0.5.0-rc.1", "0.5.0+local"] {
        assert!(updater.restore_update(release(version)).unwrap().is_none());
    }
    let update = updater.restore_update(release("0.5.0")).unwrap().unwrap();
    use tauri::utils::config::BundleType::{App, Msi, Nsis};
    let mac = update.download_url.as_str();
    let exe = format!("{RELEASES}v0.5.0/Cliparo_0.5.0_x64-setup.exe");
    let msi = format!("{RELEASES}v0.5.0/Cliparo_0.5.0_x64_en-US.msi");
    assert!(valid_asset(mac, "0.5.0", Some(App)));
    assert!(valid_asset(&exe, "0.5.0", Some(Nsis)));
    assert!(valid_asset(&msi, "0.5.0", Some(Msi)));
    assert!(!valid_asset(mac, "0.6.0", Some(App)));
    assert!(!valid_asset(&exe, "0.5.0", Some(Msi)));
    assert!(!valid_asset(&msi, "0.5.0", Some(Nsis)));
    assert!(!valid_asset(mac, "0.5.0", None));
    assert!(!valid_asset(
        "https://example.com/Cliparo_aarch64.app.tar.gz",
        "0.5.0",
        Some(App)
    ));
    assert!(!valid_asset(
        &format!("{RELEASES}v0.5.0/Cliparo/other.msi"),
        "0.5.0",
        Some(Msi)
    ));
    assert!(!valid_asset(
        &format!("{RELEASES}v0.5.0/Cliparo.dmg"),
        "0.5.0",
        Some(App)
    ));
    assert!(update.verify(b"unsigned").is_err());
}

#[test]
fn stale_or_repeated_clicks_cannot_start_another_install() {
    let app = app();
    let updater = builder(app.handle()).build().unwrap();
    let mut pending = Pending {
        candidate: updater.restore_update(release("0.5.0")).unwrap(),
        ..Default::default()
    };
    assert!(pending.begin("0.4.1").is_none());
    assert!(pending.begin("0.5.0").is_some());
    assert!(pending.busy());
    assert!(pending.begin("0.5.0").is_none());
    assert_eq!(progress(10, None), None);
    assert_eq!(progress(10, Some(0)), None);
    assert_eq!(progress(42, Some(100)), Some(42));
    assert_eq!(progress(123, Some(100)), Some(100));
}

#[cfg(debug_assertions)]
#[test]
fn unavailable_download_does_not_produce_an_installer() {
    use std::io::{Read, Write};
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let mut metadata = release("0.5.0");
    metadata["url"] = json!(format!("http://{}/package", server.local_addr().unwrap()));
    let app = app();
    let endpoint = format!("http://{}/latest.json", server.local_addr().unwrap());
    let updater = builder(app.handle())
        .no_proxy()
        .endpoints(vec![endpoint.parse().unwrap()])
        .unwrap()
        .build()
        .unwrap();
    let response = std::thread::spawn(move || {
        let body = metadata.to_string();
        for (status, content) in [("200 OK", body.as_str()), ("503 Unavailable", "")] {
            let (mut socket, _) = server.accept().unwrap();
            let size = socket.read(&mut [0; 1024]).unwrap();
            assert!(size > 0);
            write!(
                socket,
                "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{content}",
                content.len()
            )
            .unwrap();
        }
    });
    let update = tauri::async_runtime::block_on(updater.check())
        .unwrap()
        .unwrap();
    let result = tauri::async_runtime::block_on(update.download(|_, _| {}, || {}));
    assert!(matches!(result, Err(Error::Network(_))));
    response.join().unwrap();
}

// 发布后使用与应用相同的检查、下载和验签路径，不启动安装器。
#[test]
#[ignore = "requires the current stable release on GitHub"]
fn published_update() {
    let app = app();
    let updater = builder(app.handle()).build().unwrap();
    let update = tauri::async_runtime::block_on(updater.check())
        .unwrap()
        .unwrap();
    assert_eq!(update.version, env!("CARGO_PKG_VERSION"));
    let installer = tauri::utils::platform::bundle_type();
    #[cfg(target_os = "windows")]
    let installer = installer.or(Some(tauri::utils::config::BundleType::Nsis));
    assert!(valid_asset(
        update.download_url.as_str(),
        &update.version,
        installer
    ));
    let bytes = tauri::async_runtime::block_on(update.download(|_, _| {}, || {})).unwrap();
    assert!(!bytes.is_empty());
}

// 发版流水线传入已签名的包，测试只在自己的临时目录中替换应用。
#[test]
#[ignore = "requires a signed release artifact"]
fn signed_release_package() {
    use std::{fs, path::PathBuf};
    let path = PathBuf::from(std::env::var_os("CLIPARO_TEST_PACKAGE").unwrap());
    let bytes = fs::read(&path).unwrap();
    let signature = fs::read_to_string(path.with_added_extension("sig")).unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let app = app();
    let mut metadata = release(version);
    metadata["signature"] = json!(signature.trim());
    let work = std::env::temp_dir().join(format!("cliparo-test-{}", std::process::id()));
    fs::create_dir(&work).unwrap();
    let bundle = work.join("Cliparo.app");
    let executable = bundle.join("Contents/MacOS/cliparo");
    fs::create_dir_all(executable.parent().unwrap()).unwrap();
    fs::write(&executable, "previous").unwrap();
    let updater = app
        .updater_builder()
        .executable_path(executable.clone())
        .build()
        .unwrap();
    let update = updater.restore_update(metadata.clone()).unwrap().unwrap();
    update.verify(&bytes).unwrap();
    metadata["version"] = json!("999.0.0");
    let mismatched = updater.restore_update(metadata).unwrap().unwrap();
    assert!(matches!(
        mismatched.verify(&bytes),
        Err(Error::SignedVersionMismatch { .. })
    ));
    assert!(update.install(&bytes[..bytes.len() / 2]).is_err());
    assert_eq!(fs::read(&executable).unwrap(), b"previous");
    #[cfg(target_os = "macos")]
    if path.to_string_lossy().ends_with(".app.tar.gz") {
        update.install(bytes).unwrap();
        assert!(fs::metadata(&executable).unwrap().len() > 1024);
        assert!(
            std::process::Command::new("codesign")
                .args(["--verify", "--deep", "--strict"])
                .arg(&bundle)
                .status()
                .unwrap()
                .success()
        );
    }
    fs::remove_dir_all(work).unwrap();
}

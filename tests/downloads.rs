#[path = "common/source_api.rs"]
mod source_api;
use katran::{
    Command, Request, Service,
    downloads::{DownloadsScanner, Trash, recycle_original},
    settings::Settings,
};
use std::{cell::RefCell, fs, path::Path};
fn call(api: &mut Service, command: Command) -> serde_json::Value {
    let reply = api.execute(Request {
        api_version: 1,
        request_id: "downloads-test".into(),
        command,
    });
    assert_eq!(reply["ok"], true, "{reply}");
    reply["result"].clone()
}
#[test]
fn every_regular_file_type_including_empty_files_is_stable_and_temporary_files_are_skipped() {
    let root = tempfile::tempdir().unwrap();
    fs::create_dir(root.path().join("nested")).unwrap();
    for name in ["a.pdf", "b.exe", "nested/README", "empty.zip", "image.png"] {
        fs::write(root.path().join(name), b"").unwrap();
    }
    for name in [
        "pending.CRDownload",
        "a.part",
        "b.partial",
        "c.tmp",
        "d.download",
    ] {
        fs::write(root.path().join(name), b"pending").unwrap();
    }
    let mut scanner = DownloadsScanner::default();
    assert!(scanner.scan(root.path()).unwrap().is_empty());
    assert_eq!(scanner.scan(root.path()).unwrap().len(), 5);
    assert!(scanner.scan(root.path()).unwrap().is_empty());
    fs::write(root.path().join("a.pdf"), b"synthetic revision").unwrap();
    assert!(scanner.scan(root.path()).unwrap().is_empty());
    assert_eq!(
        scanner.scan(root.path()).unwrap(),
        vec![root.path().join("a.pdf").canonicalize().unwrap()]
    );
}
#[test]
fn scan_ingests_through_api_and_receipts_survive_restart() {
    let shelf = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("synthetic.pdf"), b"synthetic PDF bytes").unwrap();
    let mut api = Service::open(shelf.path(), 100_000).unwrap();
    let mut settings = Settings::defaults(100_000);
    settings.downloads_folder = Some(folder.path().to_owned());
    settings.downloads_enabled = true;
    call(&mut api, Command::SetSettings { settings });
    let original = folder.path().join("synthetic.pdf");
    let event = source_api::wait_event(
        &mut api,
        katran::source_policy::SourceId::Downloads,
        &original,
    );
    assert_eq!(event["source"], "downloads");
    let id = event["id"].as_i64().unwrap();
    drop(api);
    let mut api = Service::open(shelf.path(), 100_000).unwrap();
    assert!(source_api::settle(&mut api, katran::source_policy::SourceId::Downloads).is_empty());
    assert_eq!(call(&mut api, Command::Get { id })["id"], id);
    assert_eq!(
        fs::read(folder.path().join("synthetic.pdf")).unwrap(),
        b"synthetic PDF bytes"
    );
}
struct FakeTrash(RefCell<Vec<std::path::PathBuf>>);
impl Trash for FakeTrash {
    fn recycle(&self, path: &Path) -> katran::api::Result<()> {
        self.0.borrow_mut().push(path.to_owned());
        Ok(())
    }
}
struct RemovingTrash;
impl Trash for RemovingTrash {
    fn recycle(&self, path: &Path) -> katran::api::Result<()> {
        fs::remove_file(path)?;
        Ok(())
    }
}

#[test]
fn recycled_download_can_return_with_identical_bytes_even_after_restart() {
    use katran::{interaction::ShelfTab, source_policy::SourceId};
    let shelf = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("again.pdf");
    let bytes = b"identical download";
    fs::write(&path, bytes).unwrap();
    let mut api = Service::open(shelf.path(), 100_000).unwrap();
    api.set_trash(Box::new(RemovingTrash));
    let mut settings = Settings::defaults(100_000);
    settings.downloads_folder = Some(folder.path().into());
    settings.downloads_enabled = true;
    call(&mut api, Command::SetSettings { settings });
    let first = source_api::wait_event(&mut api, SourceId::Downloads, &path);
    let first_id = first["id"].as_i64().unwrap();
    let result = call(
        &mut api,
        Command::DeleteSelection {
            ids: vec![first_id],
            confirmed: false,
        },
    );
    assert_eq!(result["deleted"], 1, "{result}");
    assert!(!path.exists());
    fs::write(&path, bytes).unwrap();
    let second = source_api::wait_event(&mut api, SourceId::Downloads, &path);
    let second_id = second["id"].as_i64().unwrap();
    assert_ne!(first_id, second_id);
    call(
        &mut api,
        Command::SetTab {
            tab: ShelfTab::Downloads,
        },
    );
    let listing = call(
        &mut api,
        Command::BrowseShelf {
            query: String::new(),
            limit: 20,
            after_id: None,
        },
    );
    assert!(
        listing["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|event| event["id"] == second_id)
    );
    assert!(source_api::settle(&mut api, SourceId::Downloads).is_empty());

    let result = call(
        &mut api,
        Command::DeleteSelection {
            ids: vec![second_id],
            confirmed: false,
        },
    );
    assert_eq!(result["deleted"], 1, "{result}");
    drop(api);
    // Simulates profiles left with the old durable receipt and no event.
    fs::write(&path, bytes).unwrap();
    let mut api = Service::open(shelf.path(), 100_000).unwrap();
    let third = source_api::wait_event(&mut api, SourceId::Downloads, &path);
    assert_ne!(third["id"].as_i64().unwrap(), second_id);
    assert!(source_api::settle(&mut api, SourceId::Downloads).is_empty());
}
#[test]
fn recycling_checks_revision_and_containment_before_injected_boundary() {
    let shelf = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let path = folder.path().join("synthetic.bin");
    fs::write(&path, b"synthetic").unwrap();
    let mut api = Service::open(shelf.path(), 100_000).unwrap();
    let mut settings = Settings::defaults(100_000);
    settings.downloads_folder = Some(folder.path().into());
    settings.downloads_enabled = true;
    call(&mut api, Command::SetSettings { settings });
    let value = source_api::wait_event(&mut api, katran::source_policy::SourceId::Downloads, &path);
    let mut event: katran::Event = serde_json::from_value(value).unwrap();
    let trash = FakeTrash(RefCell::new(vec![]));
    assert!(!recycle_original(&event, folder.path(), &trash).unwrap());
    assert_eq!(trash.0.borrow().len(), 1);
    assert!(path.is_file());
    assert!(recycle_original(&event, outside.path(), &trash).is_err());
    fs::write(&path, b"changed synthetic bytes").unwrap();
    assert_eq!(
        recycle_original(&event, folder.path(), &trash)
            .unwrap_err()
            .code,
        "stale_selection"
    );
    event.source = "clipboard".into();
    assert!(recycle_original(&event, folder.path(), &trash).is_err());
    assert_eq!(trash.0.borrow().len(), 1);
}

#[cfg(windows)]
#[test]
#[ignore = "Native Shell smoke: run explicitly outside sandbox on disposable data"]
fn native_windows_recycles_canonicalized_download_through_api() {
    let shelf = tempfile::tempdir().unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("synthetic-recycle-Катран.txt");
    fs::write(&path, b"synthetic recycle regression only").unwrap();
    let mut api = Service::open(shelf.path(), 100_000).unwrap();
    let mut settings = Settings::defaults(100_000);
    settings.downloads_folder = Some(folder.path().into());
    call(&mut api, Command::SetSettings { settings });
    let event = source_api::wait_event(&mut api, katran::source_policy::SourceId::Downloads, &path);
    let id = event["id"].as_i64().unwrap();
    let reply = call(
        &mut api,
        Command::DeleteSelection {
            ids: vec![id],
            confirmed: false,
        },
    );
    assert_eq!(reply["deleted"], 1, "{reply}");
    assert!(!path.exists());
}

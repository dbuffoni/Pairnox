//! SC-411: a symlink member must not redirect a later member outside the
//! folder the archive is extracted into (zip-slip through a symlink).
//! Result recorded on the card: verified, not exploitable by this route (the
//! archive index lists no children below a symlink member); kept as a
//! regression test.
#![cfg(unix)]

use std::io::Write;
use std::path::Path;
use std::sync::Arc;

use pnxr_archive::register_archive_providers;
use pnxr_ops::{ConflictPolicy, ExecuteOptions, Executor, PlanOptions, plan_copy};
use pnxr_vfs::{ProviderRegistry, VfsPath, collect_listing};

fn registry() -> Arc<ProviderRegistry> {
    let mut registry = pnxr_providers::default_registry();
    register_archive_providers(&mut registry);
    Arc::new(registry)
}

fn tar_with(path: &Path, link_target: &str) {
    let mut builder = tar::Builder::new(std::fs::File::create(path).unwrap());
    let mut link = tar::Header::new_gnu();
    link.set_entry_type(tar::EntryType::Symlink);
    link.set_size(0);
    link.set_mode(0o777);
    builder.append_link(&mut link, "link", link_target).unwrap();
    let mut file = tar::Header::new_gnu();
    file.set_size(4);
    file.set_mode(0o644);
    builder.append_data(&mut file, "link/escaped.txt", &b"evil"[..]).unwrap();
    builder.finish().unwrap();
}

fn zip_with(path: &Path, link_target: &str) {
    let mut writer = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    writer.add_symlink("link", link_target, options).unwrap();
    writer.start_file("link/escaped.txt", options).unwrap();
    writer.write_all(b"evil").unwrap();
    writer.finish().unwrap();
}

async fn extract(registry: &Arc<ProviderRegistry>, archive: &Path, target: &Path) {
    let root = pnxr_archive::archive_root(&VfsPath::from_local(archive).unwrap()).unwrap();
    let provider = registry.provider_for(&root).await.unwrap();
    let members: Vec<VfsPath> = collect_listing(provider.as_ref(), &root)
        .await
        .unwrap()
        .into_iter()
        .map(|e| root.join(&e.name))
        .collect();
    std::fs::create_dir_all(target).unwrap();
    let to = VfsPath::from_local(target).unwrap();
    let plan = plan_copy(registry, &members, &to, PlanOptions::default()).await.unwrap();
    let options = ExecuteOptions { conflict: ConflictPolicy::Overwrite, ..Default::default() };
    // Failures are fine (the point is that nothing escapes); panics are not.
    let report = Executor::new(registry.clone(), options).run(&plan).await.unwrap();
    assert!(report.failed.is_empty(), "{:?}", report.failed);
    // The link itself is recreated (harmless); a member below it is not
    // reachable through the archive index, so nothing is written through it.
    assert!(target.join("link").is_symlink());
}

async fn check(make: fn(&Path, &str), name: &str, absolute: bool) {
    let dir = tempfile::tempdir().unwrap();
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).unwrap();
    let target = dir.path().join("deep/target");
    let link_target = if absolute { outside.display().to_string() } else { "../../outside".into() };
    let archive = dir.path().join(name);
    make(&archive, &link_target);
    extract(&registry(), &archive, &target).await;
    let leaked: Vec<_> = std::fs::read_dir(&outside).unwrap().flatten().collect();
    assert!(leaked.is_empty(), "{name} (absolute: {absolute}): files escaped to {leaked:?}");
}

#[tokio::test]
async fn tar_symlink_cannot_redirect_later_members() {
    check(tar_with, "evil.tar", true).await;
    check(tar_with, "evil2.tar", false).await;
}

#[tokio::test]
async fn zip_symlink_cannot_redirect_later_members() {
    check(zip_with, "evil.zip", true).await;
    check(zip_with, "evil2.zip", false).await;
}

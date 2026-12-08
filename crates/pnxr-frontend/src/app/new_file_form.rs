//! Writing a new file.

use super::*;

/// Writes `data` to the file `path`, which must not exist.
pub(super) async fn write_new_file(
    registry: &pnxr_vfs::ProviderRegistry,
    path: &VfsPath,
    data: &[u8],
) -> pnxr_vfs::Result<()> {
    use tokio::io::AsyncWriteExt;
    let provider = registry.provider_for(path).await?;
    let mut sink = provider.write(path, pnxr_vfs::WriteOptions::create_new()).await?;
    sink.write_all(data).await.map_err(|e| pnxr_vfs::VfsError::from_io(path, e))?;
    sink.shutdown().await.map_err(|e| pnxr_vfs::VfsError::from_io(path, e))?;
    Ok(())
}

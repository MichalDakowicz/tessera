use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::*;

const FILE_CHANGES: FILE_NOTIFY_CHANGE =
    FILE_NOTIFY_CHANGE(FILE_NOTIFY_CHANGE_LAST_WRITE.0 | FILE_NOTIFY_CHANGE_FILE_NAME.0);

fn wide_path(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
}

struct Notification(HANDLE);

impl Notification {
    fn open(path: &[u16], changes: FILE_NOTIFY_CHANGE) -> Option<Self> {
        // SAFETY: path comes from wide_path and is NUL-terminated. Self owns the returned handle.
        unsafe { FindFirstChangeNotificationW(PCWSTR(path.as_ptr()), false, changes).ok().map(Self) }
    }

    fn rearm(&self) -> bool {
        // SAFETY: Self owns a live change notification handle.
        unsafe { FindNextChangeNotification(self.0).is_ok() }
    }
}

impl Drop for Notification {
    fn drop(&mut self) {
        // SAFETY: Self owns this change notification handle and closes it once.
        unsafe {
            let _ = FindCloseChangeNotification(self.0);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DirectoryId {
    Full(u64, [u8; 16]),
    Legacy(u32, u32, u32),
}

impl DirectoryId {
    fn read(path: &[u16]) -> Option<Self> {
        // SAFETY: path comes from wide_path. The buffers are sized for the specified
        // information classes. The temporary directory handle is closed before returning.
        unsafe {
            let dir = CreateFileW(
                PCWSTR(path.as_ptr()),
                FILE_READ_ATTRIBUTES.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS,
                None,
            )
            .ok()?;
            let mut id = FILE_ID_INFO::default();
            let result = if GetFileInformationByHandleEx(
                dir,
                FileIdInfo,
                std::ptr::from_mut(&mut id).cast(),
                std::mem::size_of::<FILE_ID_INFO>() as u32,
            )
            .is_ok()
            {
                Some(Self::Full(id.VolumeSerialNumber, id.FileId.Identifier))
            } else {
                let mut info = BY_HANDLE_FILE_INFORMATION::default();
                GetFileInformationByHandle(dir, &mut info)
                    .ok()
                    .map(|()| Self::Legacy(info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow))
            };
            let _ = CloseHandle(dir);
            result
        }
    }
}

pub(super) struct Change {
    pub(super) changed: bool,
    pub(super) armed: bool,
}

pub(super) struct FolderWatch {
    path: Vec<u16>,
    id: DirectoryId,
    parent: Notification,
    files: Notification,
}

impl FolderWatch {
    pub(super) fn open(path: &Path) -> Option<Self> {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
        // The parent watch sees folder deletion and replacement, which the files watch cannot report.
        let parent = Notification::open(&wide_path(parent), FILE_NOTIFY_CHANGE_DIR_NAME)?;
        let path = wide_path(path);
        let id = DirectoryId::read(&path)?;
        let files = Self::open_files(&path, id)?;
        Some(Self { path, id, parent, files })
    }

    pub(super) fn handles(&self) -> [HANDLE; 2] {
        [self.parent.0, self.files.0]
    }

    pub(super) fn rearm(&mut self, fired: HANDLE) -> Change {
        if fired != self.parent.0 {
            return Change { changed: true, armed: self.files.rearm() };
        }

        let parent_armed = self.parent.rearm();
        let id = DirectoryId::read(&self.path);
        if id == Some(self.id) {
            return Change { changed: false, armed: parent_armed };
        }
        if parent_armed {
            if let Some((id, files)) = id.and_then(|id| Self::open_files(&self.path, id).map(|files| (id, files))) {
                self.id = id;
                self.files = files;
                return Change { changed: true, armed: true };
            }
        }
        Change { changed: true, armed: false }
    }

    fn open_files(path: &[u16], id: DirectoryId) -> Option<Notification> {
        let files = Notification::open(path, FILE_CHANGES)?;
        // If the path was replaced while installing the watch, retry with its new identity.
        (DirectoryId::read(path) == Some(id)).then_some(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, path::PathBuf, time::SystemTime};
    use windows::Win32::Foundation::WAIT_OBJECT_0;
    use windows::Win32::System::Threading::WaitForSingleObject;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos();
            let path = std::env::temp_dir().join(format!("tessera-watch-{}-{stamp}", std::process::id()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn receive(watch: &mut FolderWatch, handle: HANDLE) -> Change {
        // SAFETY: the watch owns both handles throughout this bounded wait.
        assert_eq!(unsafe { WaitForSingleObject(handle, 2_000) }, WAIT_OBJECT_0);
        watch.rearm(handle)
    }

    #[test]
    fn ignores_siblings_and_follows_folder_replacement_and_recreation() {
        let root = TempDir::new();
        let path = root.0.join("watched");
        assert!(FolderWatch::open(&path).is_none());
        fs::create_dir(&path).unwrap();
        let mut watch = FolderWatch::open(&path).unwrap();
        let [parent, files] = watch.handles();

        fs::create_dir(root.0.join("sibling")).unwrap();
        let change = receive(&mut watch, parent);
        assert!(change.armed && !change.changed);
        assert_eq!(watch.handles()[1], files);

        fs::rename(&path, root.0.join("old")).unwrap();
        fs::create_dir(&path).unwrap();
        let change = receive(&mut watch, parent);
        assert!(change.armed && change.changed);
        let files = watch.handles()[1];
        fs::write(path.join("config.json"), "{}").unwrap();
        let change = receive(&mut watch, files);
        assert!(change.armed && change.changed);

        fs::remove_dir_all(&path).unwrap();
        let change = receive(&mut watch, parent);
        assert!(!change.armed && change.changed);
        drop(watch);
        assert!(FolderWatch::open(&path).is_none());

        fs::create_dir(&path).unwrap();
        let mut watch = FolderWatch::open(&path).unwrap();
        let [_, files] = watch.handles();
        fs::write(path.join("config.json"), "{}").unwrap();
        let change = receive(&mut watch, files);
        assert!(change.armed && change.changed);
    }
}

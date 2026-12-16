// Opens files and folders with the desktop shell.
//
// On Windows the shell is addressed through item ID lists built from the exact path, never through
// a command line. A plain path such as "...\Downloads\Ferrocut" would otherwise be resolved with
// PATHEXT and launch a sibling "Ferrocut.exe" instead of opening the folder.

use std::path::{Path, PathBuf};

// Shows the file selected in its folder; falls back to opening the folder
pub fn reveal(file: &Path) {
    let file = clean(file);
    if !file.exists() {
        if let Some(dir) = file.parent() {
            open_dir(dir);
        }
        return;
    }
    imp::reveal(file);
}

pub fn open_dir(dir: &Path) {
    let dir = clean(dir);
    let _ = std::fs::create_dir_all(&dir);
    imp::open(dir);
}

// Opens a file with its associated application
pub fn open_file(file: &Path) {
    imp::open(clean(file));
}

// Absolute path without the \\?\ prefix that canonicalize() adds on Windows
fn clean(p: &Path) -> PathBuf {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    #[cfg(windows)]
    {
        let s = abs.to_string_lossy();
        if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
            return PathBuf::from(format!(r"\\{rest}"));
        }
        if let Some(rest) = s.strip_prefix(r"\\?\") {
            return PathBuf::from(rest);
        }
    }
    abs
}

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    const COINIT_APARTMENTTHREADED: u32 = 0x2;
    const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
    const SEE_MASK_IDLIST: u32 = 0x4;
    const SEE_MASK_NOASYNC: u32 = 0x100;
    const SEE_MASK_FLAG_NO_UI: u32 = 0x400;
    const SW_SHOWNORMAL: i32 = 1;

    #[cfg_attr(not(target_arch = "x86"), repr(C))]
    #[cfg_attr(target_arch = "x86", repr(C, packed(1)))]
    #[allow(non_snake_case)]
    struct ShellExecuteInfoW {
        cbSize: u32,
        fMask: u32,
        hwnd: isize,
        lpVerb: *const u16,
        lpFile: *const u16,
        lpParameters: *const u16,
        lpDirectory: *const u16,
        nShow: i32,
        hInstApp: isize,
        lpIDList: *mut c_void,
        lpClass: *const u16,
        hkeyClass: isize,
        dwHotKey: u32,
        hIconOrMonitor: isize,
        hProcess: isize,
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn ILCreateFromPathW(path: *const u16) -> *mut c_void;
        fn ILFree(pidl: *mut c_void);
        fn SHOpenFolderAndSelectItems(folder: *const c_void, count: u32, items: *const *const c_void, flags: u32) -> i32;
        fn ShellExecuteExW(info: *mut ShellExecuteInfoW) -> i32;
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *const c_void, coinit: u32) -> i32;
        fn CoUninitialize();
    }

    fn wide(p: &Path) -> Vec<u16> {
        p.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    // Shell calls can block on slow drives or network shares, so they run off the UI thread
    fn on_shell_thread(f: impl FnOnce() -> bool + Send + 'static, fallback: impl FnOnce() + Send + 'static) {
        let _ = std::thread::Builder::new().name("ferrocut-shell".into()).spawn(move || {
            let hr = unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            let ok = f();
            if hr >= 0 {
                unsafe { CoUninitialize() };
            }
            if !ok {
                fallback();
            }
        });
    }

    fn explorer(arg: String) {
        let root = std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into());
        let exe = Path::new(&root).join("explorer.exe");
        use std::os::windows::process::CommandExt;
        let _ = std::process::Command::new(exe).raw_arg(arg).spawn();
    }

    pub fn reveal(file: PathBuf) {
        let fallback_path = file.clone();
        on_shell_thread(
            move || unsafe {
                let w = wide(&file);
                let pidl = ILCreateFromPathW(w.as_ptr());
                if pidl.is_null() {
                    return false;
                }
                let hr = SHOpenFolderAndSelectItems(pidl, 0, std::ptr::null(), 0);
                ILFree(pidl);
                hr >= 0
            },
            move || explorer(format!("/select,\"{}\"", fallback_path.display())),
        );
    }

    pub fn open(path: PathBuf) {
        let fallback_path = path.clone();
        on_shell_thread(
            move || unsafe {
                let w = wide(&path);
                let pidl = ILCreateFromPathW(w.as_ptr());
                if pidl.is_null() {
                    return false;
                }
                let mut info: ShellExecuteInfoW = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<ShellExecuteInfoW>() as u32;
                info.fMask = SEE_MASK_IDLIST | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI;
                info.lpIDList = pidl;
                info.nShow = SW_SHOWNORMAL;
                let ok = ShellExecuteExW(&mut info) != 0;
                ILFree(pidl);
                ok
            },
            move || explorer(format!("\"{}\"", fallback_path.display())),
        );
    }
}

#[cfg(not(windows))]
mod imp {
    use std::path::PathBuf;

    pub fn reveal(file: PathBuf) {
        #[cfg(target_os = "macos")]
        {
            if std::process::Command::new("/usr/bin/open").arg("-R").arg(&file).spawn().is_ok() {
                return;
            }
        }
        if let Some(dir) = file.parent() {
            let _ = open::that_detached(dir);
        }
    }

    pub fn open(path: PathBuf) {
        let _ = open::that_detached(path);
    }
}

#[cfg(test)]
mod tests {
    #[cfg(windows)]
    #[test]
    fn strips_verbatim_prefix() {
        use std::path::Path;
        assert_eq!(super::clean(Path::new(r"\\?\C:\a\b.mp4")), Path::new(r"C:\a\b.mp4"));
        assert_eq!(super::clean(Path::new(r"\\?\UNC\srv\share\x")), Path::new(r"\\srv\share\x"));
    }
}

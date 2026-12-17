//! Puts this program in place as the user's screensaver, and takes it out
//! again: what `scripts/install.ps1` and `uninstall.ps1` do, for the button in
//! the settings window. Per user, no admin.
//!
//! The folder, the program to copy and the registry are all passed in, so the
//! tests never touch the real install.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const SAVER: &str = "SCRNSAVE.EXE";
const ACTIVE: &str = "ScreenSaveActive";
const TIMEOUT: &str = "ScreenSaveTimeOut";
/// Seconds of idle time, given only when Windows has none: the saver would
/// otherwise never start.
const DEFAULT_TIMEOUT: u32 = 600;

/// The string values of the key that holds the screensaver setting.
pub trait Registry {
    fn get(&self, name: &str) -> Option<String>;
    fn set(&self, name: &str, value: &str) -> io::Result<()>;
    /// Removing a value that is not there is not an error.
    fn remove(&self, name: &str) -> io::Result<()>;
    /// Tells Windows that the screensaver setting changed, and the idle time
    /// in seconds if that was set too.
    fn notify(&self, _new_timeout: Option<u32>) {}
}

/// How this program stands as the user's screensaver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NotInstalled,
    /// Installed, selected, and the same file as this one.
    Current,
    /// Installed and selected, but not the same file as this one.
    Different,
}

/// What uninstalling left behind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Removed {
    Clean,
    /// This program is running from the installed file, which Windows cannot
    /// delete yet. It was moved aside to this path.
    Leftover(PathBuf),
}

pub struct Installer {
    dir: PathBuf,
    source: PathBuf,
    registry: Box<dyn Registry>,
}

impl Installer {
    pub fn new(dir: PathBuf, source: PathBuf, registry: Box<dyn Registry>) -> Self {
        Installer { dir, source, registry }
    }

    /// The installed screensaver file.
    pub fn target(&self) -> PathBuf {
        self.dir.join("aursavr.scr")
    }

    pub fn state(&self) -> State {
        let installed = self.target().is_file()
            && self.selected()
            && self.registry.get(ACTIVE).as_deref() == Some("1");
        if !installed {
            State::NotInstalled
        } else if same_contents(&self.source, &self.target()) {
            State::Current
        } else {
            State::Different
        }
    }

    /// There is something to uninstall.
    pub fn removable(&self) -> bool {
        self.target().is_file() || self.selected()
    }

    /// The idle time before the screensaver starts, in whole minutes.
    pub fn idle_minutes(&self) -> Option<u32> {
        let seconds: u32 = self.registry.get(TIMEOUT)?.trim().parse().ok()?;
        (seconds > 0).then(|| (seconds / 60).max(1))
    }

    /// Copies this program into place and selects it as the screensaver.
    pub fn install(&mut self) -> io::Result<()> {
        let target = self.target();
        if !same_file(&self.source, &target) {
            // Read and written, not copied: a new file does not take over the
            // browser's "downloaded" mark, as a file from any installer would not.
            let program = fs::read(&self.source)?;
            fs::create_dir_all(&self.dir)?;
            let fresh = self.dir.join("aursavr.new");
            if let Err(e) = fs::write(&fresh, program).and_then(|()| fs::rename(&fresh, &target)) {
                let _ = fs::remove_file(&fresh);
                return Err(e);
            }
            if same_file(&self.source, &self.aside()) {
                self.source = target.clone();
            }
        }
        // Left by an earlier uninstall; it stays while that window is open.
        let _ = fs::remove_file(self.aside());
        self.registry.set(SAVER, &target.display().to_string())?;
        self.registry.set(ACTIVE, "1")?;
        let new_timeout = self.idle_minutes().is_none().then_some(DEFAULT_TIMEOUT);
        if let Some(seconds) = new_timeout {
            self.registry.set(TIMEOUT, &seconds.to_string())?;
        }
        self.registry.notify(new_timeout);
        Ok(())
    }

    /// Removes the installed file and, if it is the selected screensaver,
    /// unselects it. The settings and log are kept.
    pub fn uninstall(&mut self) -> io::Result<Removed> {
        let target = self.target();
        // Asked while the file is still there to compare against.
        let selected = self.selected();
        let removed = match fs::remove_file(&target) {
            Ok(()) => Removed::Clean,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Removed::Clean,
            // Windows will not delete a running program, but will rename it.
            Err(_) if same_file(&self.source, &target) => {
                let aside = self.aside();
                let _ = fs::remove_file(&aside);
                fs::rename(&target, &aside)?;
                self.source = aside.clone();
                Removed::Leftover(aside)
            }
            Err(e) => return Err(e),
        };
        if selected {
            self.registry.remove(SAVER)?;
            self.registry.set(ACTIVE, "0")?;
        }
        // Succeeds only when nothing else is in it.
        let _ = fs::remove_dir(&self.dir);
        Ok(removed)
    }

    fn aside(&self) -> PathBuf {
        self.dir.join("aursavr.old")
    }

    fn selected(&self) -> bool {
        self.registry.get(SAVER).is_some_and(|path| same_path(&path, &self.target()))
    }
}

/// Both exist and are the same file.
fn same_file(a: &Path, b: &Path) -> bool {
    matches!((fs::canonicalize(a), fs::canonicalize(b)), (Ok(a), Ok(b)) if a == b)
}

/// Whether the registry's `saver` string names `target`. Windows may hand back
/// another case, quotes or a short (8.3) form.
fn same_path(saver: &str, target: &Path) -> bool {
    let saver = saver.trim().trim_matches('"');
    same_file(Path::new(saver), target)
        || saver.to_lowercase() == target.display().to_string().to_lowercase()
}

fn same_contents(a: &Path, b: &Path) -> bool {
    let len = |p: &Path| fs::metadata(p).map(|m| m.len()).ok();
    same_file(a, b)
        || (len(a) == len(b) && matches!((fs::read(a), fs::read(b)), (Ok(a), Ok(b)) if a == b))
}

/// The installer for the program that is running, in the user's own folder.
#[cfg(windows)]
pub fn for_this_program() -> Option<Installer> {
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("aursavr");
    let source = std::env::current_exe().ok()?;
    Some(Installer::new(dir, source, Box::new(UserRegistry::desktop())))
}

#[cfg(windows)]
pub use user_registry::UserRegistry;

#[cfg(windows)]
mod user_registry {
    use super::Registry;
    use std::io;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS, WIN32_ERROR};
    use windows::Win32::System::Registry::{
        RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SPI_SETSCREENSAVEACTIVE,
        SPI_SETSCREENSAVETIMEOUT,
    };

    /// String values under one key of `HKEY_CURRENT_USER`.
    pub struct UserRegistry {
        key: HSTRING,
    }

    impl UserRegistry {
        /// Where Windows keeps the user's screensaver setting.
        pub fn desktop() -> Self {
            Self::at(r"Control Panel\Desktop")
        }

        pub(super) fn at(key: &str) -> Self {
            UserRegistry { key: HSTRING::from(key) }
        }
    }

    fn check(status: WIN32_ERROR) -> io::Result<()> {
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status.0 as i32))
        }
    }

    impl Registry for UserRegistry {
        fn get(&self, name: &str) -> Option<String> {
            let name = HSTRING::from(name);
            // Longer than any path Windows accepts here.
            let mut buf = [0u16; 2048];
            let mut bytes = std::mem::size_of_val(&buf) as u32;
            // SAFETY: the buffer and its size in bytes describe the same array.
            let status = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    &self.key,
                    &name,
                    RRF_RT_REG_SZ,
                    None,
                    Some(buf.as_mut_ptr().cast()),
                    Some(&mut bytes),
                )
            };
            check(status).ok()?;
            let text = &buf[..(bytes as usize / 2).min(buf.len())];
            let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
            Some(String::from_utf16_lossy(&text[..end]))
        }

        fn set(&self, name: &str, value: &str) -> io::Result<()> {
            let name = HSTRING::from(name);
            let data: Vec<u16> = value.encode_utf16().chain([0]).collect();
            // SAFETY: the length passed is that of `data` in bytes.
            check(unsafe {
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    &self.key,
                    &name,
                    REG_SZ.0,
                    Some(data.as_ptr().cast()),
                    (data.len() * 2) as u32,
                )
            })
        }

        fn remove(&self, name: &str) -> io::Result<()> {
            let name = HSTRING::from(name);
            // SAFETY: both strings outlive the call.
            let status = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &self.key, &name) };
            if status == ERROR_FILE_NOT_FOUND {
                return Ok(());
            }
            check(status)
        }

        fn notify(&self, new_timeout: Option<u32>) {
            // Off the caller's thread: this waits on every open window.
            std::thread::spawn(move || {
                let tell = |action, value| {
                    // SAFETY: neither action takes a pointer. A failure only
                    // means the change applies after the next sign-in.
                    let _ = unsafe {
                        SystemParametersInfoW(
                            action,
                            value,
                            None,
                            SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                        )
                    };
                };
                tell(SPI_SETSCREENSAVEACTIVE, 1);
                if let Some(seconds) = new_timeout {
                    tell(SPI_SETSCREENSAVETIMEOUT, seconds);
                }
            });
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    #[derive(Clone, Default)]
    pub(crate) struct Fake(
        Rc<RefCell<BTreeMap<String, String>>>,
        /// The new idle time passed with each notification.
        Rc<RefCell<Vec<Option<u32>>>>,
    );

    impl Fake {
        pub(crate) fn value(&self, name: &str) -> Option<String> {
            self.0.borrow().get(name).cloned()
        }
        fn put(&self, name: &str, value: &str) {
            self.0.borrow_mut().insert(name.into(), value.into());
        }
    }

    impl Registry for Fake {
        fn get(&self, name: &str) -> Option<String> {
            self.value(name)
        }
        fn set(&self, name: &str, value: &str) -> io::Result<()> {
            self.put(name, value);
            Ok(())
        }
        fn remove(&self, name: &str) -> io::Result<()> {
            self.0.borrow_mut().remove(name);
            Ok(())
        }
        fn notify(&self, new_timeout: Option<u32>) {
            self.1.borrow_mut().push(new_timeout);
        }
    }

    /// A folder of its own holding a downloaded "program".
    pub(crate) struct Rig {
        root: PathBuf,
        pub(crate) registry: Fake,
    }

    impl Rig {
        pub(crate) fn new(name: &str) -> Rig {
            let root = std::env::temp_dir()
                .join(format!("aursavr-install-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            fs::write(root.join("download.exe"), b"this program").unwrap();
            Rig { root, registry: Fake::default() }
        }
        fn dir(&self) -> PathBuf {
            self.root.join("installed")
        }
        fn download(&self) -> PathBuf {
            self.root.join("download.exe")
        }
        pub(crate) fn installer(&self) -> Installer {
            Installer::new(self.dir(), self.download(), Box::new(self.registry.clone()))
        }
    }

    impl Drop for Rig {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_fresh_machine_is_not_installed() {
        let rig = Rig::new("fresh");
        let installer = rig.installer();
        assert_eq!(installer.state(), State::NotInstalled);
        assert!(!installer.removable());
    }

    #[test]
    fn install_copies_the_program_and_selects_it() {
        let rig = Rig::new("install");
        rig.registry.put(TIMEOUT, "300");
        let mut installer = rig.installer();
        installer.install().unwrap();
        assert_eq!(fs::read(installer.target()).unwrap(), b"this program");
        assert_eq!(rig.registry.value(SAVER), Some(installer.target().display().to_string()));
        assert_eq!(rig.registry.value(ACTIVE).as_deref(), Some("1"));
        // The user's own idle time is kept.
        assert_eq!(rig.registry.value(TIMEOUT).as_deref(), Some("300"));
        assert_eq!(installer.idle_minutes(), Some(5));
        assert_eq!(installer.state(), State::Current);
        assert!(installer.removable());
    }

    #[test]
    fn install_sets_an_idle_time_only_when_there_is_none() {
        for (i, before) in [None, Some("0")].into_iter().enumerate() {
            let rig = Rig::new(&format!("idle{i}"));
            if let Some(v) = before {
                rig.registry.put(TIMEOUT, v);
            }
            rig.installer().install().unwrap();
            assert_eq!(rig.registry.value(TIMEOUT).as_deref(), Some("600"), "{before:?}");
        }
    }

    /// Windows only picks up a new idle time at once if it is told of it.
    #[test]
    fn a_new_idle_time_is_passed_on_to_windows() {
        let rig = Rig::new("notify-new");
        rig.installer().install().unwrap();
        assert_eq!(*rig.registry.1.borrow(), [Some(600)]);

        let rig = Rig::new("notify-kept");
        rig.registry.put(TIMEOUT, "300");
        rig.installer().install().unwrap();
        assert_eq!(*rig.registry.1.borrow(), [None]);
    }

    #[test]
    fn a_different_installed_file_is_reported_and_replaced() {
        let rig = Rig::new("different");
        let mut installer = rig.installer();
        installer.install().unwrap();
        fs::write(rig.download(), b"a newer program").unwrap();
        assert_eq!(installer.state(), State::Different);
        installer.install().unwrap();
        assert_eq!(installer.state(), State::Current);
    }

    #[test]
    fn choosing_another_screensaver_means_not_installed() {
        let rig = Rig::new("other");
        let mut installer = rig.installer();
        installer.install().unwrap();
        rig.registry.put(SAVER, r"C:\Windows\System32\Mystify.scr");
        assert_eq!(installer.state(), State::NotInstalled);
        assert!(installer.removable());
    }

    #[test]
    fn the_saver_path_matches_whatever_its_case_or_quotes() {
        let rig = Rig::new("case");
        let mut installer = rig.installer();
        installer.install().unwrap();
        let shouted = installer.target().display().to_string().to_uppercase();
        rig.registry.put(SAVER, &format!("\"{shouted}\""));
        assert_eq!(installer.state(), State::Current);
    }

    #[test]
    fn uninstall_removes_the_file_and_unselects_it() {
        let rig = Rig::new("uninstall");
        let mut installer = rig.installer();
        installer.install().unwrap();
        assert_eq!(installer.uninstall().unwrap(), Removed::Clean);
        assert!(!rig.dir().exists());
        assert_eq!(rig.registry.value(SAVER), None);
        assert_eq!(rig.registry.value(ACTIVE).as_deref(), Some("0"));
        assert_eq!(installer.state(), State::NotInstalled);
    }

    #[test]
    fn uninstall_leaves_another_screensaver_selected() {
        let rig = Rig::new("keep-other");
        let mut installer = rig.installer();
        installer.install().unwrap();
        rig.registry.put(SAVER, r"C:\Windows\System32\Mystify.scr");
        installer.uninstall().unwrap();
        assert!(!installer.target().exists());
        assert_eq!(
            rig.registry.value(SAVER).as_deref(),
            Some(r"C:\Windows\System32\Mystify.scr")
        );
        assert_eq!(rig.registry.value(ACTIVE).as_deref(), Some("1"));
    }

    #[cfg(windows)]
    #[test]
    fn the_real_registry_reads_back_what_it_writes() {
        use windows::core::HSTRING;
        use windows::Win32::System::Registry::{RegDeleteKeyW, HKEY_CURRENT_USER};

        // A key of this test's own, never the user's screensaver setting.
        let key = format!(r"Software\aursavr-test-{}", std::process::id());
        let registry = UserRegistry::at(&key);
        assert_eq!(registry.get(SAVER), None);
        let path = r"C:\Users\Zoë Example\AppData\Local\aursavr\aursavr.scr";
        registry.set(SAVER, path).unwrap();
        assert_eq!(registry.get(SAVER).as_deref(), Some(path));
        registry.remove(SAVER).unwrap();
        registry.remove(SAVER).unwrap();
        assert_eq!(registry.get(SAVER), None);
        // SAFETY: deletes the empty key made above.
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(key.as_str())) };
    }

    /// A browser marks what it downloads; the installed copy is a new file and
    /// must not carry the mark, or Windows could stop to ask at idle time.
    #[cfg(windows)]
    #[test]
    fn the_installed_copy_has_no_downloaded_file_mark() {
        let rig = Rig::new("mark");
        let mark = |p: PathBuf| PathBuf::from(format!("{}:Zone.Identifier", p.display()));
        fs::write(mark(rig.download()), "[ZoneTransfer]\r\nZoneId=3\r\n").unwrap();
        let mut installer = rig.installer();
        installer.install().unwrap();
        assert!(fs::read(mark(installer.target())).is_err());
    }

    /// Runs a copy of a real program from the installed path, as Windows does
    /// with the saver and its settings window.
    #[cfg(windows)]
    struct Running(std::process::Child);

    #[cfg(windows)]
    impl Running {
        fn at(target: &Path) -> Running {
            let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap())
                .join(r"System32\ping.exe");
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(ping, target).unwrap();
            let child = std::process::Command::new(target)
                .args(["-n", "60", "127.0.0.1"])
                .stdout(std::process::Stdio::null())
                .spawn()
                .unwrap();
            Running(child)
        }
    }

    #[cfg(windows)]
    impl Drop for Running {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[cfg(windows)]
    #[test]
    fn replacing_a_running_copy_fails_and_leaves_it_alone() {
        let rig = Rig::new("busy");
        let mut installer = rig.installer();
        let _running = Running::at(&installer.target());
        let before = fs::read(installer.target()).unwrap();
        assert!(installer.install().is_err());
        assert_eq!(fs::read(installer.target()).unwrap(), before);
        assert_eq!(fs::read_dir(rig.dir()).unwrap().count(), 1, "no half-made copy left");
        assert_eq!(rig.registry.value(SAVER), None);
    }

    #[cfg(windows)]
    #[test]
    fn the_installed_copy_can_uninstall_itself_and_go_back() {
        let rig = Rig::new("self");
        let target = rig.dir().join("aursavr.scr");
        let _running = Running::at(&target);
        rig.registry.put(SAVER, &target.display().to_string());
        rig.registry.put(ACTIVE, "1");
        let mut installer =
            Installer::new(rig.dir(), target.clone(), Box::new(rig.registry.clone()));
        let program = fs::read(&target).unwrap();

        let Removed::Leftover(left) = installer.uninstall().unwrap() else {
            panic!("a running file cannot be deleted");
        };
        assert!(left.is_file() && !target.exists());
        assert_eq!(rig.registry.value(SAVER), None);
        assert_eq!(installer.state(), State::NotInstalled);

        installer.install().unwrap();
        assert_eq!(fs::read(&target).unwrap(), program);
        assert_eq!(installer.state(), State::Current);
    }
}

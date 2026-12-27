use std::io;

pub use platform::Instance;

#[cfg(target_os = "linux")]
mod platform {
    use super::*;
    use std::{
        fs::{self, File},
        os::unix::net::UnixDatagram,
        path::Path,
    };

    pub struct Instance {
        socket: UnixDatagram,
        _lock: File,
    }

    impl Instance {
        pub fn acquire(autostart: bool) -> io::Result<Option<Self>> {
            let dir = dirs::runtime_dir()
                .or_else(dirs::data_local_dir)
                .ok_or_else(|| io::Error::other("Нет каталога для сеанса Кадроскопа"))?;
            Self::open(&dir.join("Kadroskop"), autostart)
        }

        fn open(dir: &Path, autostart: bool) -> io::Result<Option<Self>> {
            fs::create_dir_all(dir)?;
            let lock = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(dir.join("instance.lock"))?;
            let path = dir.join("activate.sock");
            // Serialize startup so a second launch cannot signal an unbound socket.
            let startup = File::options()
                .create(true)
                .truncate(false)
                .read(true)
                .write(true)
                .open(dir.join("startup.lock"))?;
            startup.lock()?;
            match lock.try_lock() {
                Ok(()) => {
                    match fs::remove_file(&path) {
                        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                        _ => (),
                    }
                    Ok(Some(Self {
                        socket: UnixDatagram::bind(path)?,
                        _lock: lock,
                    }))
                }
                Err(fs::TryLockError::WouldBlock) => {
                    if !autostart {
                        let socket = UnixDatagram::unbound()?;
                        socket.set_nonblocking(true)?;
                        if let Err(e) = socket.send_to(b"show", path)
                            && e.kind() != io::ErrorKind::WouldBlock
                        {
                            return Err(e);
                        }
                    }
                    Ok(None)
                }
                Err(fs::TryLockError::Error(e)) => Err(e),
            }
        }

        pub fn wait(&self) -> io::Result<()> {
            let mut buf = [0; 5];
            loop {
                let n = self.socket.recv(&mut buf)?;
                if &buf[..n] == b"show" {
                    return Ok(());
                }
            }
        }
    }

    #[test]
    fn only_manual_launch_signals_and_lock_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let launch = |auto| Instance::open(dir.path(), auto).unwrap();
        let first = launch(true).unwrap();
        first.socket.set_nonblocking(true).unwrap();
        assert!(launch(true).is_none());
        assert_eq!(first.wait().unwrap_err().kind(), io::ErrorKind::WouldBlock);
        assert!(launch(false).is_none());
        first.wait().unwrap();
        drop(first);
        assert!(launch(false).is_some());
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError, WAIT_OBJECT_0},
        System::Threading::{CreateEventW, INFINITE, SetEvent, WaitForSingleObject},
    };
    pub struct Instance(OwnedHandle);
    impl Instance {
        pub fn acquire(autostart: bool) -> io::Result<Option<Self>> {
            let name: Vec<u16> = r"Local\Kadroskop.Activate.v1"
                .encode_utf16()
                .chain([0])
                .collect();
            // The session-local auto-reset event is both the guard and wakeup signal.
            unsafe {
                let raw = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
                if raw.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let existing = GetLastError() == ERROR_ALREADY_EXISTS;
                let handle = OwnedHandle::from_raw_handle(raw);
                if existing {
                    if !autostart && SetEvent(raw) == 0 {
                        return Err(io::Error::last_os_error());
                    }
                    return Ok(None);
                }
                Ok(Some(Self(handle)))
            }
        }
        pub fn wait(&self) -> io::Result<()> {
            if unsafe { WaitForSingleObject(self.0.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                Ok(())
            } else {
                Err(io::Error::last_os_error())
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use super::*;
    pub struct Instance;
    impl Instance {
        pub fn acquire(_: bool) -> io::Result<Option<Self>> {
            Ok(Some(Self))
        }
        pub fn wait(&self) -> io::Result<()> {
            loop {
                std::thread::park();
            }
        }
    }
}

use std::ffi::{c_char, c_void, CString};
type Handle = *mut c_void;
type Cmd = unsafe extern "C" fn(Handle, *const *const c_char) -> i32;
pub struct Player {
    handle: Handle,
    command: Cmd,
    dispose: unsafe extern "C" fn(Handle),
    _dll: libloading::Library,
}
impl Player {
    pub fn new() -> Option<Self> {
        unsafe {
            let dll = libloading::Library::new(
                std::env::current_exe().ok()?.with_file_name("libmpv-2.dll"),
            )
            .ok()?;
            let create = dll
                .get::<unsafe extern "C" fn() -> Handle>(b"mpv_create")
                .ok()?;
            let opt = dll
                .get::<unsafe extern "C" fn(Handle, *const c_char, *const c_char) -> i32>(
                    b"mpv_set_option_string",
                )
                .ok()?;
            let init = dll
                .get::<unsafe extern "C" fn(Handle) -> i32>(b"mpv_initialize")
                .ok()?;
            let command = *dll.get::<Cmd>(b"mpv_command").ok()?;
            let dispose = *dll
                .get::<unsafe extern "C" fn(Handle)>(b"mpv_terminate_destroy")
                .ok()?;
            let h = create();
            if h.is_null() {
                return None;
            }
            for (k, v) in [
                ("osc", "yes"),
                ("vo", "gpu"),
                ("gpu-api", "d3d11"),
                ("gpu-sw", "yes"),
                ("input-builtin-bindings", "yes"),
                ("input-default-bindings", "yes"),
                ("input-vo-keyboard", "yes"),
                ("title", "SportsHub Live"),
                ("idle", "yes"),
                ("keep-open", "no"),
                ("ytdl", "no"),
                ("config", "no"),
            ] {
                opt(
                    h,
                    CString::new(k).unwrap().as_ptr(),
                    CString::new(v).unwrap().as_ptr(),
                );
            }
            #[cfg(debug_assertions)]
            if std::env::args().any(|a| a == "--player-test") {
                opt(h, c"log-file".as_ptr(), c"playback.log".as_ptr());
            }
            if init(h) < 0 {
                dispose(h);
                return None;
            }
            Some(Self {
                handle: h,
                command,
                dispose,
                _dll: dll,
            })
        }
    }
    pub fn flag(&self, name: &str) -> Option<bool> {
        // MPV_FORMAT_FLAG uses an int for both input and output.
        let mut out = 0i32;
        unsafe {
            let get = self
                ._dll
                .get::<unsafe extern "C" fn(Handle, *const c_char, i32, *mut i32) -> i32>(
                    b"mpv_get_property",
                )
                .ok()?;
            let result = get(self.handle, CString::new(name).ok()?.as_ptr(), 3, &mut out);
            (result >= 0).then_some(out != 0)
        }
    }
    pub fn send(&self, args: &[&str]) -> bool {
        let Ok(strings) = args
            .iter()
            .map(|a| CString::new(*a))
            .collect::<Result<Vec<_>, _>>()
        else {
            return false;
        };
        let mut p: Vec<_> = strings.iter().map(|a| a.as_ptr()).collect();
        p.push(std::ptr::null());
        unsafe { (self.command)(self.handle, p.as_ptr()) >= 0 }
    }
}
impl Drop for Player {
    fn drop(&mut self) {
        unsafe { (self.dispose)(self.handle) }
    }
}

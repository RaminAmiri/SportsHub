use std::ffi::{c_char, c_void, CString};
type Handle = *mut c_void;
type Cmd = unsafe extern "C" fn(Handle, *const *const c_char) -> i32;
#[repr(C)]
struct Param(i32, *mut c_void);
type Render = unsafe extern "C" fn(Handle, *mut Param) -> i32;
pub struct Player {
    renderer: Handle,
    render: Render,
    free: unsafe extern "C" fn(Handle),
    pixels: Vec<u8>,
    handle: Handle,
    command: Cmd,
    dispose: unsafe extern "C" fn(Handle),
    _dll: libloading::Library,
}
// Check at the player boundary too, including channels restored from disk.
fn valid_stream(source: &str) -> bool {
    if source.chars().any(char::is_control) || source.contains('\\') {
        return false;
    }
    let Some((scheme, rest)) = source.split_once("://") else {
        return false;
    };
    matches!(scheme, "http" | "https")
        && !rest.starts_with('/')
        && url::Url::parse(source).is_ok_and(|url| url.has_host())
}

// A build without the optional yt-dlp hook has no hook to turn off.
// All other errors, including failure to disable config or scripts, are fatal.
fn disable_extensions(mut set: impl FnMut(&std::ffi::CStr, &std::ffi::CStr) -> i32) -> bool {
    const MPV_ERROR_OPTION_NOT_FOUND: i32 = -5;
    set(c"config", c"no") >= 0
        && set(c"load-scripts", c"no") >= 0
        && set(c"scripts", c"") >= 0
        && matches!(set(c"ytdl", c"no"), MPV_ERROR_OPTION_NOT_FOUND | 0..)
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
            let setup = *dll
                .get::<unsafe extern "C" fn(*mut Handle, Handle, *mut Param) -> i32>(
                    b"mpv_render_context_create",
                )
                .ok()?;
            let render = *dll.get::<Render>(b"mpv_render_context_render").ok()?;
            let free = *dll
                .get::<unsafe extern "C" fn(Handle)>(b"mpv_render_context_free")
                .ok()?;
            let h = create();
            if h.is_null() {
                return None;
            }
            // These are required safeguards. Other playback options are best effort.
            if !disable_extensions(|name, value| opt(h, name.as_ptr(), value.as_ptr())) {
                dispose(h);
                return None;
            }
            for (k, v) in [
                ("vo", "libmpv"),
                ("hwdec", "auto-copy"),
                ("cache", "yes"),
                ("demuxer-seekable-cache", "yes"),
                ("demuxer-max-back-bytes", "96MiB"),
                ("demuxer-max-bytes", "24MiB"),
                ("cache-secs", "20"),
                ("sub-auto", "no"),
                ("network-timeout", "9"),
                ("audio-display", "no"),
                ("osd-level", "0"),
                ("idle", "yes"),
                ("keep-open", "no"),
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
            let mut renderer = std::ptr::null_mut();
            let mut params = [
                Param(1, c"sw".as_ptr().cast_mut().cast()),
                Param(0, std::ptr::null_mut()),
            ];
            if setup(&mut renderer, h, params.as_mut_ptr()) < 0 {
                dispose(h);
                return None;
            }
            Some(Self {
                renderer,
                render,
                free,
                pixels: vec![],
                handle: h,
                command,
                dispose,
                _dll: dll,
            })
        }
    }
    // libmpv render.h: SW_SIZE, SW_FORMAT, SW_STRIDE, SW_POINTER.
    // Keep the buffer and parameter values alive through the synchronous render.
    pub fn frame(&mut self, w: usize, h: usize) -> Option<eframe::egui::ColorImage> {
        let mut size = [w as i32, h as i32];
        let mut stride = w * 4;
        self.pixels.resize(stride * h, 0);
        let mut block = 0i32;
        let mut params = [
            Param(17, size.as_mut_ptr().cast()),
            Param(18, c"rgb0".as_ptr().cast_mut().cast()),
            Param(19, (&raw mut stride).cast()),
            Param(20, self.pixels.as_mut_ptr().cast()),
            Param(12, (&raw mut block).cast()),
            Param(0, std::ptr::null_mut()),
        ];
        if unsafe { (self.render)(self.renderer, params.as_mut_ptr()) } < 0 {
            return None;
        }
        // Convert rgb0 in one pass without writing alpha back to the render buffer.
        let pixels = self
            .pixels
            .chunks_exact(4)
            .map(|p| eframe::egui::Color32::from_rgb(p[0], p[1], p[2]))
            .collect();
        Some(eframe::egui::ColorImage {
            size: [w, h],
            pixels,
        })
    }
    pub fn seconds(&self) -> Option<f64> {
        self.number("time-pos")
    }
    pub fn number(&self, name: &str) -> Option<f64> {
        let mut out = 0.;
        unsafe {
            let get = self
                ._dll
                .get::<unsafe extern "C" fn(Handle, *const c_char, i32, *mut f64) -> i32>(
                    b"mpv_get_property",
                )
                .ok()?;
            (get(self.handle, CString::new(name).ok()?.as_ptr(), 5, &mut out) >= 0).then_some(out)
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
        if args.first() == Some(&"loadfile") && !args.get(1).is_some_and(|s| valid_stream(s)) {
            return false;
        }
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
        unsafe {
            (self.free)(self.renderer);
            (self.dispose)(self.handle)
        }
    }
}

impl Player {
    pub fn property(&self, key: &str) -> Option<String> {
        unsafe {
            let read = self
                ._dll
                .get::<unsafe extern "C" fn(Handle, *const c_char) -> *mut c_char>(
                    b"mpv_get_property_string",
                )
                .ok()?;
            let free = self
                ._dll
                .get::<unsafe extern "C" fn(Handle)>(b"mpv_free")
                .ok()?;
            let ptr = read(self.handle, CString::new(key).ok()?.as_ptr());
            if ptr.is_null() {
                return None;
            }
            let result = std::ffi::CStr::from_ptr(ptr).to_string_lossy().into_owned();
            free(ptr.cast());
            Some(result)
        }
    }

    pub fn configure_buffer(&self, seconds: u64) {
        // Allow room for high bitrate streams while bounding the read-ahead cache.
        let bytes = (seconds * 2).clamp(24, 240) * 1024 * 1024;
        self.send(&["set", "demuxer-max-bytes", &bytes.to_string()]);
        self.send(&["set", "cache-secs", &seconds.to_string()]);
    }
    pub fn range(&self) -> Option<(f64, f64)> {
        let state: serde_json::Value =
            serde_json::from_str(&self.property("demuxer-cache-state")?).ok()?;
        cache_range(&state)
    }
    pub fn seek(&self, target: f64) -> bool {
        let Some((lo, hi)) = self.range() else {
            return false;
        };
        let time = target.clamp(lo, (hi - 0.5).max(lo));
        self.send(&["seek", &time.to_string(), "absolute+exact"])
    }
}
fn cache_range(state: &serde_json::Value) -> Option<(f64, f64)> {
    let r = state["seekable-ranges"].as_array()?.last()?;
    let (a, b) = (r["start"].as_f64()?, r["end"].as_f64()?);
    (b > a + 1.).then_some((a, b))
}
#[test]
fn last_contiguous_segment_only() {
    use serde_json::json;
    assert_eq!(
        cache_range(&json!({"seekable-ranges":[{"start":0,"end":42},{"start":56,"end":99}]})),
        Some((56., 99.))
    );
    assert_eq!(cache_range(&json!({"seekable-ranges":[]})), None);
    assert_eq!(
        cache_range(&json!({"seekable-ranges":[{"start":2,"end":1}]})),
        None
    );
}

#[test]
fn stream_sources_at_playback_boundary() {
    for source in [
        "https://example.org/live/index.m3u8?token=abc%2Fxyz",
        "http://127.0.0.1:8080/live/user/pass/123.ts",
        "http://[::1]:18347/test.y4m",
    ] {
        assert!(valid_stream(source));
    }
    for source in [
        "",
        "file:///C:/video.ts",
        "playlist.m3u",
        "https:///missing-host",
        "https://example.org/live\nextra",
        "http://example.org:99999/",
        "https://example.org\\file",
    ] {
        assert!(!valid_stream(source));
    }
}

#[test]
fn player_accepts_only_missing_optional_hook() {
    assert!(disable_extensions(|_, _| 0));
    for (name, error, expected) in [
        (c"config", -5, false),
        (c"load-scripts", -5, false),
        (c"scripts", -5, false),
        (c"ytdl", -5, true),
        (c"ytdl", -7, false),
    ] {
        assert_eq!(
            disable_extensions(|key, value| {
                assert_eq!(value, if key == c"scripts" { c"" } else { c"no" });
                if key == name {
                    error
                } else {
                    0
                }
            }),
            expected
        );
    }
}

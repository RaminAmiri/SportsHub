//! Optional notification area shortcut. The taskbar stays available if Explorer restarts.
use windows_sys::Win32::{Foundation::HWND,System::LibraryLoader::GetModuleHandleW,UI::{Shell::*,WindowsAndMessaging::*}};
const TRAY_MSG:u32=WM_APP+97;
fn icon(hwnd:HWND)->NOTIFYICONDATAW{
    // A zeroed Win32 POD with only the fields selected by uFlags in use.
    let mut item:NOTIFYICONDATAW=unsafe{std::mem::zeroed()};
    item.cbSize=std::mem::size_of_val(&item) as u32;
    item.hWnd=hwnd;
    item.uID=1;
    item
}
unsafe extern "system" fn callback(hwnd:HWND,msg:u32,w:usize,l:isize,_id:usize,_data:usize)->isize{
    if msg==TRAY_MSG && w==1{
        if l as u32==WM_LBUTTONUP {
            if IsIconic(hwnd)!=0{ShowWindow(hwnd,SW_RESTORE);}
            SetForegroundWindow(hwnd);
        }
        return 0;
    }
    if msg==WM_NCDESTROY{update(hwnd as isize,false);}
    DefSubclassProc(hwnd,msg,w,l)
}
pub fn update(handle:isize,enabled:bool)->bool{
    let hwnd=handle as HWND;
    let mut item=icon(hwnd);
    // The window and its subclass both live on the main UI thread. LoadIconW returns a shared icon.
    unsafe{
        if !enabled{
            Shell_NotifyIconW(NIM_DELETE,&item);
            RemoveWindowSubclass(hwnd,Some(callback),1);
            return false;
        }
        item.uFlags=NIF_MESSAGE|NIF_ICON|NIF_TIP;
        item.uCallbackMessage=TRAY_MSG;
        item.hIcon=SendMessageW(hwnd,WM_GETICON,ICON_BIG as usize,0) as HICON;
        if item.hIcon.is_null(){item.hIcon=LoadIconW(GetModuleHandleW(std::ptr::null()),1usize as *const u16);}
        for (to,from) in item.szTip.iter_mut().zip("Open SportsHub".encode_utf16()){*to=from;}
        if item.hIcon.is_null()||SetWindowSubclass(hwnd,Some(callback),1,0)==0{return false;}
        if Shell_NotifyIconW(NIM_ADD,&item)==0{
            RemoveWindowSubclass(hwnd,Some(callback),1);
            return false;
        }
    }
    true
}

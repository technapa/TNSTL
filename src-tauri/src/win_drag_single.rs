//! Windows Single-Instance Guard & Outbound OLE File Drag-and-Drop (`CF_HDROP`)
//!
//! 1. `SingleInstanceGuard`: Enforces a single running instance of TNSTL using a named Win32 Mutex
//!    (`Local\TNSTL_SingleInstance_Mutex_v1`). When a second instance is launched, it automatically
//!    finds the existing TNSTL main window, restores it if minimized, brings it to the foreground,
//!    forwards any command-line paths via a drop-in IPC file, and exits cleanly.
//! 2. `start_native_file_drag`: Starts a native Windows OLE `DoDragDrop` operation (`CF_HDROP`
//!    via `SHCreateDataObject` + explicit `CF_HDROP` `HGLOBAL` fallback + `IDropSource`) on the
//!    **main UI thread** (where WebView2 mouse capture lives!) so the user can drag any STL / 3MF /
//!    SVG / DXF / G-Code / Laser file directly from its poster image in TNSTL and drop it into
//!    PrusaSlicer, Bambu Studio, OrcaSlicer, Cura, LightBurn, Windows Explorer, Blender, etc.

use std::path::PathBuf;

#[cfg(target_os = "windows")]
mod win_impl {
    use super::*;
    use std::ffi::OsStr;
    use std::os::windows::ffi::OsStrExt;
    use windows::core::{implement, w, Result as WinResult, BOOL, HRESULT, PCWSTR};
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, DRAGDROP_S_CANCEL, DRAGDROP_S_DROP,
        DRAGDROP_S_USEDEFAULTCURSORS, ERROR_ALREADY_EXISTS, HANDLE, HWND, LPARAM, POINT, S_OK,
        WPARAM,
    };
    use windows::Win32::System::Com::{
        CoInitializeEx, CoUninitialize, DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM,
        STGMEDIUM_0, TYMED_HGLOBAL, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GHND};
    use windows::Win32::System::Ole::{
        DoDragDrop, IDropSource, IDropSource_Impl, OleInitialize, OleUninitialize, CF_HDROP,
        DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE,
    };
    use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, ReleaseCapture, VK_ESCAPE, VK_LBUTTON,
    };
    use windows::Win32::UI::Shell::Common::ITEMIDLIST;
    use windows::Win32::UI::Shell::{
        DROPFILES, ILClone, ILCreateFromPathW, ILFindLastID, ILFree, ILRemoveLastID,
        SHCreateDataObject,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AllowSetForegroundWindow, BringWindowToTop, EnumChildWindows, EnumWindows, FindWindowW,
        GetWindowTextW, IsIconic, IsWindowVisible, PostMessageW, SendMessageW,
        SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW, WM_CANCELMODE, WM_LBUTTONUP,
    };

    const SINGLE_INSTANCE_MUTEX_NAME: PCWSTR = w!("Local\\TNSTL_SingleInstance_Mutex_v1");
    const MAIN_WINDOW_TITLE_PREFIX: &str = "TNSTL —";

    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    unsafe impl Send for SingleInstanceGuard {}
    unsafe impl Sync for SingleInstanceGuard {}

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            unsafe {
                if !self.handle.is_invalid() {
                    let _ = CloseHandle(self.handle);
                }
            }
        }
    }

    /// Acquires the single-instance mutex.
    pub fn acquire_single_instance(forwarded_paths: &[String]) -> Option<SingleInstanceGuard> {
        unsafe {
            let handle = match CreateMutexW(None, true, SINGLE_INSTANCE_MUTEX_NAME) {
                Ok(h) => h,
                Err(_) => return None,
            };

            if GetLastError() == ERROR_ALREADY_EXISTS {
                if !forwarded_paths.is_empty() {
                    write_forwarded_args_file(forwarded_paths);
                }
                focus_existing_tnstl_window();
                let _ = CloseHandle(handle);
                return None;
            }

            Some(SingleInstanceGuard { handle })
        }
    }

    fn forwarded_ipc_file_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("TNSTL");
        let _ = std::fs::create_dir_all(&base);
        base.join("single_instance_forward.json")
    }

    fn write_forwarded_args_file(paths: &[String]) {
        let p = forwarded_ipc_file_path();
        if let Ok(json) = serde_json::to_vec(paths) {
            let _ = std::fs::write(p, json);
        }
    }

    pub fn take_forwarded_args_file() -> Vec<String> {
        let p = forwarded_ipc_file_path();
        if !p.is_file() {
            return Vec::new();
        }
        let paths = std::fs::read(&p)
            .ok()
            .and_then(|b| serde_json::from_slice::<Vec<String>>(&b).ok())
            .unwrap_or_default();
        let _ = std::fs::remove_file(&p);
        paths
    }

    fn find_tnstl_main_hwnd() -> HWND {
        unsafe {
            let exact_title: Vec<u16> =
                OsStr::new("TNSTL — Bibliothèque 3D, Gravure Laser & CNC")
                    .encode_wide()
                    .chain(std::iter::once(0))
                    .collect();
            if let Ok(hwnd) = FindWindowW(PCWSTR::null(), PCWSTR(exact_title.as_ptr())) {
                if !hwnd.is_invalid() && !hwnd.0.is_null() {
                    return hwnd;
                }
            }

            let mut found_hwnd = HWND::default();
            let _ = EnumWindows(
                Some(enum_windows_proc),
                LPARAM(&mut found_hwnd as *mut HWND as isize),
            );
            found_hwnd
        }
    }

    /// Focuses and restores the existing TNSTL window if found.
    pub fn focus_existing_tnstl_window() {
        unsafe {
            let _ = AllowSetForegroundWindow(u32::MAX);
            let hwnd = find_tnstl_main_hwnd();
            if !hwnd.is_invalid() && !hwnd.0.is_null() {
                activate_hwnd(hwnd);
            }
        }
    }

    unsafe extern "system" fn enum_windows_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 256];
        let len = GetWindowTextW(hwnd, &mut buf);
        if len > 0 {
            let title = String::from_utf16_lossy(&buf[..len as usize]);
            if title.starts_with(MAIN_WINDOW_TITLE_PREFIX) || title == "TNSTL" {
                let out_ptr = lparam.0 as *mut HWND;
                *out_ptr = hwnd;
                return BOOL(0);
            }
        }
        BOOL(1)
    }

    unsafe fn activate_hwnd(hwnd: HWND) {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindow(hwnd, SW_RESTORE);
        } else {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        let _ = BringWindowToTop(hwnd);
        let _ = SetForegroundWindow(hwnd);
    }

    /// Releases mouse capture on the main window AND all WebView2 / Chromium child HWNDs
    /// so `DoDragDrop` can immediately take over the active left-button drag!
    unsafe fn release_all_webview_captures() {
        let _ = ReleaseCapture();
        let main_hwnd = find_tnstl_main_hwnd();
        if !main_hwnd.is_invalid() && !main_hwnd.0.is_null() {
            let _ = SendMessageW(main_hwnd, WM_CANCELMODE, None, None);
            let _ = EnumChildWindows(
                Some(main_hwnd),
                Some(cancel_child_capture_proc),
                LPARAM(0),
            );
        }
    }

    unsafe extern "system" fn cancel_child_capture_proc(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let _ = SendMessageW(hwnd, WM_CANCELMODE, None, None);
        let _ = PostMessageW(Some(hwnd), WM_LBUTTONUP, WPARAM(0), LPARAM(0));
        BOOL(1)
    }

    // ==================== OLE IDropSource IMPLEMENTATION ====================

    #[implement(IDropSource)]
    struct TnstlDropSource;

    impl IDropSource_Impl for TnstlDropSource_Impl {
        fn QueryContinueDrag(
            &self,
            fescapepressed: BOOL,
            grfkeystate: MODIFIERKEYS_FLAGS,
        ) -> HRESULT {
            unsafe {
                if fescapepressed.as_bool()
                    || (GetAsyncKeyState(VK_ESCAPE.0 as i32) as u16 & 0x8000) != 0
                {
                    return DRAGDROP_S_CANCEL;
                }
                let rbutton_in_state = (grfkeystate & MK_RBUTTON) != MODIFIERKEYS_FLAGS(0);
                if rbutton_in_state {
                    return DRAGDROP_S_CANCEL;
                }
                let lbutton_in_state = (grfkeystate & MK_LBUTTON) != MODIFIERKEYS_FLAGS(0);
                let physical_lbutton =
                    (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;

                if !lbutton_in_state && !physical_lbutton {
                    return DRAGDROP_S_DROP;
                }
                S_OK
            }
        }

        fn GiveFeedback(&self, _dweffect: DROPEFFECT) -> HRESULT {
            DRAGDROP_S_USEDEFAULTCURSORS
        }
    }

    /// Creates a `CF_HDROP` `HGLOBAL` (`DROPFILES` + double-null-terminated UTF-16 path list)
    /// and injects it into `data_obj` via `IDataObject::SetData` if needed so every Win32 app
    /// (PrusaSlicer, Bambu Studio, OrcaSlicer, Cura, Windows Explorer, etc.) always receives `CF_HDROP`.
    unsafe fn ensure_cf_hdrop_on_data_object(data_obj: &IDataObject, paths: &[PathBuf]) {
        let mut wide_files: Vec<u16> = Vec::new();
        for p in paths {
            let s = crate::library::clean_win_path(p);
            wide_files.extend(OsStr::new(&s).encode_wide());
            wide_files.push(0);
        }
        wide_files.push(0); // Double null terminator

        let header_size = std::mem::size_of::<DROPFILES>();
        let total_bytes = header_size + wide_files.len() * 2;

        let Ok(hglobal) = GlobalAlloc(GHND, total_bytes) else {
            return;
        };
        let ptr = GlobalLock(hglobal);
        if ptr.is_null() {
            return;
        }

        let df = ptr as *mut DROPFILES;
        (*df).pFiles = header_size as u32;
        (*df).pt = POINT { x: 0, y: 0 };
        (*df).fNC = BOOL(0);
        (*df).fWide = BOOL(1);

        let dest_u16 = (ptr as *mut u8).add(header_size) as *mut u16;
        std::ptr::copy_nonoverlapping(wide_files.as_ptr(), dest_u16, wide_files.len());
        let _ = GlobalUnlock(hglobal);

        let fmt = FORMATETC {
            cfFormat: CF_HDROP.0,
            ptd: std::ptr::null_mut(),
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
        };
        let medium = STGMEDIUM {
            tymed: TYMED_HGLOBAL.0 as u32,
            u: STGMEDIUM_0 { hGlobal: hglobal },
            pUnkForRelease: std::mem::ManuallyDrop::new(None),
        };
        let _ = data_obj.SetData(&fmt, &medium, true);
    }

    /// Builds a shell `IDataObject` (`CF_HDROP` + Shell IDList Array) for one or more files on disk/NAS.
    pub unsafe fn create_shell_file_data_object(paths: &[PathBuf]) -> Result<IDataObject, String> {
        if paths.is_empty() {
            return Err("Aucun fichier à glisser.".to_string());
        }

        let mut normalized_paths: Vec<PathBuf> = Vec::with_capacity(paths.len());
        let mut full_pidls: Vec<*mut ITEMIDLIST> = Vec::with_capacity(paths.len());

        for p in paths {
            let clean_str = crate::library::clean_win_path(p);
            let clean_pb = PathBuf::from(&clean_str);
            let wide: Vec<u16> = OsStr::new(&clean_str)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect();
            let pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
            if pidl.is_null() {
                for existing in full_pidls {
                    ILFree(Some(existing as *const ITEMIDLIST));
                }
                return Err(format!(
                    "Impossible de préparer le fichier pour le glisser-déposer : {}",
                    clean_str
                ));
            }
            normalized_paths.push(clean_pb);
            full_pidls.push(pidl);
        }

        let result: WinResult<IDataObject> = if full_pidls.len() == 1 {
            let parent_pidl = ILClone(full_pidls[0] as *const ITEMIDLIST);
            let _ = ILRemoveLastID(Some(parent_pidl));
            let child_pidl = ILFindLastID(full_pidls[0] as *const ITEMIDLIST) as *const ITEMIDLIST;
            let children = [child_pidl];
            let res = SHCreateDataObject(
                Some(parent_pidl as *const ITEMIDLIST),
                Some(&children),
                None,
            );
            ILFree(Some(parent_pidl as *const ITEMIDLIST));
            res
        } else {
            let first_parent = normalized_paths[0].parent();
            let same_parent = first_parent.is_some()
                && normalized_paths.iter().all(|p| p.parent() == first_parent);

            if same_parent {
                let parent_pidl = ILClone(full_pidls[0] as *const ITEMIDLIST);
                let _ = ILRemoveLastID(Some(parent_pidl));
                let children: Vec<*const ITEMIDLIST> = full_pidls
                    .iter()
                    .map(|&p| ILFindLastID(p as *const ITEMIDLIST) as *const ITEMIDLIST)
                    .collect();
                let res = SHCreateDataObject(
                    Some(parent_pidl as *const ITEMIDLIST),
                    Some(&children),
                    None,
                );
                ILFree(Some(parent_pidl as *const ITEMIDLIST));
                res
            } else {
                let children: Vec<*const ITEMIDLIST> =
                    full_pidls.iter().map(|&p| p as *const ITEMIDLIST).collect();
                SHCreateDataObject(None, Some(&children), None)
            }
        };

        for pidl in full_pidls {
            ILFree(Some(pidl as *const ITEMIDLIST));
        }

        let data_obj = result.map_err(|e| format!("Erreur SHCreateDataObject: {}", e))?;
        ensure_cf_hdrop_on_data_object(&data_obj, &normalized_paths);
        Ok(data_obj)
    }

    /// Executes native Windows OLE `DoDragDrop` on the **main UI thread** via `app.run_on_main_thread`
    /// so WebView2's mouse capture is cleanly released and `DoDragDrop`'s modal loop owns mouse tracking.
    pub fn start_native_file_drag_on_main_thread(
        app: &tauri::AppHandle,
        raw_paths: Vec<String>,
    ) -> Result<String, String> {
        let mut valid_paths: Vec<PathBuf> = Vec::new();
        for rp in raw_paths {
            let trimmed = rp.trim();
            if trimmed.is_empty() {
                continue;
            }
            let p = PathBuf::from(trimmed);
            if p.exists() {
                valid_paths.push(p);
            }
        }
        if valid_paths.is_empty() {
            return Err("Aucun fichier valide sur le disque pour le glisser-déposer.".to_string());
        }

        // Check that left mouse button is still physically held down before starting modal drag
        unsafe {
            let lbtn = (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0;
            if !lbtn {
                return Ok(String::new());
            }
        }

        let count = valid_paths.len();
        let first_name = valid_paths[0]
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("modèle")
            .to_string();

        let (tx, rx) = std::sync::mpsc::channel::<Result<String, String>>();

        app.run_on_main_thread(move || unsafe {
            let ole_init = OleInitialize(None);
            let com_init = if ole_init.is_err() {
                CoInitializeEx(None, COINIT_APARTMENTTHREADED)
            } else {
                S_OK
            };

            release_all_webview_captures();

            let outcome = (|| -> Result<String, String> {
                let data_obj = create_shell_file_data_object(&valid_paths)?;
                let drop_source: IDropSource = TnstlDropSource.into();
                let mut effect = DROPEFFECT_NONE;

                let status = DoDragDrop(
                    &data_obj,
                    &drop_source,
                    DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
                    &mut effect,
                );

                if status == DRAGDROP_S_DROP || effect != DROPEFFECT_NONE {
                    if count == 1 {
                        Ok(format!(
                            "« {} » déposé vers l'application externe.",
                            first_name
                        ))
                    } else {
                        Ok(format!(
                            "{} fichiers déposés vers l'application externe.",
                            count
                        ))
                    }
                } else {
                    Ok("Prêt.".to_string())
                }
            })();

            let _ = tx.send(outcome);

            if ole_init.is_ok() {
                OleUninitialize();
            } else if com_init.is_ok() {
                CoUninitialize();
            }
        })
        .map_err(|e| format!("Impossible d'exécuter DoDragDrop sur le thread principal: {}", e))?;

        rx.recv()
            .map_err(|e| format!("Erreur canal DoDragDrop: {}", e))?
    }
}

#[cfg(target_os = "windows")]
pub use win_impl::{
    acquire_single_instance, create_shell_file_data_object,
    start_native_file_drag_on_main_thread, take_forwarded_args_file,
};

#[cfg(not(target_os = "windows"))]
pub struct SingleInstanceGuard;

#[cfg(not(target_os = "windows"))]
pub fn acquire_single_instance(_forwarded_paths: &[String]) -> Option<SingleInstanceGuard> {
    Some(SingleInstanceGuard)
}

#[cfg(not(target_os = "windows"))]
pub fn take_forwarded_args_file() -> Vec<String> {
    Vec::new()
}

#[cfg(not(target_os = "windows"))]
pub fn start_native_file_drag_on_main_thread(
    _app: &tauri::AppHandle,
    _raw_paths: Vec<String>,
) -> Result<String, String> {
    Err("Glisser-déposer natif supporté uniquement sous Windows.".to_string())
}

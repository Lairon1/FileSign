#![allow(non_snake_case)]
use std::{
    ffi::c_void,
    path::PathBuf,
    sync::atomic::{AtomicUsize, Ordering},
};
use windows::{
    Win32::{
        Foundation::*,
        System::{Com::*, LibraryLoader::*, SystemServices::*},
        UI::Shell::*,
    },
    core::*,
};

const CLASS: GUID = GUID::from_u128(0xa61e2541_7cfb_4811_b501_d51dc5571086);
static OBJECTS: AtomicUsize = AtomicUsize::new(0);
static LOCKS: AtomicUsize = AtomicUsize::new(0);
fn error(code: HRESULT) -> Error {
    Error::from_hresult(code)
}
fn text(s: &str) -> Result<PWSTR> {
    let b: Vec<u16> = s.encode_utf16().chain(Some(0)).collect();
    unsafe { SHStrDupW(PCWSTR(b.as_ptr())) }
}
fn selection(a: Option<&IShellItemArray>) -> Result<PathBuf> {
    unsafe {
        let a = a.ok_or_else(|| error(E_INVALIDARG))?;
        if a.GetCount()? != 1 {
            return Err(error(E_INVALIDARG));
        }
        let item = a.GetItemAt(0)?;
        let flags = item.GetAttributes(SFGAO_FILESYSTEM | SFGAO_FOLDER)?;
        if flags.contains(SFGAO_FOLDER) || !flags.contains(SFGAO_FILESYSTEM) {
            return Err(error(E_INVALIDARG));
        }
        let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
        let result = PathBuf::from(p.to_string()?);
        CoTaskMemFree(Some(p.0.cast()));
        Ok(result)
    }
}
fn dll_dir() -> Result<PathBuf> {
    unsafe {
        let mut h = HMODULE::default();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            PCWSTR(DllGetClassObject as *const u16),
            &mut h,
        )?;
        let mut b = [0u16; 32768];
        let n = GetModuleFileNameW(h, &mut b) as usize;
        if n == 0 || n == b.len() {
            return Err(Error::from_win32());
        }
        let path = PathBuf::from(String::from_utf16_lossy(&b[..n]));
        Ok(path.parent().ok_or_else(|| error(E_FAIL))?.into())
    }
}
#[implement(IExplorerCommand)]
struct Command;
impl Command {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for Command {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}
impl IExplorerCommand_Impl for Command_Impl {
    fn GetTitle(&self, a: Option<&IShellItemArray>) -> Result<PWSTR> {
        let p = selection(a)?;
        text(
            if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("sig")) {
                "Проверить подпись"
            } else {
                "Подписать файл"
            },
        )
    }
    fn GetIcon(&self, _: Option<&IShellItemArray>) -> Result<PWSTR> {
        text(&dll_dir()?.join("filesign.ico").to_string_lossy())
    }
    fn GetToolTip(&self, _: Option<&IShellItemArray>) -> Result<PWSTR> {
        text("FileSign · Электронная подпись")
    }
    fn GetCanonicalName(&self) -> Result<GUID> {
        Ok(CLASS)
    }
    fn GetState(&self, a: Option<&IShellItemArray>, _: BOOL) -> Result<u32> {
        Ok(if selection(a).is_ok() {
            ECS_ENABLED.0 as u32
        } else {
            ECS_HIDDEN.0 as u32
        })
    }
    fn Invoke(&self, a: Option<&IShellItemArray>, _: Option<&IBindCtx>) -> Result<()> {
        let p = selection(a)?;
        std::process::Command::new(dll_dir()?.join("filesign.exe"))
            .arg(p)
            .spawn()
            .map_err(|_| error(E_FAIL))?;
        Ok(())
    }
    fn GetFlags(&self) -> Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }
    fn EnumSubCommands(&self) -> Result<IEnumExplorerCommand> {
        Err(error(E_NOTIMPL))
    }
}
#[implement(IClassFactory)]
struct Factory;
impl Factory {
    fn new() -> Self {
        OBJECTS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}
impl Drop for Factory {
    fn drop(&mut self) {
        OBJECTS.fetch_sub(1, Ordering::SeqCst);
    }
}
impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Option<&IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(error(E_POINTER));
        }
        unsafe { *out = std::ptr::null_mut() }
        if outer.is_some() {
            return Err(error(CLASS_E_NOAGGREGATION));
        }
        let obj: IExplorerCommand = Command::new().into();
        unsafe { obj.query(iid, out).ok() }
    }
    fn LockServer(&self, lock: BOOL) -> Result<()> {
        if lock.as_bool() {
            LOCKS.fetch_add(1, Ordering::SeqCst);
        } else {
            let _ = LOCKS.try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1));
        }
        Ok(())
    }
}
#[unsafe(no_mangle)]
/// Returns the COM class factory.
///
/// # Safety
/// The caller supplies readable GUID pointers and a writable COM output pointer.
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if class.is_null() || iid.is_null() || out.is_null() {
        return E_POINTER;
    }
    unsafe {
        *out = std::ptr::null_mut();
        if *class != CLASS {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
    }
    let f: IClassFactory = Factory::new().into();
    unsafe { f.query(iid, out) }
}
#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    if OBJECTS.load(Ordering::SeqCst) == 0 && LOCKS.load(Ordering::SeqCst) == 0 {
        S_OK
    } else {
        S_FALSE
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn command_title_depends_on_selected_extension() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            {
                let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .parent()
                    .unwrap()
                    .join("work/shell-test");
                std::fs::create_dir_all(&dir).unwrap();
                let command: IExplorerCommand = Command::new().into();
                assert_eq!(command.GetState(None, false).unwrap(), ECS_HIDDEN.0 as u32);
                for (file, title) in [
                    ("пример & test.xml", "Подписать файл"),
                    ("пример.SIG", "Проверить подпись"),
                ] {
                    let path = dir.join(file);
                    std::fs::write(&path, b"test").unwrap();
                    let wide: Vec<u16> = path
                        .as_os_str()
                        .to_string_lossy()
                        .replace('/', "\\")
                        .encode_utf16()
                        .chain(Some(0))
                        .collect();
                    let item: IShellItem =
                        SHCreateItemFromParsingName(PCWSTR(wide.as_ptr()), None).unwrap();
                    let array: IShellItemArray =
                        SHCreateShellItemArrayFromShellItem(&item).unwrap();
                    let name = command.GetTitle(&array).unwrap();
                    assert_eq!(name.to_string().unwrap(), title);
                    CoTaskMemFree(Some(name.0.cast()));
                    assert_eq!(
                        command.GetState(&array, false).unwrap(),
                        ECS_ENABLED.0 as u32
                    );
                }
            }
            CoUninitialize();
        }
    }
}

//! A user-initiated handoff to a browser's standard Windows Save As dialog.
//! Never dismiss the dialog or simulate Save. The browser handles confirmation.
use std::path::Path;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    dialog: usize,
    edit: usize,
    pid: u32,
}

fn child(parent: Option<HWND>, after: Option<HWND>, class: PCWSTR) -> Option<HWND> {
    // SAFETY: class is a static, null-terminated class name.
    unsafe { FindWindowExW(parent, after, class, PCWSTR::null()).ok() }
}

fn text(hwnd: HWND) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut len = 0;
    // SAFETY: synchronous marshalled system message to a foreign process, bounded buffer.
    let ok = unsafe {
        SendMessageTimeoutW(
            hwnd,
            WM_GETTEXT,
            WPARAM(buf.len()),
            LPARAM(buf.as_mut_ptr() as isize),
            SMTO_ABORTIFHUNG | SMTO_BLOCK,
            200,
            Some(&mut len),
        )
    };
    if ok.0 == 0 || len >= buf.len() - 1 {
        return None;
    }
    String::from_utf16(&buf[..len]).ok()
}

fn visible(h: HWND) -> bool {
    // SAFETY: Windows validates this handle.
    unsafe { IsWindowVisible(h).as_bool() }
}

fn owner(h: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: output points to a live u32.
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    pid
}

fn target(h: HWND) -> Option<Target> {
    let pid = owner(h);
    if pid == 0 || pid == std::process::id() || !visible(h) {
        return None;
    }
    let exe = crate::instance::process_exe(pid)?;
    let name = exe.file_name()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        name.as_str(),
        "brave.exe"
            | "chrome.exe"
            | "msedge.exe"
            | "firefox.exe"
            | "opera.exe"
            | "vivaldi.exe"
            | "zen.exe"
    ) {
        return None;
    }
    // SAFETY: IDOK is the standard primary command. Only accept Save, never Open.
    let button = unsafe { GetDlgItem(Some(h), 1).ok()? };
    let label = text(button)?.replace('&', "").to_lowercase();
    if !matches!(
        label.trim(),
        "save" | "guardar" | "сохранить" | "保存" | "保存(s)" | "保存（s）"
    ) {
        return None;
    }
    let view = child(Some(h), None, w!("DUIViewWndClassName"))?;
    let ui = child(Some(view), None, w!("DirectUIHWND"))?;
    let mut after = None;
    while let Some(host) = child(Some(ui), after, w!("FloatNotifySink")) {
        after = Some(host);
        if let Some(combo)=child(Some(host),None,w!("ComboBox"))
            && let Some(edit)=child(Some(combo),None,w!("Edit"))
            && visible(edit) && owner(edit)==pid
            // SAFETY: a failed lookup returns zero.
            && unsafe {GetDlgCtrlID(edit)}==1001
        {
            return Some(Target {
                dialog: h.0 as usize,
                edit: edit.0 as usize,
                pid,
            });
        }
    }
    None
}

pub(crate) fn find() -> Option<Target> {
    let mut after = None;
    let mut found = None;
    while let Some(h) = child(None, after, w!("#32770")) {
        after = Some(h);
        if let Some(t) = target(h) {
            if found.is_some() {
                return None;
            }
            found = Some(t);
        }
    }
    found
}

fn destination(folder: &Path, original: &str) -> Option<String> {
    if !folder.is_absolute()
        || original.is_empty()
        || original.contains(['"', '*', '?', '\n', '\r'])
    {
        return None;
    }
    let name = Path::new(original).file_name()?.to_str()?;
    if name.contains(':') || name.ends_with([' ', '.']) {
        return None;
    }
    let path = folder.join(name);
    let path = path.to_str()?;
    (!path.contains('%') && path.encode_utf16().count() < 32767).then(|| path.to_string())
}

impl Target {
    pub(crate) fn apply(self, folder: &Path) -> Option<()> {
        if !folder.is_dir() || find() != Some(self) {
            return None;
        }
        let h = HWND(self.dialog as *mut _);
        let edit = HWND(self.edit as *mut _);
        let original = text(edit)?;
        let value = destination(folder, &original)?;
        let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
        if target(h) != Some(self) || text(edit)? != original {
            return None;
        }
        let mut result = 0;
        // SAFETY: WM_SETTEXT marshals the terminated buffer; no keystrokes or dialog commands.
        let ok = unsafe {
            SendMessageTimeoutW(
                edit,
                WM_SETTEXT,
                WPARAM(0),
                LPARAM(wide.as_ptr() as isize),
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                500,
                Some(&mut result),
            )
        };
        if ok.0 == 0 || result == 0 || text(edit)? != value {
            return None;
        }
        // SAFETY: this is the same dialog the user explicitly chose.
        unsafe {
            let _ = SetForegroundWindow(h);
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keeps_only_the_download_name() {
        let folder = Path::new(r"D:\Art");
        assert_eq!(
            destination(folder, r"C:\Old\Foto ①.png").as_deref(),
            Some(r"D:\Art\Foto ①.png")
        );
        for bad in ["", "..", "a:b:c", "*.pdf", "%TEMP%"] {
            assert!(destination(folder, bad).is_none());
        }
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    target: Option<Target>,
}
impl gpui::Global for State {}

pub(crate) fn current(cx: &gpui::App) -> Option<Target> {
    cx.try_global::<State>()?.target
}

pub(crate) fn refresh(cx: &mut gpui::App) {
    if crate::paths::is_portable() {
        return;
    }
    let state = cx.default_global::<State>();
    state.generation = state.generation.wrapping_add(1);
    let generation = state.generation;
    let (tx, rx) = flume::bounded(1);
    crate::explorer::spawn_thread("browser-save-dialog", move || {
        let _ = tx.send(find());
    });
    cx.spawn(async move |cx| {
        let result = rx.recv_async().await.ok().flatten();
        cx.update(|cx| {
            let state = cx.default_global::<State>();
            if state.generation == generation && state.target != result {
                state.target = result;
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

pub(crate) fn labels() -> (&'static str, &'static str) {
    match &*rust_i18n::locale() {
        "es" => (
            "Guardar aquí",
            "Revisa el nombre y la carpeta en Guardar como.",
        ),
        "ru" => (
            "Сохранить здесь",
            "Проверьте имя и папку в окне сохранения.",
        ),
        "ja" => ("ここに保存", "保存先とファイル名を確認してください。"),
        "zh-CN" => ("保存到此处", "请在另存为窗口中检查文件名和文件夹。"),
        _ => ("Save here", "Check the filename and folder in Save As."),
    }
}

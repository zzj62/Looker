//! Cooperate with standard Windows file dialogs. A temporary Looker window
//! selects the path. Only an explicit user action submits it to the original
//! application, which still owns validation, filters and overwrite prompts.
use crate::a11y::A11yExt as _;
use crate::{explorer::Services, text_input::TextInput, theme, workspace::Workspace};
use gpui::{
    AnyElement, AnyWindowHandle, App, AppContext, ClickEvent, Context, Entity, Window, WindowId,
    div, prelude::*,
};
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct Target {
    dialog: usize,
    edit: usize,
    pid: u32,
    save: bool,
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
    if class(h).as_deref() != Some("#32770") {
        return None;
    }
    // Only the standard file dialog hierarchy, never generic message or credential dialogs.
    let view = child(Some(h), None, w!("DUIViewWndClassName"))?;
    let button = unsafe { GetDlgItem(Some(h), 1).ok()? };
    let save = classify(&text(button)?)?;
    // Explorer-style dialogs may use cmb13 for the filename.
    if let Some(host) = child(Some(h),None,w!("ComboBoxEx32"))
        && let Some(combo) = child(Some(host),None,w!("ComboBox"))
        && let Some(edit) = child(Some(combo),None,w!("Edit"))
        && visible(edit) && owner(edit)==pid
        // SAFETY: ensure this is cmb13, not the address or file type field.
        && unsafe { GetDlgCtrlID(edit) } == 1148
    {
        return Some(Target {
            dialog: h.0 as usize,
            edit: edit.0 as usize,
            pid,
            save,
        });
    }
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
                save,
            });
        }
    }
    None
}

fn classify(label: &str) -> Option<bool> {
    let label = label
        .replace('&', "")
        .replace(['（', '）'], "")
        .to_lowercase();
    match label.trim().trim_end_matches("...").trim_end_matches('…') {
        "save" | "guardar" | "сохранить" | "保存" | "保存(s)" | "保存s" | "speichern"
        | "enregistrer" | "salvar" | "salva" | "opslaan" => Some(true),
        "open" | "abrir" | "открыть" | "打开" | "打开(o)" | "打开o" | "開く" | "開く(o)"
        | "開くo" | "öffnen" | "ouvrir" | "apri" | "openen" => Some(false),
        _ => None,
    }
}
fn class(h: HWND) -> Option<String> {
    let mut buf = [0u16; 80];
    // SAFETY: bounded buffer and a USER32-validated handle.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

fn local_path(path: &Path) -> bool {
    matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && path.is_absolute()
}
fn destination(folder: &Path, original: &str) -> Option<String> {
    if !local_path(folder)
        || original.is_empty()
        || original.contains(['"', '*', '?', '\n', '\r', '/', '\\', ':', '<', '>', '|'])
        || original.ends_with([' ', '.'])
    {
        return None;
    }
    let path = folder.join(original);
    let path = path.to_str()?;
    (!path.contains('%') && path.encode_utf16().count() < 32767).then(|| path.to_string())
}
fn files(paths: &[PathBuf]) -> Option<String> {
    let first = paths.first()?;
    if !paths
        .iter()
        .all(|p| local_path(p) && p.parent() == first.parent() && p.is_file())
    {
        return None;
    }
    let names = paths
        .iter()
        .map(|p| {
            let s = p.to_str()?;
            if s.contains(['"', '%', '\r', '\n']) {
                return None;
            }
            Some(if paths.len() == 1 {
                s.to_string()
            } else {
                format!("\"{s}\"")
            })
        })
        .collect::<Option<Vec<_>>>()?
        .join(" ");
    (names.encode_utf16().count() < 32767).then_some(names)
}
impl Target {
    fn hwnd(self) -> HWND {
        HWND(self.dialog as *mut _)
    }
    fn valid(self) -> bool {
        let h = self.hwnd();
        visible(h) && owner(h) == self.pid && owner(HWND(self.edit as *mut _)) == self.pid
    }
    fn folder(self) -> Option<PathBuf> {
        let mut el = self.hwnd();
        for cls in [
            w!("WorkerW"),
            w!("ReBarWindow32"),
            w!("Address Band Root"),
            w!("msctls_progress32"),
            w!("Breadcrumb Parent"),
            w!("ToolbarWindow32"),
        ] {
            el = child(Some(el), None, cls)?;
        }
        let raw = text(el)?;
        if let Some(index) = raw.find(":\\").and_then(|i| i.checked_sub(1)) {
            let path = PathBuf::from(raw.get(index..)?);
            return local_path(&path).then_some(path);
        }
        // The shell displays translated names for known folders even when
        // Looker is running in a different language from Windows.
        use std::os::windows::ffi::OsStrExt;
        use windows::Win32::UI::Shell::*;
        let label = raw.split_once([':', '：'])?.1.trim();
        for id in [
            FOLDERID_Downloads,
            FOLDERID_Desktop,
            FOLDERID_Documents,
            FOLDERID_Pictures,
            FOLDERID_Music,
            FOLDERID_Videos,
            FOLDERID_Profile,
        ] {
            let Some(path) = crate::platform::windows::known_folder(&id).filter(|p| local_path(p))
            else {
                continue;
            };
            let wide: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
            let mut info = SHFILEINFOW::default();
            // SAFETY: NUL-terminated path, initialized output and its exact size.
            if unsafe {
                SHGetFileInfoW(
                    PCWSTR(wide.as_ptr()),
                    Default::default(),
                    Some(&mut info),
                    std::mem::size_of::<SHFILEINFOW>() as u32,
                    SHGFI_DISPLAYNAME,
                )
            } != 0
            {
                let name = info.szDisplayName;
                let end = name.iter().position(|v| *v == 0).unwrap_or(name.len());
                if !label.is_empty() && String::from_utf16_lossy(&name[..end]) == label {
                    return Some(path);
                }
            }
        }
        None
    }
    fn front(self) {
        if self.valid() {
            // SAFETY: foreground activation of the verified receiving dialog only.
            unsafe {
                let _ = SetForegroundWindow(self.hwnd());
            }
        }
    }
    fn command(self, id: i32) -> bool {
        let h = self.hwnd();
        if target(h) != Some(self) {
            return false;
        }
        // SAFETY: standard OK/Cancel button for this same dialog. The app decides
        // whether to accept, validate, ask for overwrite confirmation or stay open.
        unsafe {
            let Ok(button) = GetDlgItem(Some(h), id) else {
                return false;
            };
            if owner(button) != self.pid {
                return false;
            }
            self.front();
            PostMessageW(
                Some(h),
                WM_COMMAND,
                WPARAM(id as usize),
                LPARAM(button.0 as isize),
            )
            .is_ok()
        }
    }
    fn submit(self, original: &str, value: &str) -> bool {
        let edit = HWND(self.edit as *mut _);
        if target(self.hwnd()) != Some(self) || text(edit).as_deref() != Some(original) {
            return false;
        }
        let wide: Vec<_> = value.encode_utf16().chain([0]).collect();
        let mut result = 0;
        // SAFETY: USER32 marshals this synchronous system message across processes.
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
        ok.0 != 0 && result != 0 && text(edit).as_deref() == Some(value) && self.command(1)
    }
}

struct Request {
    target: Target,
    original: String,
    app: String,
    folder: PathBuf,
}
struct Picker {
    handle: AnyWindowHandle,
    owner: isize,
    target: Target,
    original: String,
    app: String,
    name: Entity<TextInput>,
    busy: bool,
    warning: bool,
}
#[derive(Default)]
struct State {
    opening: Option<Request>,
    active: Option<Picker>,
}
impl gpui::Global for State {}
fn active(cx: &App) -> Option<&Picker> {
    cx.try_global::<State>()?.active.as_ref()
}
pub(crate) fn picker(id: WindowId, cx: &App) -> bool {
    active(cx).is_some_and(|p| p.handle.window_id() == id)
}
pub(crate) fn bind(window: &Window, cx: &mut App) {
    let Some(req) = cx.default_global::<State>().opening.take() else {
        return;
    };
    let Some(owner) = crate::shell::window_ref(window) else {
        return;
    };
    let name = cx.new(|cx| {
        let mut input = TextInput::new("", cx).key_stop();
        if req.target.save {
            input.set_text(
                Path::new(&req.original)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                cx,
            );
        }
        input
    });
    cx.default_global::<State>().active = Some(Picker {
        handle: window.window_handle(),
        owner: owner.raw(),
        target: req.target,
        original: req.original,
        app: req.app,
        name,
        busy: false,
        warning: false,
    });
}

thread_local! {static EVENTS:std::cell::OnceCell<flume::Sender<usize>>=const{std::cell::OnceCell::new()};}
unsafe extern "system" fn foreground(
    _: HWINEVENTHOOK,
    _: u32,
    h: HWND,
    _: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    if !h.0.is_null() && class(h).as_deref() == Some("#32770") {
        EVENTS.with(|slot| {
            if let Some(tx) = slot.get() {
                let _ = tx.try_send(h.0 as usize);
            }
        });
    }
}
fn watch(tx: flume::Sender<usize>) {
    let _ = EVENTS.with(|slot| slot.set(tx));
    // SAFETY: out-of-context accessibility notifications are delivered to this
    // thread's message loop. No code runs inside another application.
    unsafe {
        let hook = SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground),
            0,
            0,
            WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
        );
        if hook.is_invalid() {
            log::warn!("File dialog notifications unavailable");
            return;
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = UnhookWinEvent(hook);
    }
}
fn foreground_is(address: usize) -> bool {
    // SAFETY: read-only query.
    unsafe { GetForegroundWindow().0 as usize == address }
}
fn inspect(address: usize) -> Option<Request> {
    let h = HWND(address as *mut _);
    for delay in [70, 95, 180, 350] {
        std::thread::sleep(Duration::from_millis(delay));
        if !foreground_is(address) {
            break;
        }
        if let Some(t) = target(h) {
            let original = text(HWND(t.edit as *mut _))?;
            let exe = crate::instance::process_exe(t.pid)?;
            let app = exe.file_name()?.to_str()?.to_owned();
            if matches!(
                app.to_ascii_lowercase().as_str(),
                "looker.exe" | "arke.exe" | "consent.exe" | "credentialuibroker.exe"
            ) {
                return None;
            }
            let folder = t
                .folder()
                .or_else(|| {
                    std::thread::sleep(Duration::from_millis(95));
                    t.folder()
                })
                .unwrap_or_else(crate::app_windows::home_folder);
            return Some(Request {
                target: t,
                original,
                folder,
                app,
            });
        }
    }
    None
}
fn enabled(cx: &mut App) -> bool {
    let entity = crate::settings::SettingsStore::global(cx);
    let store = entity.read(cx);
    store.loaded && store.settings.file_picker_opt_in
}
pub(crate) fn start(services: Services, cx: &mut App) {
    if crate::paths::is_portable() || cfg!(test) {
        return;
    }
    let (tx, rx) = flume::bounded(12);
    crate::explorer::spawn_thread("file-dialog-events", move || watch(tx));
    cx.on_window_closed(|cx, id| {
        if picker(id, cx)
            && let Some(p) = cx.default_global::<State>().active.take()
        {
            p.target.front();
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        let mut seen: Vec<Target> = Vec::new();
        while let Ok(address) = rx.recv_async().await {
            seen.retain(|t| t.valid());
            if seen.iter().any(|t| t.dialog == address)
                || !cx.update(|cx| enabled(cx) && active(cx).is_none())
            {
                continue;
            }
            let (send, recv) = flume::bounded(1);
            crate::explorer::spawn_thread("file-dialog-inspect", move || {
                let _ = send.send(inspect(address));
            });
            let Ok(Some(req)) = recv.recv_async().await else {
                continue;
            };
            let target = req.target;
            if !foreground_is(address) || !target.valid() {
                continue;
            }
            cx.update(|cx| {
                if !enabled(cx) || active(cx).is_some() || !foreground_is(address) {
                    return;
                }
                let folder = req.folder.clone();
                cx.default_global::<State>().opening = Some(req);
                if crate::app_windows::open_picker(cx, &services, folder) {
                    seen.push(target);
                    monitor(target, cx);
                } else {
                    cx.default_global::<State>().opening = None;
                }
            });
        }
    })
    .detach();
}
fn monitor(target: Target, cx: &mut App) {
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor()
                .timer(Duration::from_millis(350))
                .await;
            if !cx.update(|cx| {
                let Some(handle) = active(cx).filter(|p| p.target == target).map(|p| p.handle)
                else {
                    return false;
                };
                if target.valid() && enabled(cx) {
                    return true;
                }
                let _ = handle.update(cx, |_, window, _| window.remove_window());
                false
            }) {
                break;
            }
        }
    })
    .detach();
}
fn send(paths: Vec<PathBuf>, cx: &mut App) {
    let Some(p) = cx.default_global::<State>().active.as_mut() else {
        return;
    };
    if p.busy {
        return;
    }
    p.busy = true;
    let target = p.target;
    let original = p.original.clone();
    let handle = p.handle;
    let input = p.name.clone();
    let name = input.read(cx).text().to_string();
    let (tx, rx) = flume::bounded(1);
    crate::explorer::spawn_thread("file-dialog-choice", move || {
        let value = if target.save {
            paths
                .first()
                .filter(|dir| dir.is_dir())
                .and_then(|dir| destination(dir, &name))
        } else {
            files(&paths)
        };
        let ok = value.is_some_and(|v| target.submit(&original, &v));
        let _ = tx.send(ok);
    });
    cx.spawn(async move |cx| {
        let ok = rx.recv_async().await.unwrap_or(false);
        cx.update(|cx| {
            let Some(p) = cx
                .default_global::<State>()
                .active
                .as_mut()
                .filter(|p| p.handle == handle)
            else {
                return;
            };
            p.busy = false;
            p.warning = !ok;
            if ok {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            } else {
                cx.refresh_windows();
            }
        });
    })
    .detach();
}

pub(crate) fn choose(owner: Option<isize>, paths: &[PathBuf], cx: &mut App) -> bool {
    let Some(p) = active(cx).filter(|p| Some(p.owner) == owner) else {
        return false;
    };
    if p.target.save {
        let name = p.name.clone();
        if let Some(file) = paths.first().and_then(|p| p.file_name()) {
            name.update(cx, |input, cx| {
                input.set_text(file.to_string_lossy().into_owned(), cx)
            });
        }
    } else {
        send(paths.to_vec(), cx);
    }
    true
}
pub(crate) fn footer(window: &Window, cx: &mut Context<Workspace>) -> Option<AnyElement> {
    let p = active(cx).filter(|p| p.handle == window.window_handle())?;
    let target = p.target;
    let save = target.save;
    let [action, cancel, native, warning, help] = match &*rust_i18n::locale() {
        "es" => [
            if save { "Guardar" } else { "Abrir" },
            "Cancelar",
            "Usar Windows",
            "Revisa la selección o usa Windows",
            "Selecciona un archivo",
        ],
        "ru" => [
            if save {
                "Сохранить"
            } else {
                "Открыть"
            },
            "Отмена",
            "В Windows",
            "Проверьте выбор",
            "Выберите файл",
        ],
        "zh-CN" => [
            if save { "保存" } else { "打开" },
            "取消",
            "使用 Windows",
            "请检查选择",
            "选择文件",
        ],
        "ja" => [
            if save { "保存" } else { "開く" },
            "キャンセル",
            "Windows に戻る",
            "選択を確認してください",
            "ファイルを選択",
        ],
        _ => [
            if save { "Save" } else { "Open" },
            "Cancel",
            "Use Windows",
            "Check your selection or use Windows",
            "Select a file",
        ],
    };
    let name = p.name.clone();
    let title = if p.warning {
        warning.to_owned()
    } else {
        format!("{action} · {}", p.app)
    };
    let button = |id: &'static str, label: &'static str, primary: bool| {
        div()
            .id(id)
            .a11y_button(label)
            .cursor_pointer()
            .flex_none()
            .px(theme::s_12())
            .py(theme::s_8())
            .rounded_full()
            .bg(if primary {
                gpui::rgb(0x1265d8)
            } else {
                theme::surface()
            })
            .text_color(if primary {
                gpui::rgb(0xffffff)
            } else {
                theme::text()
            })
            .hover(move |d| d.opacity(0.82))
            .child(label)
    };
    Some(
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(theme::s_12())
            .px(theme::s_16())
            .py(theme::s_12())
            .bg(theme::frame())
            .text_size(theme::fs_14())
            .child(div().truncate().child(title))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .when(save, |d| {
                        d.bg(theme::surface())
                            .rounded_md()
                            .px(theme::s_8())
                            .py(theme::s_4())
                            .child(name)
                    })
                    .when(!save, |d| d.text_color(theme::text_muted()).child(help)),
            )
            .child(
                button("picker-native", native, false)
                    .on_click(|_, window, _| window.remove_window()),
            )
            .child(
                button("picker-cancel", cancel, false).on_click(move |_, window, _| {
                    let _ = target.command(2);
                    window.remove_window();
                }),
            )
            .child(button("picker-submit", action, true).on_click(cx.listener(
                move |workspace, _: &ClickEvent, _, cx| {
                    let view = workspace.active_view().read(cx);
                    let paths = if save {
                        view.current_path()
                            .map(Path::to_path_buf)
                            .into_iter()
                            .collect()
                    } else {
                        view.menu_targets()
                            .into_iter()
                            .filter_map(|(path, dir)| (!dir).then_some(path))
                            .collect()
                    };
                    send(paths, cx);
                },
            )))
            .into_any_element(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn standard_dialog_verbs() {
        for s in ["&Save", "&Guardar", "Сохранить", "保存(&S)"] {
            assert_eq!(classify(s), Some(true));
        }
        for s in ["&Open", "Abrir", "Открыть", "打开(&O)", "開く(&O)"] {
            assert_eq!(classify(s), Some(false));
        }
        for s in ["OK", "Print", "Delete", "Cancel"] {
            assert_eq!(classify(s), None);
        }
    }
    #[test]
    fn file_name_stays_in_chosen_folder() {
        let folder = Path::new(r"D:\Art");
        assert_eq!(
            destination(folder, "Foto ①.png").as_deref(),
            Some(r"D:\Art\Foto ①.png")
        );
        for bad in [
            "",
            "..",
            "a:b:c",
            "*.pdf",
            "%TEMP%",
            r"..\other.txt",
            r"D:\some.exe",
        ] {
            assert!(destination(folder, bad).is_none());
        }
    }
}

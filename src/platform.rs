//! Tout ce qui depend de Windows : installation, raccourcis, fenetre, ouverture de dossiers.

use std::path::{Path, PathBuf};
use std::process::Command;

pub fn detach(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0000_0008 | 0x0000_0200); // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
    }
    let _ = cmd;
}

#[cfg(windows)]
fn shell_open(what: &std::ffi::OsStr) {
    use windows::core::{w, HSTRING};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    unsafe {
        let _ = ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL);
    }
}

pub fn open_folder(p: &Path) {
    #[cfg(windows)]
    {
        if p.is_dir() {
            shell_open(p.as_os_str());
        }
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(p).spawn();
    }
}

/// Ouvre l'explorateur sur un fichier cree par l'app, deja selectionne.
pub fn reveal(p: &Path) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // un nom de fichier Windows ne contient jamais de guillemet
        let _ = Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", p.display())).spawn();
    }
    #[cfg(not(windows))]
    let _ = p;
}

pub fn os_version() -> String {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_LOCAL_MACHINE, RegKey};
        if let Ok(k) = RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") {
            let g = |n: &str| k.get_value::<String, _>(n).unwrap_or_default();
            return format!("{} build {}", g("DisplayVersion"), g("CurrentBuild"));
        }
    }
    "inconnu".into()
}

/// Lien Content Manager (acmanager://), uniquement l'ecran « rejoindre un serveur ».
pub fn open_cm(url: &str) {
    if !url.starts_with("acmanager://race/online/join?") {
        return;
    }
    #[cfg(windows)]
    {
        shell_open(std::ffi::OsStr::new(url));
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}
pub fn open_url(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://127.0.0.1")) {
        return;
    }
    #[cfg(windows)]
    {
        shell_open(std::ffi::OsStr::new(url));
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(url).spawn();
    }
}

/// Dossier Telechargements, meme deplace par l'utilisateur
pub fn downloads_dir() -> PathBuf {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        let v: Option<String> = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Shell Folders").and_then(|k| k.get_value("{374DE290-123F-4565-9164-39C4925E467B}")).ok();
        if let Some(d) = v.map(PathBuf::from).filter(|d| d.is_dir()) {
            return d;
        }
    }
    std::env::var_os("USERPROFILE").map(PathBuf::from).unwrap_or_else(crate::car::home_dir).join("Downloads")
}

pub const APP_NAME: &str = "AC Car Tuner";

pub fn install_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(crate::car::home_dir).join("Programs").join(APP_NAME)
}

pub fn installed_exe() -> PathBuf {
    install_dir().join(format!("{APP_NAME}.exe"))
}

fn same_path(a: &Path, b: &Path) -> bool {
    let n = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase().replace("\\\\?\\", "");
    n(a) == n(b)
}

pub fn start_menu_link() -> PathBuf {
    std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join("Microsoft")
        .join("Windows")
        .join("Start Menu")
        .join("Programs")
        .join(format!("{APP_NAME}.lnk"))
}

fn desktop_dir() -> PathBuf {
    let home = crate::car::home_dir();
    let d = home.join("Desktop");
    if d.is_dir() {
        return d;
    }
    for env in ["OneDrive", "OneDriveConsumer"] {
        if let Some(od) = std::env::var_os(env) {
            let p = PathBuf::from(od).join("Desktop");
            if p.is_dir() {
                return p;
            }
        }
    }
    d
}

/// Ecrit un raccourci .lnk avec l'API Windows (IShellLink), sans passer par un script.
#[cfg(windows)]
fn write_lnk(link: &Path, target: &Path) -> bool {
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    if let Some(dir) = link.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let res = (|| -> windows::core::Result<()> {
            let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            sl.SetPath(&HSTRING::from(target.as_os_str()))?;
            if let Some(dir) = target.parent() {
                sl.SetWorkingDirectory(&HSTRING::from(dir.as_os_str()))?;
            }
            sl.SetIconLocation(&HSTRING::from(target.as_os_str()), 0)?;
            sl.SetDescription(&HSTRING::from("Réglages des voitures d'Assetto Corsa"))?;
            let pf: IPersistFile = sl.cast()?;
            pf.Save(&HSTRING::from(link.as_os_str()), true)?;
            Ok(())
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        res.is_ok()
    }
}

/// Demande a l'explorateur de recharger les icones (apres changement de logo).
#[cfg(windows)]
fn notify_icons() {
    use windows::Win32::UI::Shell::{SHChangeNotify, SHCNE_ASSOCCHANGED, SHCNF_IDLIST};
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

fn links() -> [PathBuf; 2] {
    [start_menu_link(), desktop_dir().join(format!("{APP_NAME}.lnk"))]
}

/// Raccourcis menu Demarrer + Bureau vers l'exe installe.
pub fn make_shortcuts(target: &Path) -> Vec<String> {
    #[cfg(windows)]
    {
        let ls = links();
        for l in &ls {
            write_lnk(l, target);
        }
        notify_icons();
        return ls.iter().filter(|l| l.is_file()).map(|l| l.to_string_lossy().to_string()).collect();
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        vec![]
    }
}

/// Apres une mise a jour : reecrit les raccourcis existants et fait recharger les icones.
pub fn refresh_icons(target: &Path) {
    #[cfg(windows)]
    {
        for l in links().iter().filter(|l| l.is_file()) {
            write_lnk(l, target);
        }
        notify_icons();
    }
    let _ = target;
}

pub enum Boot {
    Continue,
    Exit,
}

/// Premier lancement depuis le dossier Telechargements : s'installe dans %LOCALAPPDATA%\Programs,
/// cree les raccourcis, puis se relance depuis la. Sinon, verifie que les raccourcis existent.
pub fn ensure_installed(portable: bool, store: &crate::car::Store) -> Boot {
    if !cfg!(windows) || portable {
        return Boot::Continue;
    }
    let Ok(me) = std::env::current_exe() else { return Boot::Continue };
    let target = installed_exe();
    if !same_path(&me, &target) {
        let _ = std::fs::create_dir_all(install_dir());
        // fichiers de l'ancienne version (Python) installee au meme endroit
        for f in ["ac_car_tuner.py", "ac_core.py", "ui.html", "creer_raccourci.ps1", "Arreter.bat", "Desinstaller.bat", "Installer et lancer.bat", "LISEZMOI.txt", "mise_a_jour.txt"] {
            let _ = std::fs::remove_file(install_dir().join(f));
        }
        let _ = std::fs::remove_dir_all(install_dir().join("__pycache__"));
        let copied = std::fs::copy(&me, &target).is_ok();
        // version compilee hors MSVC : la DLL de WebView2 doit suivre l'exe
        if let Some(dll) = me.parent().map(|d| d.join("WebView2Loader.dll")).filter(|d| d.is_file()) {
            let _ = std::fs::copy(dll, install_dir().join("WebView2Loader.dll"));
        }
        if copied || target.is_file() {
            make_shortcuts(&target);
            let mut cfg = store.load_config();
            cfg.insert("shortcuts_v".into(), crate::VERSION.into());
            let _ = store.save_config(&cfg);
            let mut c = Command::new(&target);
            c.args(std::env::args().skip(1));
            detach(&mut c);
            if c.spawn().is_ok() {
                return Boot::Exit;
            }
        }
        return Boot::Continue;
    }
    let cfg = store.load_config();
    if cfg.get("shortcuts_v").and_then(|v| v.as_str()) != Some(crate::VERSION) || !start_menu_link().is_file() {
        let t = target.clone();
        let root = store.root.clone();
        std::thread::spawn(move || {
            make_shortcuts(&t);
            let st = crate::car::Store::new(Some(root));
            let mut cfg = st.load_config();
            cfg.insert("shortcuts_v".into(), crate::VERSION.into());
            let _ = st.save_config(&cfg);
        });
    }
    Boot::Continue
}

/// Retire les raccourcis et les fichiers annexes. L'exe en cours ne peut pas s'effacer lui-meme
/// proprement : on ouvre son dossier pour que l'utilisateur le supprime apres fermeture.
pub fn uninstall() {
    for l in links() {
        let _ = std::fs::remove_file(l);
    }
    if cfg!(windows) {
        let dir = install_dir();
        let _ = std::fs::remove_file(dir.join("WebView2Loader.dll"));
        if let Ok(me) = std::env::current_exe() {
            let _ = std::fs::remove_file(crate::update::old_path(&me));
        }
        if let Some(parent) = dir.parent() {
            open_folder(parent);
        }
        #[cfg(windows)]
        notify_icons();
    }
}

// --------------------------------------------------------------------------- //
//  Fenetre
// --------------------------------------------------------------------------- //
pub enum WinMsg {
    Focus,
    Quit,
}

#[cfg(windows)]
pub fn run_window(url: String, data_dir: PathBuf, rx_setup: impl FnOnce(Box<dyn Fn(WinMsg) + Send + Sync>)) -> Result<(), String> {
    use std::fs;
    use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tao::window::{Icon, WindowBuilder};
    use wry::{WebContext, WebViewBuilder, WebViewBuilderExtWindows};

    let el = EventLoopBuilder::<WinMsg>::with_user_event().build();
    let proxy = el.create_proxy();
    rx_setup(Box::new(move |m| {
        let _ = proxy.send_event(m);
    }));
    let icon = Icon::from_rgba(include_bytes!("../assets/icon64.rgba").to_vec(), 64, 64).ok();
    // taille et position memorisees (sinon : adaptee a l'ecran)
    let geo_file = data_dir.join("fenetre.txt");
    let saved: Vec<f64> = fs::read_to_string(&geo_file).ok().map(|t| t.split_whitespace().filter_map(|x| x.parse().ok()).collect()).unwrap_or_default();
    let window = WindowBuilder::new()
        .with_title(APP_NAME)
        .with_inner_size(LogicalSize::new(1380.0, 900.0))
        .with_min_inner_size(LogicalSize::new(900.0, 600.0))
        .with_window_icon(icon)
        .with_visible(false)
        .build(&el)
        .map_err(|e| e.to_string())?;
    if let Some(mon) = window.current_monitor() {
        let sc = mon.scale_factor();
        let (mx, my) = (mon.position().x as f64, mon.position().y as f64);
        let (mw, mh) = (mon.size().width as f64, mon.size().height as f64);
        // place laissee a la barre des taches
        let (aw, ah) = (mw, mh - 48.0 * sc);
        let fits = |w: f64, h: f64| w <= aw && h <= ah;
        if saved.len() == 5 && saved[4] == 1.0 {
            window.set_maximized(true);
        } else if saved.len() == 5 && fits(saved[2], saved[3])
            && saved[0] >= mx - 8.0 && saved[1] >= my - 8.0 && saved[0] + saved[2] <= mx + mw + 8.0 && saved[1] + saved[3] <= my + mh + 8.0 {
            window.set_outer_position(PhysicalPosition::new(saved[0], saved[1]));
            window.set_inner_size(PhysicalSize::new(saved[2], saved[3]));
        } else {
            let (w, h) = (1380.0 * sc, 900.0 * sc);
            if w + 40.0 * sc > aw || h + 60.0 * sc > ah {
                window.set_maximized(true);
            } else {
                window.set_outer_position(PhysicalPosition::new(mx + (aw - w) / 2.0, my + (ah - h) / 2.0));
            }
        }
    }
    let save_geo = {
        let geo_file = geo_file.clone();
        move |w: &tao::window::Window| {
            let max = w.is_maximized();
            let (p, z) = (w.outer_position().unwrap_or(PhysicalPosition::new(0, 0)), w.inner_size());
            if !w.is_minimized() {
                let _ = fs::write(&geo_file, format!("{} {} {} {} {}", p.x, p.y, z.width, z.height, if max { 1 } else { 0 }));
            }
        }
    };
    let mut ctx = WebContext::new(Some(data_dir));
    let webview = WebViewBuilder::new_with_web_context(&mut ctx)
        .with_url(&url)
        .with_background_color((17, 18, 22, 255))
        .with_devtools(cfg!(debug_assertions))
        // « Coller » du clic droit ; la page ne vient que de l'app elle-meme (voir la navigation plus bas)
        .with_clipboard(true)
        // le menu et les raccourcis du navigateur (imprimer, recharger...) sont remplaces par ceux de l'app
        .with_default_context_menus(false)
        .with_browser_accelerator_keys(false)
        .with_new_window_req_handler(|u, _| {
            open_url(&u);
            wry::NewWindowResponse::Deny
        })
        .with_navigation_handler(|u| u.starts_with("http://127.0.0.1:") || u.starts_with("data:") || u.starts_with("blob:") || u == "about:blank")
        .build(&window)
        .map_err(|e| e.to_string())?;
    window.set_visible(true);
    el.run(move |event, _, cf| {
        *cf = ControlFlow::Wait;
        let _ = &webview;
        match event {
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                save_geo(&window);
                *cf = ControlFlow::Exit
            }
            Event::UserEvent(WinMsg::Quit) => {
                save_geo(&window);
                *cf = ControlFlow::Exit
            }
            Event::UserEvent(WinMsg::Focus) => {
                window.set_minimized(false);
                window.set_focus();
            }
            Event::LoopDestroyed => std::process::exit(0),
            _ => {}
        }
    });
}

/// Repli si WebView2 est absent : Edge en mode application (present sur Windows 10/11).
pub fn open_app_window(url: &str) -> bool {
    #[cfg(windows)]
    {
        let mut cands = vec![];
        for env in ["ProgramFiles(x86)", "ProgramFiles", "LOCALAPPDATA"] {
            if let Some(b) = std::env::var_os(env) {
                cands.push(PathBuf::from(b).join("Microsoft").join("Edge").join("Application").join("msedge.exe"));
            }
        }
        if let Some(e) = cands.into_iter().find(|p| p.is_file()) {
            return Command::new(e).arg(format!("--app={url}")).arg("--window-size=1380,900").spawn().is_ok();
        }
        open_url(url);
        true
    }
    #[cfg(not(windows))]
    {
        let _ = url;
        false
    }
}

/// Choix d'un dossier (fenetre Windows). None si annule.
pub fn pick_folder(title: &str) -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use windows::core::HSTRING;
        use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED};
        use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
        unsafe {
            let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let r = (|| -> windows::core::Result<PathBuf> {
                let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
                d.SetOptions(d.GetOptions()? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)?;
                d.SetTitle(&HSTRING::from(title))?;
                d.Show(None)?;
                let item = d.GetResult()?;
                let p = item.GetDisplayName(SIGDN_FILESYSPATH)?;
                let s = p.to_string().unwrap_or_default();
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
                Ok(PathBuf::from(s))
            })();
            if init.is_ok() {
                CoUninitialize();
            }
            r.ok().filter(|p| p.is_dir())
        }
    }
    #[cfg(not(windows))]
    {
        let _ = title;
        Some(crate::car::home_dir().join("Downloads")).filter(|p| p.is_dir()).or_else(|| Some(std::env::temp_dir()))
    }
}

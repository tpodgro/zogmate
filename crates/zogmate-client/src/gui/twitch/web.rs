//! Le lecteur de Twitch dans une page WebView2 : une fenêtre fille, posée sur
//! celle de Zogmate à la place de la tuile.

use eframe::egui;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};
use webview2_com::Microsoft::Web::WebView2::Win32::*;
use webview2_com::{
    CreateCoreWebView2ControllerCompletedHandler, CreateCoreWebView2EnvironmentCompletedHandler,
    FocusChangedEventHandler, NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, take_pwstr,
};
use windows::Win32::Foundation::{HWND, LPARAM, RECT};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, GetWindowTextW, IsWindowVisible};
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, PWSTR, Result, w};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use zogmate_client::net;

/// Twitch n'accepte son lecteur que sur un site en https qui dit son nom. La
/// page est dans l'application, sous le nom du site de Zogmate.
const SITE: PCWSTR = w!("zogmate.zogma.club");
const PAGE: &str = "https://zogmate.zogma.club/twitch.html";

/// Assez loin pour qu'aucun écran n'en montre rien.
const AWAY: i32 = -20_000;

/// Le temps que la vidéo démarre, avant de demander à la page de se faire
/// petite en mémoire.
const SETTLE: Duration = Duration::from_secs(20);

#[derive(Default)]
struct Shared {
    /// La page, une fois ouverte.
    page: RefCell<Option<ICoreWebView2Controller>>,
    error: RefCell<Option<String>>,
    /// Plus personne ne la regarde : elle se ferme dès son ouverture.
    closed: Cell<bool>,
    /// On vient d'y cliquer, et elle a gardé le clavier.
    clicked: Cell<bool>,
    focused: Cell<bool>,
}

pub struct Player {
    channel: String,
    ctx: egui::Context,
    shared: Rc<Shared>,
    /// Fenêtre où elle est posée, sa place, et si elle est montrée.
    host: Option<HWND>,
    at: Option<RECT>,
    visible: bool,
    /// Ce qu'on a demandé à la page : `Some(true)` si on l'entend.
    heard: Option<bool>,
    /// Quand la page a été montrée, et si elle est déjà en mémoire basse.
    since: Option<Instant>,
    lean: bool,
}

impl Player {
    pub fn new(channel: &str, ctx: &egui::Context) -> Self {
        Self {
            channel: channel.to_string(),
            ctx: ctx.clone(),
            shared: Rc::default(),
            host: None,
            at: None,
            visible: false,
            heard: None,
            since: None,
            lean: false,
        }
    }

    /// Pose le lecteur à cet endroit, en pixels. `window` : le titre de la
    /// fenêtre à part, sinon celle de l'application. Vrai une fois la page là.
    pub fn place(
        &mut self,
        window: Option<&str>,
        rect: egui::Rect,
    ) -> std::result::Result<bool, String> {
        if let Some(e) = &*self.shared.error.borrow() {
            return Err(e.clone());
        }
        let Some(host) = find_window(window) else {
            return Ok(false);
        };
        let first = self.host.is_none();
        let moved = self.host.replace(host) != Some(host);
        if first {
            if let Err(e) = start(&self.channel, host, &self.shared, &self.ctx) {
                tracing::warn!("WebView2 : {e}");
                fail(&self.shared, &self.ctx);
            }
            return Ok(false);
        }
        let page = self.shared.page.borrow();
        let Some(page) = &*page else { return Ok(false) };
        let at = RECT {
            left: rect.left().round() as i32,
            top: rect.top().round() as i32,
            right: rect.right().round() as i32,
            bottom: rect.bottom().round() as i32,
        };
        // SAFETY : la page vit sur ce fil, et `host` vient d'être trouvée.
        unsafe {
            if moved {
                let _ = page.SetParentWindow(host);
            }
            if self.at.replace(at) != Some(at) || moved || !self.visible {
                self.visible = page.SetBounds(at).is_ok();
            }
        }
        if !self.lean {
            let waited = self.since.get_or_insert_with(Instant::now).elapsed();
            if waited < SETTLE {
                self.ctx.request_repaint_after(SETTLE - waited);
            } else {
                self.lean = true;
                if let Err(e) = low_memory(page) {
                    tracing::info!("WebView2 sans mémoire basse : {e}");
                }
            }
        }
        Ok(true)
    }

    /// Le fait entendre, ou taire quel que soit le réglage du lecteur.
    pub fn listen(&mut self, on: bool) {
        if self.heard == Some(on) {
            return;
        }
        let page = self.shared.page.borrow();
        let Some(page) = &*page else { return };
        self.heard = Some(on);
        if let Err(e) = mute(page, !on) {
            tracing::info!("WebView2 sans coupure du son : {e}");
        }
        // Le clavier revient à Zogmate : le prochain clic dans ce lecteur se
        // verra, et les touches changent de chaîne.
        if !on
            && self.shared.focused.take()
            && let Some(host) = self.host
        {
            // SAFETY : `host` est une fenêtre de ce fil.
            unsafe { SetFocus(host.0) };
        }
    }

    /// Vient-on de cliquer dedans ?
    pub fn clicked(&self) -> bool {
        self.shared.clicked.take()
    }

    /// Le cache sans l'arrêter : posé hors de la fenêtre, car Twitch met en
    /// pause une page invisible.
    pub fn hide(&mut self) {
        if std::mem::take(&mut self.visible)
            && let Some(page) = &*self.shared.page.borrow()
            && let Some(at) = self.at
        {
            let away = RECT {
                left: AWAY,
                top: AWAY,
                right: AWAY + at.right - at.left,
                bottom: AWAY + at.bottom - at.top,
            };
            // SAFETY : la page vit sur ce fil.
            let _ = unsafe { page.SetBounds(away) };
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.shared.closed.set(true);
        if let Some(page) = self.shared.page.take() {
            // SAFETY : la page vit sur ce fil.
            let _ = unsafe { page.Close() };
        }
    }
}

/// Rend à Windows la mémoire dont la page ne se sert pas : la vidéo continue.
/// Un WebView2 trop ancien ne sait pas le faire, et reste comme avant.
fn low_memory(page: &ICoreWebView2Controller) -> Result<()> {
    // SAFETY : la page vit sur ce fil.
    unsafe {
        page.CoreWebView2()?
            .cast::<ICoreWebView2_19>()?
            .SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW)
    }
}

/// Coupe le son de la page. Un WebView2 trop ancien ne sait pas le faire.
fn mute(page: &ICoreWebView2Controller, on: bool) -> Result<()> {
    // SAFETY : la page vit sur ce fil.
    unsafe {
        page.CoreWebView2()?
            .cast::<ICoreWebView2_8>()?
            .SetIsMuted(on)
    }
}

/// Suit les clics dans la page : elle les garde pour elle, et prend le clavier.
fn watch_focus(
    page: &ICoreWebView2Controller,
    shared: &Rc<Shared>,
    ctx: &egui::Context,
) -> Result<()> {
    let (got, lost, ctx) = (shared.clone(), shared.clone(), ctx.clone());
    let mut token = 0;
    // SAFETY : la page vit sur ce fil, qui appelle aussi ces fonctions.
    unsafe {
        page.add_GotFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                got.clicked.set(true);
                got.focused.set(true);
                ctx.request_repaint();
                Ok(())
            })),
            &mut token,
        )?;
        page.add_LostFocus(
            &FocusChangedEventHandler::create(Box::new(move |_, _| {
                lost.focused.set(false);
                Ok(())
            })),
            &mut token,
        )
    }
}

fn fail(shared: &Shared, ctx: &egui::Context) {
    let text = "le lecteur Twitch a besoin de WebView2, un composant de Windows";
    *shared.error.borrow_mut() = Some(text.into());
    ctx.request_repaint();
}

/// La fenêtre de Zogmate, ou celle de ce titre : toutes sont sur ce fil.
fn find_window(title: Option<&str>) -> Option<HWND> {
    struct Search<'a> {
        title: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, out: LPARAM) -> BOOL {
        // SAFETY : `out` est la recherche ci-dessous, en vie pendant l'appel.
        unsafe {
            let search = &mut *(out.0 as *mut Search);
            let mut text = [0u16; 256];
            let n = GetWindowTextW(hwnd, &mut text) as usize;
            if IsWindowVisible(hwnd).as_bool()
                && String::from_utf16_lossy(&text[..n]) == search.title
            {
                search.found = Some(hwnd);
            }
            search.found.is_none().into()
        }
    }
    let mut search = Search {
        title: title.unwrap_or(super::super::WINDOW_TITLE),
        found: None,
    };
    // SAFETY : la recherche se termine avant le retour.
    let _ = unsafe {
        EnumThreadWindows(
            GetCurrentThreadId(),
            Some(each),
            LPARAM(&mut search as *mut _ as isize),
        )
    };
    search.found
}

/// Ouvre la page. La suite arrive par la file de messages de la fenêtre.
fn start(channel: &str, host: HWND, shared: &Rc<Shared>, ctx: &egui::Context) -> Result<()> {
    let dir = net::config_dir().join("twitch");
    let folder = dir.join("page");
    let _ = std::fs::create_dir_all(&folder);
    let _ = std::fs::write(folder.join("twitch.html"), include_str!("page.html"));
    let data = HSTRING::from(dir.join("donnees").as_os_str());
    let folder = HSTRING::from(folder.as_os_str());
    let url = HSTRING::from(format!("{PAGE}?channel={channel}"));
    let (shared, ctx) = (shared.clone(), ctx.clone());
    let opened = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
        move |result, environment| {
            let Some(environment) = environment.filter(|_| result.is_ok()) else {
                tracing::warn!("WebView2 : {result:?}");
                fail(&shared, &ctx);
                return Ok(());
            };
            let ready = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |result, page| {
                    match page.filter(|_| result.is_ok()) {
                        Some(page) if shared.closed.get() => unsafe { page.Close()? },
                        Some(page) => match prepare(&page, &folder, &url) {
                            Ok(()) => {
                                if let Err(e) = watch_focus(&page, &shared, &ctx) {
                                    tracing::info!("WebView2 : {e}");
                                }
                                *shared.page.borrow_mut() = Some(page);
                            }
                            Err(e) => {
                                tracing::warn!("WebView2 : {e}");
                                fail(&shared, &ctx);
                            }
                        },
                        None => {
                            tracing::warn!("WebView2 : {result:?}");
                            fail(&shared, &ctx);
                        }
                    }
                    ctx.request_repaint();
                    Ok(())
                },
            ));
            // SAFETY : sur le fil de la fenêtre, comme tout ce module.
            unsafe { environment.CreateCoreWebView2Controller(host, &ready) }
        },
    ));
    // SAFETY : appelée sur le fil de la fenêtre, qui lit ses messages.
    unsafe { CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), &data, None, &opened) }
}

/// Règle la page, puis va sur celle du lecteur. Elle ne peut rien ouvrir
/// d'autre : les liens partent dans le navigateur.
fn prepare(page: &ICoreWebView2Controller, folder: &HSTRING, url: &HSTRING) -> Result<()> {
    // SAFETY : objets COM de ce fil ; les chaînes reçues sont libérées par
    // `take_pwstr`.
    unsafe {
        let web = page.CoreWebView2()?;
        let settings = web.Settings()?;
        settings.SetAreDevToolsEnabled(false)?;
        settings.SetAreDefaultContextMenusEnabled(false)?;
        settings.SetIsStatusBarEnabled(false)?;
        settings.SetIsWebMessageEnabled(false)?;
        settings.SetAreHostObjectsAllowed(false)?;
        web.cast::<ICoreWebView2_3>()?
            .SetVirtualHostNameToFolderMapping(
                SITE,
                folder,
                COREWEBVIEW2_HOST_RESOURCE_ACCESS_KIND_DENY_CORS,
            )?;
        let mut token = 0;
        web.add_NavigationStarting(
            &NavigationStartingEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut to = PWSTR::null();
                args.Uri(&mut to)?;
                args.SetCancel(!take_pwstr(to).starts_with(PAGE))
            })),
            &mut token,
        )?;
        web.add_NewWindowRequested(
            &NewWindowRequestedEventHandler::create(Box::new(|_, args| {
                let Some(args) = args else { return Ok(()) };
                args.SetHandled(true)?;
                let mut to = PWSTR::null();
                args.Uri(&mut to)?;
                let mut asked = BOOL::default();
                args.IsUserInitiated(&mut asked)?;
                let to = take_pwstr(to);
                if asked.as_bool() && to.starts_with("https://") {
                    let _ = open::that_detached(to);
                }
                Ok(())
            })),
            &mut token,
        )?;
        web.add_PermissionRequested(
            &PermissionRequestedEventHandler::create(Box::new(|_, args| match args {
                Some(args) => args.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY),
                None => Ok(()),
            })),
            &mut token,
        )?;
        web.Navigate(url)
    }
}

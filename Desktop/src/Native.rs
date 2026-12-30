use crate::{
    Board::{Action, Board, Effect, Menu},
    Bridge,
    Config::Config,
    Paint::{Align, Draw, Layer, Style, Type, R},
    Protocol::{Phase, Player},
    Runtime::{Notice, Workers, UPDATE},
    Saved::Saved,
    Service::{Profile, Request, ResponseUi},
    Vault::{Key, Wipe},
    View::{Field, Scene},
};
use qck_native_app::{
    AppIdentity, Dpi,
    Windows::{self, Wide},
};
use std::{
    cell::{Cell, RefCell},
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

mod Placement;
mod Qa;
const APPLY: u32 = WM_APP + 1;
const FILTER: usize = 101;
const SECRET: usize = 102;
const BOOKMARKS: usize = 103;
const FIRST: usize = 200;
const CLEAR_NOTE: usize = 1;
const HIDE_TOAST: usize = 2;
const CLOCK: usize = 3;
const PROFILE_EXPIRY: usize = 4;
const WINDOW_STYLE: u32 = WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN;

struct Context {
    Window: Cell<HWND>,
    Toast: Cell<HWND>,
    ToastLayer: RefCell<Option<Rc<Layer>>>,
    Filter: Cell<HWND>,
    FindPlayer: Cell<HWND>,
    Secret: Cell<HWND>,
    Buttons: RefCell<Vec<HWND>>,
    State: RefCell<Board>,
    Theme: RefCell<Rc<Style>>,
    Scene: RefCell<Option<Rc<Scene>>>,
    Workers: RefCell<Option<Workers>>,
    Hot: RefCell<Option<Action>>,
    Focus: RefCell<Option<Action>>,
    PressedTile: RefCell<Option<Action>>,
    Expiry: Cell<Option<u64>>,
    Queued: Cell<bool>,
    Topmost: Cell<bool>,
    Keyboard: Cell<bool>,
    Failed: Cell<bool>,
    Smoke: bool,
    DirtyTheme: Cell<bool>,
    RevealTab: Cell<bool>,
    Wheel: Cell<i32>,
    Position: Cell<Option<Placement::Bounds>>,
}

impl Context {
    fn New(State: Board, Smoke: bool) -> Result<Self, String> {
        let Style = Style::New(Dpi::New(96)?, Windows::ResolvePalette(State.Settings.Theme))?;
        Ok(Self {
            Window: Cell::new(null_mut()),
            Toast: Cell::new(null_mut()),
            ToastLayer: RefCell::new(None),
            Filter: Cell::new(null_mut()),
            FindPlayer: Cell::new(null_mut()),
            Secret: Cell::new(null_mut()),
            Buttons: RefCell::new(vec![]),
            State: RefCell::new(State),
            Theme: RefCell::new(Rc::new(Style)),
            Scene: RefCell::new(None),
            Workers: RefCell::new(None),
            Hot: RefCell::new(None),
            Focus: RefCell::new(None),
            PressedTile: RefCell::new(None),
            Expiry: Cell::new(None),
            Queued: Cell::new(false),
            Topmost: Cell::new(false),
            Keyboard: Cell::new(false),
            Failed: Cell::new(false),
            Smoke,
            DirtyTheme: Cell::new(true),
            RevealTab: Cell::new(true),
            Wheel: Cell::new(0),
            Position: Cell::new(None),
        })
    }
    fn Queue(&self) {
        if !self.Queued.replace(true) {
            unsafe {
                PostMessageW(self.Window.get(), APPLY, 0, 0);
            }
        }
    }
    fn Note(&self, Text: impl Into<String>) {
        self.State.borrow_mut().Notice = Some(Text.into());
        unsafe {
            SetTimer(self.Window.get(), CLEAR_NOTE, 3300, None);
        }
        self.Queue();
    }
    fn Child(&self, Class: &str, Text: &str, Id: usize, Flags: u32) -> Result<HWND, String> {
        let Handle = unsafe {
            CreateWindowExW(
                0,
                Wide(Class).as_ptr(),
                Wide(Text).as_ptr(),
                WS_CHILD | WS_TABSTOP | Flags,
                0,
                0,
                1,
                1,
                self.Window.get(),
                Id as HMENU,
                GetModuleHandleW(null()),
                null(),
            )
        };
        if Handle.is_null() {
            Err("Could not create a Windows control.".into())
        } else {
            Ok(Handle)
        }
    }
    fn Edits(&self) -> Result<(), String> {
        let Search = self.Child("EDIT", "", FILTER, ES_AUTOHSCROLL as u32)?;
        let FindPlayer = self.Child("EDIT", "", BOOKMARKS, ES_AUTOHSCROLL as u32)?;
        self.FindPlayer.set(FindPlayer);
        let Key = self.Child("EDIT", "", SECRET, (ES_AUTOHSCROLL | ES_PASSWORD) as u32)?;
        self.Filter.set(Search);
        self.Secret.set(Key);
        unsafe {
            SendMessageW(Search, EM_SETLIMITTEXT, 32, 0);
            SendMessageW(FindPlayer, EM_SETLIMITTEXT, 32, 0);
            SendMessageW(
                FindPlayer,
                EM_SETCUEBANNER,
                0,
                Wide("Find a saved player").as_ptr() as isize,
            );
            SendMessageW(Key, EM_SETLIMITTEXT, 130, 0);
            SendMessageW(Key, EM_SETPASSWORDCHAR, 0x25cf, 0);
            SendMessageW(Search, EM_SETCUEBANNER, 0, Wide("Filter players").as_ptr() as isize);
            if crate::DEVELOPMENT_API {
                SendMessageW(Key, EM_SETCUEBANNER, 0, Wide("Development key").as_ptr() as isize);
            }
        }
        Ok(())
    }
    fn Current(&self) -> Option<Rc<Scene>> {
        self.Scene.borrow().clone()
    }
    fn Action(&self, H: HWND) -> Option<Action> {
        if H.is_null() {
            return None;
        }
        let Index = self.Buttons.borrow().iter().position(|W| *W == H)?;
        self.Current()?.Targets.get(Index).map(|T| T.Action.clone())
    }

    fn Rebuild(&self) -> Result<(), String> {
        self.Queued.set(false);
        let W = self.Window.get();
        let mut Frame: RECT = unsafe { zeroed() };
        unsafe {
            if IsIconic(W) != 0 || GetClientRect(W, &mut Frame) == 0 || Frame.right < 2 || Frame.bottom < 2 {
                return Ok(());
            }
        }
        let D = Dpi::New(unsafe { GetDpiForWindow(W) }.max(96))?;
        let Config = self.State.borrow().Settings;
        let Old = self.Theme.borrow().clone();
        let Replace = self.DirtyTheme.replace(false) || Old.D != D;
        let Theme = if Replace {
            let P = Windows::ResolvePalette(Config.Theme);
            if P == Old.P && Old.D == D {
                Old.clone()
            } else {
                Rc::new(Style::New(D, P)?)
            }
        } else {
            Old.clone()
        };
        self.Theme.replace(Theme.clone());
        if Replace {
            unsafe {
                Windows::ApplyCaption(W, Theme.P);
                for H in [self.Filter.get(), self.Secret.get(), self.FindPlayer.get()] {
                    SendMessageW(H, WM_SETFONT, Theme.Font(Type::Body) as usize, 0);
                }
            }
        }
        let Previous = self.Current();
        // Expiry only invalidates the local view. It must never refresh player data.
        let At = crate::Service::Now();
        let Expiry = self.State.borrow().NextExpiry(At);
        if self.Expiry.replace(Expiry) != Expiry {
            unsafe {
                KillTimer(W, PROFILE_EXPIRY);
                if let Some(When) = Expiry {
                    let Delay = When.saturating_sub(At).min(crate::Stats::TTL) as u32 * 1000;
                    SetTimer(W, PROFILE_EXPIRY, Delay, None);
                }
            }
        }
        let Build = || {
            let B = self.State.borrow();
            let Hot = self.Hot.borrow();
            let Focus = self.Focus.borrow();
            Scene::Render(&B, &Theme, Frame.right, Frame.bottom, Hot.as_ref(), Focus.as_ref())
        };
        let mut New = Build()?;
        let Reveal = self.RevealTab.replace(false) || Previous.as_ref().is_some_and(|S| S.Capacity != New.Capacity);
        if Reveal {
            let Changed = {
                let mut B = self.State.borrow_mut();
                if let Some(I) = B.Tabs.iter().position(|T| Some(T.Row.Identity()) == B.Active) {
                    let First = if I < New.FirstTab {
                        I
                    } else if I >= New.FirstTab + New.Capacity {
                        I + 1 - New.Capacity
                    } else {
                        New.FirstTab
                    };
                    B.FirstTab = First;
                    First != New.FirstTab
                } else {
                    false
                }
            };
            if Changed {
                New = Build()?;
            }
        }
        {
            let mut B = self.State.borrow_mut();
            B.Scroll = New.Scroll;
            B.FirstTab = New.FirstTab;
        }
        let Next = Rc::new(New);
        let Focused = unsafe { GetFocus() };
        let KeepFocus = self.Action(Focused).filter(|Cmd| matches!(Cmd, Action::Open(_)));
        self.Scene.replace(Some(Next.clone()));
        let mut Handles = self.Buttons.borrow().clone();
        while Handles.len() < Next.Targets.len() {
            let Index = Handles.len();
            let H = self.Child("BUTTON", "", FIRST + Index, (BS_OWNERDRAW | BS_NOTIFY) as u32)?;
            Handles.push(H);
        }
        self.Buttons.replace(Handles.clone());
        let Show = |H: HWND, A: RECT| unsafe {
            SetWindowPos(
                H,
                null_mut(),
                A.left,
                A.top,
                A.right - A.left,
                A.bottom - A.top,
                SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW | SWP_NOREDRAW,
            );
        };
        unsafe {
            for (I, H) in Handles.iter().copied().enumerate() {
                let Before = Previous.as_ref().and_then(|S| S.Targets.get(I));
                if let Some(Item) = Next.Targets.get(I) {
                    if Before.is_none_or(|T| T.Label != Item.Label) {
                        SetWindowTextW(H, Wide(&Item.Label).as_ptr());
                    }
                    if Replace || Before.is_none_or(|T| T.Area != Item.Area) {
                        Show(H, Item.Area.Physical(D));
                    }
                } else if Before.is_some() {
                    ShowWindow(H, SW_HIDE);
                }
            }
            // Reordering a live grid must keep keyboard copy/open on the same player.
            if let Some(Old) = KeepFocus {
                if GetActiveWindow() == W && GetFocus() == Focused && self.Action(Focused).as_ref() != Some(&Old) {
                    let Dest = Next
                        .Targets
                        .iter()
                        .position(|Item| Item.Action == Old)
                        .map_or(W, |I| Handles[I]);
                    SetFocus(Dest);
                }
            }
            for (Field, H) in [
                (Field::Search, self.Filter.get()),
                (Field::Key, self.Secret.get()),
                (Field::Bookmarks, self.FindPlayer.get()),
            ] {
                if let Some((_, Area)) = Next.Field.filter(|(F, _)| *F == Field) {
                    if Replace || Previous.as_ref().and_then(|S| S.Field) != Next.Field {
                        Show(H, Area.Physical(D));
                    }
                } else if Previous.as_ref().and_then(|S| S.Field).is_some_and(|(F, _)| F == Field) {
                    ShowWindow(H, SW_HIDE);
                }
            }
            if !self.Smoke && self.Topmost.replace(Config.Topmost) != Config.Topmost {
                SetWindowPos(
                    W,
                    if Config.Topmost { HWND_TOPMOST } else { HWND_NOTOPMOST },
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                );
            }
            if Replace {
                Windows::Invalidate(W);
            } else {
                RedrawWindow(W, null(), null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
            }
        }
        Ok(())
    }

    fn Cue(&self, Command: Action) {
        let Reveal = matches!(
            Command,
            Action::Open(_)
                | Action::SavedPlayer(_)
                | Action::Select(_)
                | Action::Close(_)
                | Action::Home
                | Action::Back
        );
        let Old = self.State.borrow().Menu;
        let Results = self.State.borrow_mut().Act(Command);
        let Page = self.State.borrow().Menu;
        if Old == Some(Menu::Api) && Page != Old {
            self.EmptyKey();
        }
        if Page != Old {
            unsafe {
                if crate::STATS && Page == Some(Menu::Api) {
                    SetTimer(self.Window.get(), CLOCK, 1500, None);
                } else {
                    KillTimer(self.Window.get(), CLOCK);
                }
            }
        }
        if Reveal {
            self.RevealTab.set(true);
        }
        self.Effects(Results);
    }

    fn EmptyKey(&self) {
        unsafe {
            SetWindowTextW(self.Secret.get(), Wide("").as_ptr());
            SendMessageW(self.Secret.get(), EM_EMPTYUNDOBUFFER, 0, 0);
        }
    }
    fn ReadKey(&self) -> Option<Key> {
        let mut Text = [0u16; 132];
        let Size = unsafe { GetWindowTextW(self.Secret.get(), Text.as_mut_ptr(), Text.len() as i32) } as usize;
        let Bytes = Text[..Size].iter().map(|C| u8::try_from(*C).unwrap_or(0)).collect();
        Wipe(&mut Text);
        self.EmptyKey();
        Key::Read(Bytes)
    }

    fn Api(&self, Request: Request) {
        if !crate::STATS {
            return;
        }
        let Failed = self.Workers.borrow().as_ref().and_then(|W| W.Api(Request).err());
        if let Some(Rejected) = Failed {
            let mut B = self.State.borrow_mut();
            match Rejected {
                Request::Lookup(Who) => B.Report(ResponseUi::Profile(Who, Profile::Offline)),
                Request::Set(_) | Request::Remove => B.SavingKey = false,
                #[cfg(feature = "hosted")]
                Request::Transfer(..) => B.Transferring = false,
                _ => {}
            }
            B.Notice = Some("The service is busy. Try again shortly.".into());
        }
    }
    fn Effects(&self, Actions: Vec<Effect>) {
        for E in Actions {
            match E {
                Effect::Save(C) => {
                    self.DirtyTheme.set(true);
                    if self.Workers.borrow().as_ref().is_some_and(|W| !W.Save(C)) {
                        self.State.borrow_mut().SettingsError = true;
                        self.Note("Could not save settings.");
                    }
                }
                Effect::Api(R) => self.Api(R),
                Effect::Store(Data) => {
                    if self.Workers.borrow().as_ref().is_some_and(|W| !W.Store(Data)) {
                        self.State.borrow_mut().SavedError = true;
                        self.Note("Could not save games or players.");
                    }
                }
                Effect::Copy(Text, Label) => {
                    if self.Workers.borrow().as_ref().is_some_and(|W| !W.Copy(Text, Label)) {
                        self.Note("Clipboard is busy.");
                    }
                }
                Effect::ResetSearch => unsafe {
                    SetWindowTextW(self.Filter.get(), Wide("").as_ptr());
                },
                Effect::ResetBookmarks => unsafe {
                    SetWindowTextW(self.FindPlayer.get(), Wide("").as_ptr());
                },
                Effect::ReadKey => {
                    if let Some(K) = self.ReadKey() {
                        self.State.borrow_mut().SavingKey = true;
                        self.Api(Request::Set(K));
                    } else {
                        self.Note("Paste a valid API key first.");
                    }
                }
                Effect::Popup(P, Death, Final) => {
                    if !self.Smoke {
                        self.ShowPopup(&P, Death, Final);
                    }
                }
            }
        }
        if self.State.borrow().Notice.is_some() {
            unsafe {
                SetTimer(self.Window.get(), CLEAR_NOTE, 3400, None);
            }
        }
        self.Queue();
    }
    fn Incoming(&self) {
        loop {
            let Next = self.Workers.borrow().as_ref().and_then(|W| W.Mail.try_recv().ok());
            match Next {
                Some(Notice::Game(F)) => {
                    let End = F.State != Phase::Playing;
                    let Was = self.State.borrow().Active.clone();
                    let Effects = self.State.borrow_mut().Input(F);
                    if Was != self.State.borrow().Active {
                        self.RevealTab.set(true);
                    }
                    if End {
                        self.HidePopup();
                    }
                    self.Effects(Effects);
                }
                Some(Notice::Api(R)) => {
                    let Toast = matches!(R, ResponseUi::CacheError | ResponseUi::Key(_) | ResponseUi::Cleared(_));
                    #[cfg(feature = "hosted")]
                    let Toast = Toast || matches!(R, ResponseUi::Archive(..));
                    #[cfg(feature = "hosted")]
                    let Persist = matches!(&R,ResponseUi::Archive(Owner,crate::Service::Archive::Data(_)) if {
                        let B=self.State.borrow();
                        B.Health.Owner==Some(*Owner)&&!B.Demo()&&!B.SavedUnreadable
                    });
                    if let ResponseUi::Health(H) = &R {
                        let B = self.State.borrow();
                        if *H == B.Health && H.Until == 0 {
                            continue;
                        }
                    }
                    self.State.borrow_mut().Report(R);
                    #[cfg(feature = "hosted")]
                    if Persist {
                        let Copy = self.State.borrow().Saved.clone();
                        self.Effects(vec![Effect::Store(Copy)]);
                    }
                    if Toast {
                        unsafe {
                            SetTimer(self.Window.get(), CLEAR_NOTE, 3200, None);
                        }
                    }
                    self.Queue();
                }
                Some(Notice::Copied(Succeeded, Label)) => self.Note(if Succeeded {
                    Label
                } else {
                    "Clipboard is busy. Try again.".into()
                }),
                Some(Notice::Saved(Succeeded)) => {
                    self.State.borrow_mut().SettingsError = !Succeeded;
                    if !Succeeded {
                        self.Note("Could not save settings. Check the data folder.");
                    } else {
                        self.Queue();
                    }
                }
                Some(Notice::Stored(Succeeded)) => {
                    self.State.borrow_mut().SavedError = !Succeeded;
                    if Succeeded {
                        self.Queue();
                    } else {
                        self.Note("Could not save games or players.");
                    }
                }
                None => break,
            }
        }
    }
    fn Scroll(&self, By: i32) {
        let Max = self.Current().map_or(0, |S| S.Max);
        let mut B = self.State.borrow_mut();
        let To = (B.Scroll + By).clamp(0, Max);
        if To != B.Scroll {
            B.Scroll = To;
            self.Hot.replace(None);
            self.Queue();
        }
    }
}

impl Context {
    fn ShowPopup(&self, Player: &Player, Death: bool, Final: bool) {
        let H = self.Toast.get();
        if H.is_null() {
            return;
        }
        let Theme = self.Theme.borrow().clone();
        let D = Theme.D;
        let W = D.Scale(302);
        let Height = D.Scale(82);
        let Ok(Layer) = Layer::New(W, Height) else {
            return;
        };
        let Draw = Draw {
            Layer: &Layer,
            S: &Theme,
        };
        Draw.Box(R(0, 0, 303, 83), Theme.P.Surface);
        Draw.Box(R(0, 0, 4, 82), Theme.Team(Player.Team));
        Draw.Face(R(18, 17, 48, 48), Player, false);
        let Event = match (Death, Final) {
            (true, true) => "Final death to",
            (true, false) => "Killed by",
            (false, true) => "Your final kill",
            (false, false) => "You killed",
        };
        Draw.Text(R(80, 11, 210, 24), Event, Type::Small, Theme.P.Muted, Align::Start);
        let Highlight = self.State.borrow().FlagMode(Player).is_some();
        Draw.PlayerName(
            R(80, 34, 210, 33),
            &Player.Name,
            Type::Heading,
            Theme.P.Text,
            Align::Start,
            Highlight,
        );
        self.ToastLayer.replace(Some(Rc::new(Layer)));
        unsafe {
            let Wnd = self.Window.get();
            let Monitor = MonitorFromWindow(Wnd, MONITOR_DEFAULTTONEAREST);
            let mut Info: MONITORINFO = zeroed();
            Info.cbSize = size_of::<MONITORINFO>() as u32;
            if GetMonitorInfoW(Monitor, &mut Info) == 0 {
                return;
            }
            let Area = Info.rcWork;
            SetWindowPos(
                H,
                HWND_TOPMOST,
                Area.right - W - D.Scale(16),
                Area.bottom - Height - D.Scale(16),
                W,
                Height,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            InvalidateRect(H, null(), 0);
            SetTimer(Wnd, HIDE_TOAST, 3500, None);
        }
    }
    fn HidePopup(&self) {
        unsafe {
            KillTimer(self.Window.get(), HIDE_TOAST);
            let H = self.Toast.get();
            if !H.is_null() && self.ToastLayer.borrow().is_some() {
                ShowWindow(H, SW_HIDE);
            }
        }
        self.ToastLayer.replace(None);
    }

    fn Mouse(&self, M: &MSG) -> bool {
        match M.message {
            WM_MOUSEMOVE => {
                let Action = self.Action(M.hwnd);
                if Action != *self.Hot.borrow() {
                    if Action.is_some() {
                        let mut Tracking = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: M.hwnd,
                            dwHoverTime: 0,
                        };
                        unsafe {
                            TrackMouseEvent(&mut Tracking);
                        }
                    }
                    self.Hot.replace(Action);
                    self.Queue();
                }
            }
            WM_MOUSELEAVE => {
                if self.Hot.replace(None).is_some() {
                    self.Queue();
                }
            }
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                self.PressedTile.replace(self.Action(M.hwnd).filter(|A| {
                    matches!(
                        A,
                        Action::Open(_)
                            | Action::TeamStats(_)
                            | Action::Retry(_)
                            | Action::TeamValue(..)
                            | Action::Select(_)
                            | Action::Close(_)
                            | Action::CopyTeam
                            | Action::CopyName(_)
                            | Action::SavedPlayer(_)
                            | Action::SavePlayer(_)
                            | Action::Remember(_)
                            | Action::Shelf(_)
                            | Action::Delete(_)
                    )
                }));
                if self.Keyboard.replace(false) {
                    self.Focus.replace(None);
                    self.Queue();
                }
            }
            WM_LBUTTONUP | WM_RBUTTONUP => {
                let Current = self.Action(M.hwnd);
                if let Some(Pressed) = self.PressedTile.take() {
                    if Some(Pressed) != Current {
                        // A live final can replace the tile between mouse down and up.
                        if M.message == WM_LBUTTONUP && unsafe { GetCapture() } == M.hwnd {
                            unsafe {
                                SendMessageW(M.hwnd, WM_CANCELMODE, 0, 0);
                            }
                        }
                        return true;
                    }
                }
                if M.message == WM_LBUTTONUP {
                    return false;
                }
                if let Some(Action::Open(Id) | Action::Select(Id) | Action::SavedPlayer(Id)) = Current {
                    if self.State.borrow().Settings.RightClick {
                        self.Cue(Action::CopyName(Id));
                        return true;
                    }
                }
            }
            WM_MBUTTONUP => {
                if let Some(Action::Select(Id) | Action::Close(Id)) = self.Action(M.hwnd) {
                    self.Cue(Action::Close(Id));
                    return true;
                }
            }
            WM_MOUSEWHEEL => {
                let Value = self.Wheel.get() + ((M.wParam >> 16) as i16) as i32;
                self.Wheel.set(Value % 120);
                self.Scroll(-Value / 120 * 72);
                return true;
            }
            _ => {}
        }
        false
    }
    fn KeyDown(&self, Key: u16, H: HWND, Repeat: bool) -> bool {
        let Ctrl = unsafe { GetKeyState(VK_CONTROL as i32) < 0 };
        let Shift = unsafe { GetKeyState(VK_SHIFT as i32) < 0 };
        let Field = H == self.Filter.get() || H == self.Secret.get() || H == self.FindPlayer.get();
        let Menu = self.State.borrow().Menu;
        let Personal = self.State.borrow().OnMe();
        let Active = self.State.borrow().ActiveTab().map(|T| T.Row.Identity());
        self.Keyboard.set(true);
        if Ctrl {
            match Key {
                VK_TAB if Menu.is_none() => {
                    let Actions = self.State.borrow_mut().Cycle(Shift);
                    self.RevealTab.set(true);
                    self.Effects(Actions);
                    return true;
                }
                VK_W if Menu.is_none() => {
                    if Shift {
                        self.Cue(Action::CloseAll);
                    } else if Personal || self.State.borrow().OnTeam() {
                        self.Cue(Action::Home);
                    } else if let Some(Id) = Active {
                        self.Cue(Action::Close(Id));
                    }
                    return true;
                }
                VK_M if Menu.is_none() => {
                    if !Repeat {
                        self.Cue(Action::Me);
                    }
                    return true;
                }
                VK_T if Menu.is_none() => {
                    if !Repeat {
                        self.Cue(Action::Team);
                    }
                    return true;
                }
                VK_D if Menu.is_none() && !Field => {
                    let Target = Active.or_else(|| match self.Action(H) {
                        Some(Action::Open(Id)) => Some(Id),
                        _ => None,
                    });
                    if let Some(Who) = Target {
                        if !Repeat {
                            self.Cue(if Personal {
                                Action::Remember(Who)
                            } else {
                                Action::SavePlayer(Who)
                            });
                        }
                        return true;
                    }
                    return false;
                }
                VK_F if Menu == Some(Menu::Library) => {
                    self.Cue(Action::Shelf(crate::Saved::Section::Players));
                    if self.Rebuild().is_ok()
                        && self
                            .Current()
                            .is_some_and(|S| matches!(S.Field, Some((Field::Bookmarks, _))))
                    {
                        unsafe {
                            SetFocus(self.FindPlayer.get());
                            SendMessageW(self.FindPlayer.get(), EM_SETSEL, 0, -1);
                        }
                    }
                    return true;
                }
                VK_F if Menu.is_none() => {
                    self.Cue(Action::Home);
                    if self.Rebuild().is_ok()
                        && self
                            .Current()
                            .is_some_and(|S| matches!(S.Field, Some((Field::Search, _))))
                    {
                        unsafe {
                            SetFocus(self.Filter.get());
                            SendMessageW(self.Filter.get(), EM_SETSEL, 0, -1);
                        }
                    }
                    return true;
                }
                VK_C if !Field && Menu.is_none() => {
                    if let Some(Id) = Active {
                        self.Cue(if Shift { Action::CopyStats } else { Action::CopyName(Id) });
                        return true;
                    }
                    if let Some(Action::Open(Id)) = self.Action(H) {
                        self.Cue(Action::CopyName(Id));
                        return true;
                    }
                }
                VK_OEM_COMMA => {
                    self.Cue(Action::Settings(Menu::Layout));
                    return true;
                }
                _ => {}
            }
        }
        match Key {
            VK_ESCAPE => {
                if self.State.borrow().Confirmation.is_some() {
                    self.Cue(Action::Cancel);
                } else if Menu == Some(Menu::Library)
                    && self.State.borrow().Shelf == crate::Saved::Section::Players
                    && !self.State.borrow().PlayerFilter.is_empty()
                {
                    self.Cue(Action::ClearBookmarks);
                } else if Menu.is_some() {
                    self.Cue(Action::Back);
                } else if self.State.borrow().Comparing() {
                    self.Cue(Action::Compare);
                } else if Active.is_some() && self.State.borrow().Pin == crate::Board::Pinned::Team {
                    self.Cue(Action::Team);
                } else if Active.is_some() || Personal || self.State.borrow().OnTeam() {
                    self.Cue(Action::Home);
                } else {
                    self.Cue(Action::ClearSearch);
                }
                return true;
            }
            // Holding Enter must not repeat a request when a fast failure
            // restores the Retry button under the keyboard focus.
            VK_RETURN if Repeat => return true,
            VK_RETURN => {
                if H == self.Secret.get() {
                    self.Cue(Action::SaveKey);
                } else if H == self.FindPlayer.get() {
                    let First = self.State.borrow().Bookmarks().first().map(|P| P.Who.clone());
                    if let Some(Who) = First {
                        self.Cue(Action::SavedPlayer(Who));
                    }
                } else if H == self.Filter.get() {
                    let Id = self.State.borrow().Visible().first().map(|P| P.Identity());
                    if let Some(Id) = Id {
                        self.Cue(Action::Open(Id));
                    }
                } else if let Some(Cmd) = self.Action(H) {
                    self.Cue(Cmd);
                }
                return true;
            }
            VK_PRIOR | VK_NEXT => {
                let Height = self
                    .Current()
                    .map_or(280, |S| S.Layer.Height * 96 / S.D.Value() as i32 - 205);
                self.Scroll(if Key == VK_PRIOR { -Height } else { Height });
                return true;
            }
            VK_HOME | VK_END if !Field => {
                self.Scroll(if Key == VK_HOME { -100000 } else { 100000 });
                return true;
            }
            VK_UP | VK_DOWN if !Field => {
                self.Scroll(if Key == VK_UP { -56 } else { 56 });
                return true;
            }
            _ => {}
        }
        false
    }

    fn Command(&self, Id: usize, Code: u32, H: HWND) {
        if matches!(Id, FILTER | BOOKMARKS) && Code == EN_CHANGE {
            let mut Text = [0u16; 40];
            let N = unsafe { GetWindowTextW(H, Text.as_mut_ptr(), 40) } as usize;
            let S = String::from_utf16_lossy(&Text[..N]);
            let mut Board = self.State.borrow_mut();
            let Target = if Id == FILTER {
                &mut Board.Filter
            } else {
                &mut Board.PlayerFilter
            };
            if S != *Target {
                *Target = S;
                Board.Scroll = 0;
                self.Queue();
            }
        } else if Id >= FIRST {
            match Code {
                BN_CLICKED => {
                    if let Some(Go) = self.Action(H) {
                        self.Cue(match Go {
                            Action::Open(Id) if unsafe { GetKeyState(VK_CONTROL as i32) < 0 } => {
                                Action::SavePlayer(Id)
                            }
                            Other => Other,
                        });
                    }
                }
                BN_SETFOCUS | BN_KILLFOCUS => {
                    let Next = if Code == BN_SETFOCUS && self.Keyboard.get() {
                        self.Action(H)
                    } else {
                        None
                    };
                    if self.Focus.replace(Next.clone()) != Next {
                        self.Queue();
                    }
                }
                _ => {}
            }
        }
    }
}

unsafe extern "system" fn Proc(W: HWND, M: u32, A: usize, B: isize) -> isize {
    let Result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { Dispatch(W, M, A, B) }));
    match Result {
        Ok(R) => R,
        Err(_) => {
            unsafe {
                if let Some(C) = (GetWindowLongPtrW(W, GWLP_USERDATA) as *const Context).as_ref() {
                    C.Failed.set(true);
                }
                PostQuitMessage(1);
            }
            0
        }
    }
}
unsafe fn Dispatch(W: HWND, M: u32, A: usize, B: isize) -> isize {
    unsafe {
        if M == WM_NCCREATE {
            let C = (*(B as *const CREATESTRUCTW)).lpCreateParams as *const Context;
            SetWindowLongPtrW(W, GWLP_USERDATA, C as isize);
            if (*C).Window.get().is_null() {
                (*C).Window.set(W);
            } else {
                (*C).Toast.set(W);
            }
        }
        let Some(C) = (GetWindowLongPtrW(W, GWLP_USERDATA) as *const Context).as_ref() else {
            return DefWindowProcW(W, M, A, B);
        };
        let IsToast = W == C.Toast.get();
        if M == WM_NCDESTROY {
            SetWindowLongPtrW(W, GWLP_USERDATA, 0);
            if IsToast {
                C.Toast.set(null_mut());
            }
            return DefWindowProcW(W, M, A, B);
        }
        if M == WM_ERASEBKGND {
            return 1;
        }
        if M == WM_PAINT || M == WM_PRINTCLIENT {
            let mut Paint: PAINTSTRUCT = zeroed();
            let Dc = if M == WM_PAINT {
                BeginPaint(W, &mut Paint)
            } else {
                A as HDC
            };
            if IsToast {
                let Layer = C.ToastLayer.borrow().clone();
                if let Some(L) = Layer {
                    L.Paint(Dc);
                }
            } else if let Some(Scene) = C.Current() {
                Scene.Layer.Paint(Dc);
            }
            if M == WM_PAINT {
                EndPaint(W, &Paint);
            }
            return 0;
        }
        if IsToast {
            return match M {
                WM_NCHITTEST => HTTRANSPARENT as isize,
                WM_MOUSEACTIVATE => MA_NOACTIVATE as isize,
                _ => DefWindowProcW(W, M, A, B),
            };
        }
        match M {
            WM_CREATE => {
                if C.Edits().is_err() {
                    return -1;
                }
                C.Queue();
                0
            }
            WM_SIZE | WM_MOVE => {
                if !C.Smoke {
                    if let Some(Bounds) = Placement::Read(W) {
                        C.Position.set(Some(Bounds));
                    }
                }
                if M == WM_SIZE {
                    C.RevealTab.set(true);
                    C.Queue();
                }
                0
            }
            WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                C.DirtyTheme.set(true);
                C.Queue();
                0
            }
            WM_DPICHANGED => {
                let Pos = *(B as *const RECT);
                SetWindowPos(
                    W,
                    null_mut(),
                    Pos.left,
                    Pos.top,
                    Pos.right - Pos.left,
                    Pos.bottom - Pos.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                C.DirtyTheme.set(true);
                C.Queue();
                0
            }
            WM_GETMINMAXINFO => {
                let D = Dpi::New(GetDpiForWindow(W).max(96)).unwrap();
                let mut Min = R(0, 0, 508, 370).Physical(D);
                AdjustWindowRectExForDpi(&mut Min, WINDOW_STYLE, 0, 0, D.Value());
                let Info = &mut *(B as *mut MINMAXINFO);
                Info.ptMinTrackSize = POINT {
                    x: Min.right - Min.left,
                    y: Min.bottom - Min.top,
                };
                0
            }
            WM_COMMAND => {
                C.Command(A & 0xffff, (A >> 16) as u32, B as HWND);
                0
            }
            WM_CTLCOLOREDIT | WM_CTLCOLORSTATIC => {
                let S = C.Theme.borrow().clone();
                SetTextColor(A as HDC, S.P.Text.ColorRef());
                SetBkColor(A as HDC, S.P.Surface.ColorRef());
                S.Surface.Handle() as isize
            }
            WM_DRAWITEM => {
                let Item = &*(B as *const DRAWITEMSTRUCT);
                if let Some(S) = C.Current() {
                    if let Some(T) = S.Targets.get((Item.CtlID as usize).wrapping_sub(FIRST)) {
                        S.Layer.Copy(Item.hDC, &T.Area.Physical(S.D));
                        if Item.itemState & ODS_SELECTED != 0 {
                            DrawFocusRect(Item.hDC, &Item.rcItem);
                        }
                    }
                }
                1
            }
            UPDATE => {
                C.Incoming();
                0
            }
            APPLY => {
                if C.Rebuild().is_err() {
                    C.Failed.set(true);
                    PostQuitMessage(1);
                }
                0
            }
            WM_TIMER => {
                match A {
                    CLEAR_NOTE => {
                        KillTimer(W, A);
                        C.State.borrow_mut().Notice = None;
                        C.Queue();
                    }
                    HIDE_TOAST => C.HidePopup(),
                    PROFILE_EXPIRY => {
                        KillTimer(W, A);
                        C.Expiry.set(None);
                        C.Queue();
                    }
                    CLOCK if IsIconic(W) == 0 => {
                        let Health = C.State.borrow().Health;
                        if crate::HOSTED {
                            if Health.Expires > 0 {
                                C.Queue();
                            }
                        } else if Health.Until > 0 || Health.Month > 0 || Health.Used > 0 || Health.Cached > 0 {
                            C.Api(Request::Health);
                        }
                        SetTimer(
                            W,
                            CLOCK,
                            if Health.Until > 0 || Health.Account == crate::Service::Account::Waiting {
                                1000
                            } else {
                                15000
                            },
                            None,
                        );
                    }
                    _ => {}
                }
                0
            }
            WM_CLOSE => {
                DestroyWindow(W);
                0
            }
            WM_DESTROY => {
                for Id in [CLOCK, CLEAR_NOTE, HIDE_TOAST, PROFILE_EXPIRY] {
                    KillTimer(W, Id);
                }
                if !C.Toast.get().is_null() {
                    DestroyWindow(C.Toast.get());
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(W, M, A, B),
        }
    }
}

fn MessageLoop(C: &Context) -> Result<(), String> {
    unsafe {
        let mut M: MSG = zeroed();
        loop {
            let Result = GetMessageW(&mut M, null_mut(), 0, 0);
            if Result == 0 {
                break;
            }
            if Result < 0 {
                return Err("The native message loop failed.".into());
            }
            if (M.message == WM_KEYDOWN && C.KeyDown(M.wParam as u16, M.hwnd, M.lParam & (1 << 30) != 0))
                || C.Mouse(&M)
            {
                continue;
            }
            if IsDialogMessageW(C.Window.get(), &M) == 0 {
                TranslateMessage(&M);
                DispatchMessageW(&M);
            }
        }
    }
    if C.Failed.get() {
        return Err("The native window stopped unexpectedly.".into());
    }
    Ok(())
}

fn ShowMain(Main: HWND, Joined: bool, Topmost: bool) -> Result<(), String> {
    unsafe {
        if !Joined {
            ShowWindow(Main, SW_SHOWNORMAL);
            return Ok(());
        }
        // Keep the active game visible on a shared display. On a second monitor
        // the dashboard can be shown in front without taking keyboard focus.
        let Front = GetForegroundWindow();
        let SameScreen = !Front.is_null()
            && MonitorFromWindow(Front, MONITOR_DEFAULTTONEAREST)
                == MonitorFromWindow(Main, MONITOR_DEFAULTTONEAREST);
        let Order = if Topmost {
            HWND_TOPMOST
        } else if SameScreen {
            HWND_BOTTOM
        } else {
            HWND_TOP
        };
        if SetWindowPos(
            Main,
            Order,
            0,
            0,
            0,
            0,
            SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER,
        ) == 0
        {
            return Err("Could not show the dashboard.".into());
        }
    }
    Ok(())
}

pub fn Run(App: AppIdentity) -> Result<(), String> {
    let Smoke = std::env::args_os().any(|A| A == "--smoke-test");
    let Joined = std::env::args_os().any(|A| A == "--from-hypixel");
    let Resume = std::env::args_os().any(|A| A == "--resume");
    let Output = std::env::args_os()
        .skip_while(|A| A != "--capture-dir")
        .nth(1)
        .map(std::path::PathBuf::from);
    let _Desktop = if Smoke { Some(Qa::Desktop::New()?) } else { None };
    let Root = App.DataDirectory()?;
    let Lock = if Smoke {
        None
    } else {
        Some(Bridge::Owner::Claim(&Root)?)
    };
    let Loaded = if Smoke {
        Ok(Config::default())
    } else {
        Config::Load(&Root)
    };
    let Invalid = Loaded.is_err();
    if Joined && !Smoke && Loaded.as_ref().is_ok_and(|C| !C.AutoLaunch) {
        return Ok(());
    }
    let mut State = Board::New(Loaded.unwrap_or_default());
    if !Smoke {
        match Saved::Load(&Root) {
            Ok(Data) => State.Saved = Data,
            Err(()) => State.SavedUnreadable = true,
        }
        State.RestoreMe();
    }
    let C = Box::new(Context::New(State, Smoke)?);
    let Class = Wide(&App.WindowClass());
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let Controls = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_STANDARD_CLASSES,
        };
        InitCommonControlsEx(&Controls);
        let Module = GetModuleHandleW(null());
        let Registration = WNDCLASSW {
            lpfnWndProc: Some(Proc),
            hInstance: Module,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: Class.as_ptr(),
            hIcon: LoadIconW(Module, 101usize as *const u16),
            ..zeroed()
        };
        if RegisterClassW(&Registration) == 0 {
            return Err("Could not register the Bedboard window.".into());
        }
        let Bounds = Placement::Initial(&Root, !Smoke && C.State.borrow().Settings.Remember)?;
        let Param = (&*C as *const Context).cast();
        let Main = CreateWindowExW(
            WS_EX_CONTROLPARENT,
            Class.as_ptr(),
            Wide(App.DisplayName()).as_ptr(),
            WINDOW_STYLE,
            Bounds.X,
            Bounds.Y,
            Bounds.Width,
            Bounds.Height,
            null_mut(),
            null_mut(),
            Module,
            Param,
        );
        if Main.is_null() {
            UnregisterClassW(Class.as_ptr(), Module);
            return Err("Could not create Bedboard.".into());
        }
        let Toast = CreateWindowExW(
            WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT,
            Class.as_ptr(),
            Wide("Bedboard notification").as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            null_mut(),
            null_mut(),
            Module,
            Param,
        );
        let Result = (|| -> Result<(), String> {
            C.Rebuild()?;
            if Smoke {
                return Qa::Run(&C, Output.as_deref());
            }
            let Workers = Workers::Start(Lock.ok_or("Missing app lock.")?, Root.clone(), Main)?;
            C.Workers.replace(Some(Workers));
            if C.State.borrow().SavedUnreadable {
                C.Note("Saved data unreadable. Changes are temporary.");
            }
            if Invalid {
                C.State.borrow_mut().SettingsError = true;
                C.Note("Settings unreadable. Using defaults.");
            }
            if Toast.is_null() {
                C.Note("Pop-ups unavailable. Tabs still work.");
            }
            let Topmost = C.State.borrow().Settings.Topmost;
            ShowMain(Main, Joined || Resume, Topmost)?;
            MessageLoop(&C)
        })();
        if IsWindow(Main) != 0 {
            DestroyWindow(Main);
        }
        if IsWindow(Toast) != 0 {
            DestroyWindow(Toast);
        }
        if let Some(Workers) = C.Workers.take() {
            for Effect in C.State.borrow_mut().BeforeClose() {
                if let Effect::Store(Data) = Effect {
                    Workers.Store(Data);
                }
            }
            if let Err(Error) = Placement::Save(&Root, C.State.borrow().Settings.Remember, C.Position.get()) {
                let _ = qck_native_app::Storage::Log(&Root, App.Id(), "Window", &Error);
            }
            Workers.Finish();
        }
        UnregisterClassW(Class.as_ptr(), Module);
        Result
    }
}

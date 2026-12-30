//! Smoke mode never starts workers, opens a key file, sends game input, writes
//! the clipboard, or switches to the user's desktop. All players are fictional.
use super::*;
use crate::{Board::Confirm, Saved::Section};
use qck_native_app::{Palette, ThemeMode};
use std::{fs, path::Path};
use windows_sys::Win32::System::{
    StationsAndDesktops::*,
    Threading::{GetCurrentProcess, GetCurrentThreadId, GetGuiResources, GR_GDIOBJECTS},
};

pub struct Desktop {
    Previous: HDESK,
    Test: HDESK,
}
impl Desktop {
    pub fn New() -> Result<Self, String> {
        unsafe {
            let Previous = GetThreadDesktop(GetCurrentThreadId());
            let Test = CreateDesktopW(
                Wide(&format!("Bedboard-{}", std::process::id())).as_ptr(),
                null(),
                null(),
                0,
                DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS | DESKTOP_ENUMERATE,
                null(),
            );
            if Test.is_null() {
                return Err("Could not create an isolated desktop.".into());
            }
            if SetThreadDesktop(Test) == 0 {
                CloseDesktop(Test);
                return Err("Could not attach the isolated desktop.".into());
            }
            Ok(Self { Previous, Test })
        }
    }
}
impl Drop for Desktop {
    fn drop(&mut self) {
        unsafe {
            SetThreadDesktop(self.Previous);
            CloseDesktop(self.Test);
        }
    }
}

fn Check(Yes: bool, Reason: &str) -> Result<(), String> {
    if Yes {
        Ok(())
    } else {
        Err(Reason.into())
    }
}
fn Validate(S: &Scene) -> Result<(), String> {
    let Bounds = R(
        0,
        0,
        S.Layer.Width * 96 / S.D.Value() as i32,
        S.Layer.Height * 96 / S.D.Value() as i32,
    );
    for (I, T) in S.Targets.iter().enumerate() {
        if T.Label.trim().is_empty() || T.Area.Clip(Bounds) != Some(T.Area) {
            return Err(format!("Invalid native target {} at {:?}", T.Label, T.Area));
        }
        for Prev in &S.Targets[..I] {
            if let Some(Intersection) = T.Area.Clip(Prev.Area) {
                if Intersection.W > 1 && Intersection.H > 1 {
                    return Err(format!(
                        "Overlapping targets {} and {} at {:?}",
                        T.Label, Prev.Label, Intersection
                    ));
                }
            }
        }
        if let Some((_, Edit)) = S.Field {
            Check(T.Area.Clip(Edit).is_none(), "An edit field overlaps a target.")?;
        }
    }
    Check(S.Scroll >= 0 && S.Scroll <= S.Max, "Invalid scroll range.")
}

fn Capture(Dir: Option<&Path>, Name: &str, S: &Scene) -> Result<(), String> {
    if let Some(Dir) = Dir {
        S.Layer.Capture(&Dir.join(format!("{Name}.bgra")))?;
    }
    Ok(())
}

// An SSH window station can report its desktop as invisible. Test the real
// child and parent visibility bits without switching desktop or taking focus.
fn Shown(H: HWND) -> bool {
    unsafe { IsWindow(H) != 0 && GetWindowLongW(H, GWL_STYLE) as u32 & WS_VISIBLE != 0 }
}

fn Click(C: &Context, Cmd: Action) -> Result<(), String> {
    C.Rebuild()?;
    let S = C.Current().ok_or("Missing scene.")?;
    let I = S
        .Targets
        .iter()
        .position(|T| T.Action == Cmd)
        .ok_or_else(|| format!("Missing action {Cmd:?}"))?;
    let H = C.Buttons.borrow()[I];
    unsafe {
        if !Shown(H) || !Shown(C.Window.get()) || GetParent(H) != C.Window.get() {
            return Err(format!("Hidden native button {Cmd:?}."));
        }
        let Length = GetWindowTextLengthW(H);
        Check(Length > 0, "Unnamed native button.")?;
        SendMessageW(H, BM_CLICK, 0, 0);
    }
    C.Rebuild()
}

fn PrintClient(C: &Context, Dir: Option<&Path>, Name: &str) -> Result<(), String> {
    let View = C.Current().ok_or("No scene for capture.")?;
    let L = Layer::New(View.Layer.Width, View.Layer.Height)?;
    unsafe {
        SendMessageW(C.Window.get(), WM_PRINTCLIENT, L.Dc as usize, PRF_CLIENT as isize);
        for H in C
            .Buttons
            .borrow()
            .iter()
            .copied()
            .chain([C.Secret.get(), C.Filter.get(), C.FindPlayer.get()])
        {
            if !Shown(H) {
                continue;
            }
            let mut Origin = POINT { x: 0, y: 0 };
            MapWindowPoints(H, C.Window.get(), &mut Origin, 1);
            let mut Client = zeroed();
            Check(GetClientRect(H, &mut Client) != 0, "No client area on button.")?;
            let Saved = SaveDC(L.Dc);
            SetViewportOrgEx(L.Dc, Origin.x, Origin.y, null_mut());
            IntersectClipRect(L.Dc, 0, 0, Client.right, Client.bottom);
            SendMessageW(H, WM_PRINTCLIENT, L.Dc as usize, (PRF_CLIENT | PRF_ERASEBKGND) as isize);
            RestoreDC(L.Dc, Saved);
        }
        GdiFlush();
        Check(
            GetPixel(L.Dc, 1, 1) == GetPixel(View.Layer.Dc, 1, 1),
            "Native window did not paint its theme.",
        )?;
    }
    if let Some(Dir) = Dir {
        L.Capture(&Dir.join(format!("{Name}.bgra")))?;
    }
    Ok(())
}

fn RetryCase() -> Board {
    let mut B = Board::New(Config::default());
    let mut Match = crate::Protocol::Frame::Demo();
    Match.State = Phase::Playing;
    Match.Number = 1;
    Match.Info.Mode = "Doubles".into();
    Match.Info.MapName = "Harbor".into();
    Match.Info.Kills = Some(4);
    Match.Info.Finals = Some(2);
    Match.Info.Beds = Some(1);
    for (I, P) in Match.Players.iter_mut().enumerate() {
        P.Id = format!("{:032x}", I + 1);
        P.Head = Some(crate::Paint::Avatar(&P.Name));
    }
    let Who = Match.Players[3].Identity();
    B.Input(Match);
    let Effects = B.Act(Action::Open(Who.clone()));
    if crate::STATS {
        if crate::HOSTED {
            B.Health.Account = crate::Service::Account::Connected;
        }
        B.Health.State = crate::Service::KeyState::Accepted;
        B.Report(ResponseUi::Profile(Who, Profile::Unavailable));
    } else {
        assert!(Effects.is_empty());
    }
    B
}

fn WindowsCheck(C: &Context, Dir: Option<&Path>) -> Result<(), String> {
    let Main = C.Window.get();
    unsafe {
        let Focus = GetFocus();
        let Active = GetActiveWindow();
        ShowMain(Main, true, false)?;
        Check(
            Shown(Main) && GetFocus() == Focus && GetActiveWindow() == Active,
            "Join changed focus or hid the main window.",
        )?;
        UpdateWindow(Main);
    }
    Click(C, Action::Team)?;
    Check(
        C.State.borrow().OnTeam() && C.State.borrow().Teammates().is_empty(),
        "Missing empty team view.",
    )?;
    Click(C, Action::Preview)?;
    Check(
        C.State.borrow().Teammates().len() == 3,
        "Team preview is missing teammates.",
    )?;
    let Allies = C
        .State
        .borrow()
        .Teammates()
        .into_iter()
        .map(Player::Identity)
        .collect::<Vec<_>>();
    for Ally in &Allies {
        Click(C, Action::TeamStats(Ally.clone()))?;
    }
    Check(
        C.State.borrow().OnTeam() && C.State.borrow().Tabs.len() == 3,
        "Loading teammate stats moved the current page.",
    )?;
    PrintClient(C, Dir, "NativeTeam")?;
    let Metric = C
        .Current()
        .unwrap()
        .Targets
        .iter()
        .position(|T| T.Action == Action::TeamValue(Allies[0].clone(), 0))
        .ok_or("Missing final K/D target.")?;
    let mut Press: MSG = unsafe { zeroed() };
    Press.hwnd = C.Buttons.borrow()[Metric];
    Press.message = WM_LBUTTONDOWN;
    C.Mouse(&Press);
    C.State.borrow_mut().Match.Players[0].Eliminated = true;
    C.Rebuild()?;
    Press.message = WM_LBUTTONUP;
    Check(C.Mouse(&Press), "Team stat click crossed players during a final.")?;
    C.State.borrow_mut().Match.Players[0].Eliminated = false;
    C.Rebuild()?;
    Click(C, Action::Open(Allies[0].clone()))?;
    Check(
        C.State
            .borrow()
            .ActiveTab()
            .is_some_and(|T| T.Row.Identity() == Allies[0]),
        "Teammate did not open.",
    )?;
    Check(C.KeyDown(VK_ESCAPE, Main, false), "Team profile did not handle Escape.")?;
    C.Rebuild()?;
    Check(C.State.borrow().OnTeam(), "Escape did not return to Team.")?;
    Click(C, Action::SavePlayer(Allies[0].clone()))?;
    Check(
        C.State.borrow().Library().Has(&Allies[0]),
        "Teammate bookmark was missed.",
    )?;
    Click(C, Action::Preview)?;
    Click(C, Action::Me)?;
    Check(
        C.State.borrow().OnMe() && C.State.borrow().ActiveTab().is_none(),
        "No empty Me page.",
    )?;
    Click(C, Action::Preview)?;
    Check(C.State.borrow().Demo(), "Preview did not open.")?;
    let Own = C.State.borrow().Match.Players[2].Identity();
    Check(
        C.State.borrow().ActiveTab().is_some_and(|T| T.Row.You && T.Demo),
        "Preview is missing Me.",
    )?;
    Click(C, Action::Mode(2))?;
    Click(C, Action::Remember(Own.clone()))?;
    Check(
        C.State.borrow().Remembered(&Own) && C.State.borrow().Saved.Me.is_none(),
        "Remembering a demo account wrote a preference.",
    )?;
    PrintClient(C, Dir, "NativeMe")?;
    Click(C, Action::Settings(Menu::Library))?;
    Click(C, Action::Back)?;
    Check(
        C.State.borrow().ActiveTab().is_some_and(|T| T.Row.You && T.Mode == 2),
        "Saved changed the selected Me mode.",
    )?;
    Click(C, Action::Remember(Own))?;
    Check(C.KeyDown(VK_ESCAPE, Main, false), "Escape missed the Me page.")?;
    C.Rebuild()?;
    Check(
        !C.State.borrow().OnMe() && C.State.borrow().Tabs.is_empty(),
        "Me created a duplicate tab.",
    )?;
    PrintClient(C, Dir, "NativeMatch")?;
    let mut Rival = C.State.borrow().Match.Players[0].clone();
    Rival.Head = Some(crate::Paint::Avatar(&Rival.Name));
    let Toast = C.Toast.get();
    unsafe {
        let Focus = GetFocus();
        let Active = GetActiveWindow();
        C.ShowPopup(&Rival, true, true);
        Check(
            Shown(Toast) && GetFocus() == Focus && GetActiveWindow() == Active,
            "Notice changed activation or failed to appear.",
        )?;
        Check(
            GetWindowLongW(Toast, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE != 0
                && SendMessageW(Toast, WM_MOUSEACTIVATE, 0, 0) == MA_NOACTIVATE as isize
                && SendMessageW(Toast, WM_NCHITTEST, 0, 0) == HTTRANSPARENT as isize,
            "Notice could intercept input.",
        )?;
        if let Some(D) = Dir {
            C.ToastLayer
                .borrow()
                .as_ref()
                .ok_or("Missing notice image.")?
                .Capture(&D.join("Notice.bgra"))?;
        }
        SendMessageW(Main, WM_TIMER, HIDE_TOAST, 0);
        Check(
            !Shown(Toast) && C.ToastLayer.borrow().is_none(),
            "Notice did not expire.",
        )?;
    }
    let Row = C.State.borrow().Match.Players[1].Identity();
    Click(C, Action::Open(Row.clone()))?;
    Check(
        C.State.borrow().Active.as_ref() == Some(&Row),
        "Player tab did not open.",
    )?;
    Click(C, Action::Mode(2))?;
    Check(
        C.State.borrow().ActiveTab().is_some_and(|T| T.Mode == 2),
        "Could not switch mode.",
    )?;
    Click(C, Action::Close(Row))?;
    Click(C, Action::Open(Rival.Identity()))?;
    Click(C, Action::SavePlayer(Rival.Identity()))?;
    Check(C.State.borrow().Library().Has(&Rival.Identity()), "Bookmark not added.")?;
    Click(C, Action::Settings(Menu::Library))?;
    PrintClient(C, Dir, "NativeBookmarks")?;
    unsafe {
        Check(
            Shown(C.FindPlayer.get()) && !Shown(C.Filter.get()),
            "Bookmark filter is missing.",
        )?;
        SetWindowTextW(C.FindPlayer.get(), Wide("FOX").as_ptr());
    }
    C.Rebuild()?;
    Check(
        C.State.borrow().Bookmarks().len() == 1 && C.State.borrow().Filter.is_empty(),
        "Filters leaked between views.",
    )?;
    Click(C, Action::ClearBookmarks)?;
    unsafe {
        Check(
            GetWindowTextLengthW(C.FindPlayer.get()) == 0,
            "Bookmark filter did not clear.",
        )?;
    }
    Click(C, Action::Shelf(Section::Games))?;
    let First = C.State.borrow().Library().Games[0].Id;
    Click(C, Action::Choice(Choice::GameCache, 2))?;
    Check(C.State.borrow().Settings.GameCache == 10, "Cache size did not change.")?;
    Click(C, Action::Shelf(Section::Detail(First)))?;
    PrintClient(C, Dir, "NativeGame")?;
    Click(C, Action::Delete(Confirm::Game(First)))?;
    Click(C, Action::Cancel)?;
    Click(C, Action::Back)?;
    Click(C, Action::Shelf(Section::Players))?;
    Click(C, Action::SavedPlayer(Rival.Identity()))?;
    Check(
        C.State.borrow().Active.as_ref() == Some(&Rival.Identity()),
        "Could not reopen saved profile.",
    )?;
    Click(C, Action::Compare)?;
    Check(
        C.State.borrow().ActiveTab().is_some_and(|T| T.Compare),
        "Comparison did not open.",
    )?;
    PrintClient(C, Dir, "NativeComparison")?;
    Check(C.KeyDown(VK_ESCAPE, Main, false), "Comparison did not handle Escape.")?;
    C.Rebuild()?;
    Check(
        C.State.borrow().ActiveTab().is_some_and(|T| !T.Compare),
        "Escape did not return to stats.",
    )?;
    Click(C, Action::Compare)?;
    Click(C, Action::Compare)?;
    Click(C, Action::Home)?;
    let Tile = C
        .Current()
        .unwrap()
        .Targets
        .iter()
        .position(|T| T.Action == Action::Open(Rival.Identity()))
        .ok_or("Missing first tile.")?;
    let mut Mouse: MSG = unsafe { zeroed() };
    Mouse.hwnd = C.Buttons.borrow()[Tile];
    Mouse.message = WM_LBUTTONDOWN;
    C.Mouse(&Mouse);
    C.State.borrow_mut().Match.Players[0].Eliminated = true;
    C.Rebuild()?;
    Mouse.message = WM_LBUTTONUP;
    Check(C.Mouse(&Mouse), "A moving tile could open the wrong profile.")?;
    C.State.borrow_mut().Match.Players[0].Eliminated = false;
    C.Rebuild()?;
    Click(C, Action::Simulate(false))?;
    Check(
        C.State.borrow().Visible().last().is_some_and(|P| P.Eliminated),
        "Final stayed in the active group.",
    )?;
    Click(C, Action::Close(Rival.Identity()))?;
    Click(C, Action::Settings(Menu::Layout))?;
    Click(C, Action::Settings(Menu::Flags))?;
    Click(C, Action::Choice(Choice::Flags, 0))?;
    Check(!C.State.borrow().Settings.Flags, "Flag switch did not turn off.")?;
    Click(C, Action::Choice(Choice::Flags, 1))?;
    Click(C, Action::Choice(Choice::Needed, 1))?;
    Check(
        C.State.borrow().Settings.Needed == 3,
        "Could not change required groups.",
    )?;
    Click(C, Action::Choice(Choice::Needed, 0))?;
    Click(C, Action::Settings(Menu::Layout))?;
    Click(C, Action::Choice(Choice::FinalsLast, 0))?;
    Check(
        !C.State.borrow().Settings.FinalsLast,
        "Elimination order did not change.",
    )?;
    Click(C, Action::Choice(Choice::FinalsLast, 1))?;
    Click(C, Action::Settings(Menu::Events))?;
    Click(C, Action::Choice(Choice::AutoLaunch, 0))?;
    Check(
        !C.State.borrow().Settings.AutoLaunch,
        "Auto-launch switch did not turn off.",
    )?;
    Click(C, Action::Choice(Choice::AutoLaunch, 1))?;
    Check(
        C.State.borrow().Settings.AutoLaunch,
        "Auto-launch switch did not turn on.",
    )?;
    Click(C, Action::Settings(Menu::Layout))?;
    let Button = C.Buttons.borrow()[0];
    let TracksUpdates;
    unsafe {
        // Some non-interactive SSH stations discard even explicit invalidations.
        // Probe support, then verify actual repainted pixels on every station.
        InvalidateRect(Button, null(), 1);
        TracksUpdates = GetUpdateRect(Button, null_mut(), 0) != 0;
        ValidateRect(Button, null());
        Check(
            GetUpdateRect(Button, null_mut(), 0) == 0,
            "Unexpected initial invalidation.",
        )?;
    }
    C.Cue(Action::Choice(Choice::Theme, 1));
    C.Rebuild()?;
    unsafe {
        Check(
            !TracksUpdates || GetUpdateRect(Button, null_mut(), 0) != 0,
            "Theme change missed visible children.",
        )?;
    }
    PrintClient(C, Dir, "NativeSettings")?;
    Check(
        C.State.borrow().Settings.Theme == ThemeMode::Light,
        "Theme state failed.",
    )?;
    Click(C, Action::Settings(Menu::Api))?;
    PrintClient(C, Dir, "NativeApi")?;
    if !crate::DEVELOPMENT_API {
        Check(
            !Shown(C.Secret.get()) && C.Current().unwrap().Field.is_none(),
            "The public build offered a developer key input.",
        )?;
        Check(
            !C.Current()
                .unwrap()
                .Targets
                .iter()
                .any(|T| matches!(T.Action, Action::SaveKey | Action::Forget | Action::ClearCache)),
            "Development settings are visible.",
        )?;
    } else {
        unsafe {
            Check(Shown(C.Secret.get()), "Missing secret field.")?;
            Check(
                GetWindowLongW(C.Secret.get(), GWL_STYLE) & ES_PASSWORD != 0,
                "Unmasked secret field.",
            )?;
            SetWindowTextW(C.Secret.get(), Wide("test").as_ptr());
        }
    }
    Click(C, Action::Back)?;
    unsafe {
        Check(
            GetWindowTextLengthW(C.Secret.get()) == 0,
            "Key field retained its text.",
        )?;
        Check(Shown(C.Filter.get()), "Search field is hidden.")?;
        SetWindowTextW(C.Filter.get(), Wide("inkblot").as_ptr());
    }
    C.Rebuild()?;
    Check(C.State.borrow().Visible().len() == 1, "Name filter failed.")?;
    Click(C, Action::ClearSearch)?;
    Check(C.State.borrow().Visible().len() == 16, "Could not clear filter.")?;
    C.Cue(Action::Choice(Choice::OnDeath, 2));
    Click(C, Action::Simulate(true))?;
    Check(
        C.State.borrow().ActiveTab().is_some_and(|T| T.Row.Name == Rival.Name),
        "Simulated death selected the wrong tab.",
    )?;
    C.KeyDown(VK_ESCAPE, Main, false);
    C.Rebuild()?;
    Check(C.State.borrow().Active.is_none(), "Esc did not return to match.")?;
    Click(C, Action::Preview)?;
    Check(
        !C.State.borrow().Demo() && C.State.borrow().Match.Players.is_empty(),
        "Simulated roster did not clear.",
    )?;
    Check(C.Workers.borrow().is_none(), "Offline smoke mode started a worker.")?;
    let Previous = C.State.replace(RetryCase());
    let Who = C.State.borrow().Active.clone().unwrap();
    C.Rebuild()?;
    if !crate::STATS {
        PrintClient(C, Dir, "NativeLocalProfile")?;
        Click(C, Action::Team)?;
        Click(C, Action::Select(Who.clone()))?;
        Check(
            C.State.borrow().Active.as_ref() == Some(&Who),
            "Team profile did not open.",
        )?;
        Click(C, Action::Me)?;
        Check(
            C.State.borrow().MyTotals().is_some(),
            "Missing match totals without an API key.",
        )?;
    } else {
        let I = C
            .Current()
            .unwrap()
            .Targets
            .iter()
            .position(|T| T.Action == Action::Retry(Who.clone()))
            .ok_or("No retry control.")?;
        let Button = C.Buttons.borrow()[I];
        Check(
            C.KeyDown(VK_RETURN, Button, true)
                && C.State
                    .borrow()
                    .ActiveTab()
                    .is_some_and(|T| matches!(T.Data, Profile::Unavailable)),
            "Holding Enter repeated the lookup.",
        )?;
        Click(C, Action::Retry(Who.clone()))?;
        Check(
            C.State
                .borrow()
                .ActiveTab()
                .is_some_and(|T| matches!(T.Data, Profile::Loading)),
            "Retry did not load the selected profile.",
        )?;
        C.State
            .borrow_mut()
            .Report(ResponseUi::Profile(Who.clone(), Profile::Unavailable));
        C.Rebuild()?;
        PrintClient(C, Dir, "NativeRetry")?;
        Check(
            C.State.borrow().ActiveTab().is_some_and(|T| T.Data.CanRetry()),
            "A second failure should still allow a retry.",
        )?;
        Click(C, Action::Team)?;
        Click(C, Action::Retry(Who.clone()))?;
        Check(C.State.borrow().OnTeam(), "Team retry left the team page.")?;
        C.State.borrow_mut().Report(ResponseUi::Profile(
            Who.clone(),
            Profile::Ready(
                std::sync::Arc::new(crate::Stats::Stats::Example(1)),
                crate::Service::Now(),
            ),
        ));
        Click(C, Action::Select(Who))?;
        Check(
            C.State
                .borrow()
                .ActiveTab()
                .is_some_and(|T| matches!(T.Data, Profile::Ready(..))),
            "Successful team retry did not recover the profile.",
        )?;
    }
    C.State.replace(Previous);
    C.Rebuild()?;
    if let Some(D) = Dir {
        let Report = if TracksUpdates {
            "Supported and checked."
        } else {
            "No update regions on non-interactive station. WM_PRINTCLIENT tested instead."
        };
        fs::write(D.join("UpdateRegions.txt"), Report).map_err(|_| "Could not save native check status.")?;
    }
    Ok(())
}
use crate::Config::Choice;

fn Matrix(Dir: Option<&Path>) -> Result<usize, String> {
    let mut Count = 0;
    for DpiValue in [96, 120, 144, 192] {
        for Dark in [true, false] {
            let D = Dpi::New(DpiValue)?;
            let S = Style::New(D, Palette::Standard(Dark))?;
            for (W, H) in [(508, 370), (684, 500), (764, 586), (1090, 705)] {
                let Default = DpiValue == 96 && W == 764;
                let Render = |B: &Board, Name: &str| -> Result<Scene, String> {
                    let View = Scene::Render(B, &S, D.Scale(W), D.Scale(H), None, None)?;
                    Validate(&View).map_err(|E| format!("{Name} {W}x{H} {DpiValue} dpi {E}"))?;
                    if Default && Dark {
                        Capture(Dir, Name, &View)?;
                    } else if Default
                        && matches!(
                            Name,
                            "Match"
                                | "FlagDetail"
                                | "FlagGrid"
                                | "Flags"
                                | "Games"
                                | "GameView"
                                | "Bookmarks"
                                | "Me"
                                | "MeEmpty"
                                | "Team"
                                | "TeamWaiting"
                                | "TeamOverview"
                                | "Retry"
                                | "RetryAgain"
                                | "LocalProfile"
                                | "LocalTeam"
                                | "LocalMe"
                                | "TeamRetry"
                        )
                    {
                        let Suffix = if Name == "Match" { "" } else { Name };
                        Capture(Dir, &format!("Light{Suffix}"), &View)?;
                    }
                    if DpiValue == 144 && W == 508 && Dark && Name == "Match" {
                        Capture(Dir, "Small150", &View)?;
                    }
                    if DpiValue == 96
                        && W == 508
                        && Dark
                        && matches!(
                            Name,
                            "Api"
                                | "Pairing"
                                | "Connected"
                                | "FailedPairing"
                                | "Paused"
                                | "Me"
                                | "Team"
                                | "TeamEnd"
                                | "TeamWaiting"
                                | "TeamOverview"
                                | "TeamMissing"
                                | "TeamLong"
                                | "TeamSolo"
                                | "Retry"
                                | "RetryAgain"
                                | "LocalProfile"
                                | "LocalTeam"
                                | "LocalMe"
                                | "TeamRetry"
                                | "NoStats"
                                | "RetryNoId"
                                | "MeEmpty"
                                | "MeEnd"
                                | "MeMissing"
                                | "Remembered"
                                | "MeLongName"
                                | "Profile"
                                | "Appearance"
                                | "LongName"
                                | "KeyError"
                                | "Settings"
                                | "Clipboard"
                                | "Flags"
                                | "FlagsEnd"
                                | "FlagDetail"
                                | "FlagDetailEnd"
                                | "FlagGrid"
                                | "FlagSmall"
                                | "FlagCompact"
                                | "Games"
                                | "GameView"
                                | "GameEnd"
                                | "Bookmarks"
                                | "EmptyGames"
                                | "EmptyBookmarks"
                                | "RemoveBookmark"
                                | "SavedProfile"
                        )
                    {
                        Capture(Dir, &format!("Narrow{Name}"), &View)?;
                    }
                    Ok(View)
                };
                let mut Failed = RetryCase();
                if !crate::STATS {
                    for (Cmd, Name) in [
                        (None, "LocalProfile"),
                        (Some(Action::Team), "LocalTeam"),
                        (Some(Action::Me), "LocalMe"),
                    ] {
                        if let Some(A) = Cmd {
                            Check(Failed.Act(A).is_empty(), "Local tab sent a request.")?;
                        }
                        let Local = Render(&Failed, Name)?;
                        Check(
                            !Local.Targets.iter().any(|T| {
                                matches!(
                                    T.Action,
                                    Action::Load | Action::TeamStats(_) | Action::SaveKey | Action::Retry(_)
                                )
                            }),
                            "Local tab offered a network action.",
                        )?;
                        Count += 1;
                    }
                } else {
                    let Who = Failed.Active.clone().unwrap();
                    let Cmd = Action::Retry(Who.clone());
                    let First = Render(&Failed, "Retry")?;
                    Check(
                        First.Targets.iter().any(|T| T.Action == Cmd && T.Label == "Retry"),
                        "Missing Retry button.",
                    )?;
                    Failed.Act(Cmd.clone());
                    let Pending = Render(&Failed, "RetryPending")?;
                    Check(
                        !Pending.Targets.iter().any(|T| T.Action == Cmd),
                        "Pending lookup still offers Retry.",
                    )?;
                    Failed.Report(ResponseUi::Profile(Who.clone(), Profile::Unavailable));
                    let Again = Render(&Failed, "RetryAgain")?;
                    Check(
                        Again.Max == 0 && Again.Targets.iter().any(|T| T.Action == Cmd),
                        "Cannot see Retry after second miss.",
                    )?;
                    Failed.Act(Action::Team);
                    let Inline = Render(&Failed, "TeamRetry")?;
                    Check(Inline.Targets.iter().any(|T| T.Action == Cmd), "Missing inline retry.")?;
                    Failed.Act(Cmd);
                    Failed.Report(ResponseUi::Profile(Who.clone(), Profile::NoStats));
                    Failed.Act(Action::Select(Who));
                    Render(&Failed, "NoStats")?;
                    Failed.Match.Players[0].Id.clear();
                    let Local = Failed.Match.Players[0].Identity();
                    Failed.Act(Action::Open(Local.clone()));
                    Failed.Act(Action::Retry(Local));
                    Render(&Failed, "RetryNoId")?;
                    Count += 6;
                }
                let mut Doubles = Board::New(Config::default());
                Doubles.Act(Action::Preview);
                Doubles.Act(Action::Team);
                let Duo = Doubles.Teammates()[0].Identity();
                Doubles.Act(Action::TeamStats(Duo));
                Render(&Doubles, "TeamDoubles")?;
                let mut Allies = Board::New(Config::default());
                Allies.Act(Action::Team);
                Render(&Allies, "TeamWaiting")?;
                Allies.Act(Action::Preview);
                Render(&Allies, "TeamOverview")?;
                let Members = Allies.Teammates().into_iter().map(Player::Identity).collect::<Vec<_>>();
                for Id in &Members {
                    Allies.Act(Action::TeamStats(Id.clone()));
                }
                Allies.Match.Players[1].Eliminated = true;
                Allies.Match.Players[3].Present = false;
                let Team = Render(&Allies, "Team")?;
                Allies.Settings.Flags = false;
                let Normal = Render(&Allies, "TeamPlain")?;
                Allies.Settings.Flags = true;
                if Default {
                    // The first teammate is above the cutoff. The same label
                    // must immediately return to normal with flags disabled.
                    let Yellow = |View: &Scene| unsafe {
                        GdiFlush();
                        let Tint = crate::Paint::C(0xffff55).ColorRef();
                        (141..166).any(|Y| (91..193).any(|X| GetPixel(View.Layer.Dc, X, Y) == Tint))
                    };
                    Check(
                        Yellow(&Team) && !Yellow(&Normal),
                        "Team name color does not follow stats flags.",
                    )?;
                }
                Check(
                    Team.Targets.iter().any(|T| T.Label.contains("unusual stats")),
                    "Missing yellow teammate indication.",
                )?;
                Allies.Scroll = Team.Max;
                Render(&Allies, "TeamEnd")?;
                Allies.Scroll = 0;
                Allies.Tabs[0].Row.Name = "LongPlayerName16".into();
                Allies.Match.Players[0].Name = "LongPlayerName16".into();
                Render(&Allies, "TeamLong")?;
                Allies.Tabs[0].Data = Profile::Missing;
                Allies.Tabs[1].Data = Profile::Unavailable;
                Allies.Tabs[2].Data = Profile::Offline;
                Render(&Allies, "TeamMissing")?;
                Allies.Match.Players.retain(|P| P.You);
                Allies.Match.Info.Mode = "Solo".into();
                Render(&Allies, "TeamSolo")?;
                Count += 9;
                let mut B = Board::New(Config::default());
                Render(&B, "Waiting")?;
                Count += 1;
                B.Act(Action::Me);
                Render(&B, "MeEmpty")?;
                B.Act(Action::Preview);
                let Me = Render(&B, "Me")?;
                Check(B.OnMe() && B.ActiveTab().is_some_and(|T| T.Row.You), "My stats missing")?;
                B.Scroll = Me.Max;
                Render(&B, "MeEnd")?;
                B.Scroll = 0;
                let Id = B.ActiveTab().unwrap().Row.Identity();
                B.Act(Action::Remember(Id.clone()));
                B.Notice = None;
                Render(&B, "Remembered")?;
                B.Act(Action::Compare);
                Render(&B, "MeCompare")?;
                B.Act(Action::Compare);
                B.Act(Action::Remember(Id));
                B.Notice = None;
                let Own = B.Personal.clone();
                B.Personal.as_mut().unwrap().Row.Name = "LongPlayerName16".into();
                Render(&B, "MeLongName")?;
                B.Personal.as_mut().unwrap().Data = Profile::Missing;
                Render(&B, "MeMissing")?;
                B.Personal = Own;
                B.Act(Action::Home);
                Count += 7;
                let Grid = Render(&B, "Match")?;
                Count += 1;
                if W >= 764 {
                    Check(
                        Grid.Targets
                            .iter()
                            .filter(|A| matches!(A.Action, Action::Open(_)))
                            .count()
                            == 16,
                        "Expected 16 visible cards.",
                    )?;
                }
                B.Scroll = Grid.Max;
                Render(&B, "GridEnd")?;
                Count += 1;
                B.Scroll = 0;
                B.Settings.Compact = true;
                Render(&B, "Compact")?;
                Count += 1;
                B.Settings.Compact = false;
                for I in [3, 5, 0] {
                    let Who = B.Match.Players[I].Identity();
                    B.Act(Action::Open(Who));
                }
                let Detail = Render(&B, "Profile")?;
                Count += 1;
                B.Scroll = Detail.Max;
                Render(&B, "ProfileEnd")?;
                Count += 1;
                B.Act(Action::Compare);
                let Compared = Render(&B, "FlagDetail")?;
                B.Scroll = Compared.Max;
                Render(&B, "FlagDetailEnd")?;
                B.Act(Action::Mode(2));
                B.Scroll = 0;
                Render(&B, "FlagDoubles")?;
                B.Act(Action::Mode(0));
                B.Act(Action::Compare);
                B.Act(Action::Open(B.Match.Players[1].Identity()));
                Render(&B, "FlagSmall")?;
                B.Act(Action::Compare);
                Render(&B, "FlagSmallDetail")?;
                B.Act(Action::Select(B.Match.Players[3].Identity()));
                B.Act(Action::Compare);
                Render(&B, "FlagHigh")?;
                B.Act(Action::Home);
                B.Match.Players[1].Present = false;
                B.Match.Players[2].Eliminated = true;
                B.Match.Players[5].Eliminated = true;
                B.Match.Players[5].Present = false;
                B.Match.Players[7].Eliminated = true;
                let Marked = Render(&B, "FlagGrid")?;
                Check(
                    Marked.Targets.iter().any(|T| T.Label.contains("unusual Overall stats")),
                    "Missing stats flag on the opened player.",
                )?;
                B.Settings.Compact = true;
                B.Match.Players[0].Eliminated = true;
                B.Settings.FinalsLast = false;
                B.Settings.Columns = 8;
                Render(&B, "FlagCompact")?;
                B.Settings = Config::default();
                B.Match = crate::Protocol::Frame::Demo();
                Count += 8;
                B.Act(Action::Shelf(Section::Players));
                Render(&B, "EmptyBookmarks")?;
                B.Act(Action::Back);
                for I in [3, 5, 0] {
                    let Who = B.Match.Players[I].Identity();
                    B.Act(Action::Open(Who.clone()));
                    B.Act(Action::SavePlayer(Who));
                }
                Render(&B, "SavedProfile")?;
                B.Act(Action::Settings(Menu::Library));
                Render(&B, "Bookmarks")?;
                B.PlayerFilter = "fOx".into();
                Render(&B, "FoundBookmark")?;
                B.PlayerFilter = "Unlisted".into();
                Render(&B, "NoBookmark")?;
                B.Act(Action::ClearBookmarks);
                Count += 2;
                let First = B.Library().Players[0].Who.clone();
                B.Act(Action::Delete(Confirm::Player(First)));
                Render(&B, "RemoveBookmark")?;
                B.Act(Action::Cancel);
                B.Act(Action::Shelf(Section::Games));
                B.Act(Action::Choice(Choice::GameCache, 2));
                Render(&B, "Games")?;
                B.Saved = crate::Saved::Saved::Example();
                let More = B.Saved.Games.clone();
                B.Saved.Games.extend(More);
                B.Act(Action::Choice(Choice::GameCache, 1));
                Render(&B, "TrimGames")?;
                B.Act(Action::Cancel);
                B.Saved = crate::Saved::Saved::default();
                Count += 1;
                let First = B.Library().Games[0].Id;
                B.Act(Action::Shelf(Section::Detail(First)));
                let Game = Render(&B, "GameView")?;
                B.Scroll = Game.Max;
                Render(&B, "GameEnd")?;
                B.Scroll = 0;
                B.Act(Action::Delete(Confirm::Game(First)));
                Render(&B, "RemoveGame")?;
                B.Act(Action::Confirm);
                B.Act(Action::Delete(Confirm::Games));
                Render(&B, "ClearGames")?;
                B.Act(Action::Confirm);
                Render(&B, "EmptyGames")?;
                B.Act(Action::Choice(Choice::GameCache, 0));
                Render(&B, "DisabledGames")?;
                B.Act(Action::Home);
                Count += 11;
                for (Page, Name) in [
                    (Menu::Layout, "Appearance"),
                    (Menu::Events, "Settings"),
                    (Menu::Clipboard, "Clipboard"),
                    (Menu::Flags, "Flags"),
                    (Menu::Api, "Api"),
                ] {
                    B.Settings.OnDeath = crate::Config::AutoTab::Selected;
                    B.Act(Action::Settings(Page));
                    let Menu = Render(&B, Name)?;
                    Count += 1;
                    B.Scroll = Menu.Max;
                    Render(&B, &format!("{Name}End"))?;
                    Count += 1;
                }
                if crate::HOSTED {
                    use crate::Service::Account;
                    B.Scroll = 0;
                    for (State, Name) in [
                        (Account::Waiting, "Pairing"),
                        (Account::Connected, "Connected"),
                        (Account::Paused, "Paused"),
                        (Account::Expired, "Expired"),
                        (Account::Failed, "FailedPairing"),
                        (Account::Unconfirmed, "SignedOut"),
                    ] {
                        B.Health.Account = State;
                        B.Health.Expires =
                            crate::Service::Now() + if State == Account::Waiting { 93 } else { 81600 };
                        let Screen = Render(&B, Name)?;
                        let Expected = if State == Account::Waiting || State.SignedIn() {
                            Action::SignOut
                        } else {
                            Action::Pair
                        };
                        Check(
                            Screen.Targets.iter().any(|T| T.Action == Expected),
                            "Missing pairing control.",
                        )?;
                        Count += 1;
                    }
                }
                #[cfg(feature = "hosted")]
                {
                    use crate::Service::{Account, Transfer};
                    let mut Data = Board::New(Config::default());
                    Data.Health.Library = true;
                    Data.Health.Account = Account::Connected;
                    Data.Health.Owner = Some([b'1'; 32]);
                    Data.Act(Action::Settings(Menu::Api));
                    Data.Scroll = Render(&Data, "AccountCopy")?.Max;
                    let View = Render(&Data, "Backup")?;
                    Check(
                        View.Targets
                            .iter()
                            .any(|T| T.Action == Action::Transfer(Transfer::Upload)),
                        "Missing backup control",
                    )?;
                    Check(
                        Data.Act(Action::Transfer(Transfer::Upload)).is_empty(),
                        "Backup skipped confirmation",
                    )?;
                    Render(&Data, "BackupConfirm")?;
                    Check(
                        matches!(
                            Data.Act(Action::Confirm).as_slice(),
                            [Effect::Api(Request::Transfer(Transfer::Upload, _, Some(_)))]
                        ),
                        "Backup confirmation failed",
                    )?;
                    Count += 3;
                }
                if crate::DEVELOPMENT_API {
                    B.Health.State = crate::Service::KeyState::Rejected;
                    B.Health.Used = 290;
                    B.Health.Today = 305;
                    B.Health.Month = 1580;
                    B.Health.Cached = 38;
                    B.Scroll = 0;
                    B.Act(Action::Forget);
                    Render(&B, "KeyError")?;
                    Count += 1;
                }
                B.Act(Action::Home);
                B.Match.Players[0].Name = "WWWWWWWWWWWWWWWW".to_owned();
                for Row in B.Match.Players.clone() {
                    B.Act(Action::Open(Row.Identity()));
                }
                B.FirstTab = B.Tabs.len() - 1;
                Render(&B, "Overflow")?;
                Count += 1;
                B.Act(Action::Select(B.Match.Players[0].Identity()));
                Render(&B, "LongName")?;
                Count += 1;
                B.Act(Action::Home);
                B.Filter = "not-a-visible-name".into();
                Render(&B, "NoResults")?;
                Count += 1;
                B.Act(Action::ClearSearch);
                B.Settings.Columns = 8;
                B.Settings.Compact = true;
                for I in 16..100 {
                    let mut Row = B.Match.Players[I % 16].clone();
                    Row.You = false;
                    Row.Name = format!("Example_{I}");
                    Row.Present = I % 2 == 0;
                    B.Match.Players.push(Row);
                }
                let Large = Render(&B, "Large")?;
                B.Scroll = Large.Max;
                Render(&B, "LargeEnd")?;
                Count += 2;
                let mut B = Board::New(Config::default());
                B.Match = crate::Protocol::Frame::Demo();
                B.Match.State = Phase::Playing;
                B.Match.Number = 1;
                B.Health.State = crate::Service::KeyState::Stored;
                for Row in &mut B.Match.Players {
                    Row.Head = Some(crate::Paint::Avatar(&Row.Name));
                }
                B.Match.Players[3].Present = false;
                B.Match.Players[5].Id = "22222222222242228222222222222222".into();
                B.Match.Players[6].Head = None;
                B.Settings.OnDeath = crate::Config::AutoTab::Selected;
                B.Settings.CopyKiller = true;
                let mut Frame = B.Match.clone();
                Frame.Event = Some(crate::Protocol::Combat {
                    Death: true,
                    Final: true,
                    Name: Frame.Players[5].Name.clone(),
                    Seq: 1,
                });
                let Effects = B.Input(Frame);
                Check(
                    Effects.iter().all(|E| !matches!(E, Effect::Api(Request::Lookup(_)))),
                    "Event issued an uncached lookup.",
                )?;
                Render(&B, "Event")?;
                Count += 1;
                B.Act(Action::Home);
                Render(&B, "Departures")?;
                Count += 1;
                B.Input(crate::Protocol::Frame::State(Phase::Ended));
                Check(B.Tabs.is_empty(), "End left tabs open.")?;
                Render(&B, "Ended")?;
                Count += 1;
            }
        }
    }
    let mut Contrast = Palette::Standard(true);
    Contrast.HighContrast = true;
    let S = Style::New(Dpi::New(96)?, Contrast)?;
    let mut B = Board::New(Config::default());
    B.Act(Action::Preview);
    Validate(&Scene::Render(&B, &S, 764, 586, None, Some(&Action::Home))?)?;
    Ok(Count + 1)
}

fn Gdi() -> u32 {
    unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
}

pub fn Run(C: &Context, Dir: Option<&Path>) -> Result<(), String> {
    let Test = || {
        WindowsCheck(C, Dir)?;
        let Before = Gdi();
        let Count = Matrix(Dir)?;
        let After = Gdi();
        Check(After <= Before + 4, "Drawing resources grew across the layout matrix.")?;
        let Result=format!("Passed native controls, pairing-free preview, keyboard-ready buttons, native drawing and {Count} layouts. GDI objects {Before} -> {After}.");
        if let Some(D) = Dir {
            fs::write(D.join("Smoke.txt"), Result).map_err(|_| "Could not save smoke report.")?;
        }
        Ok(())
    };
    let Result: Result<(), String> = Test();
    if let (Some(D), Err(E)) = (Dir, &Result) {
        let _ = fs::write(D.join("Smoke.txt"), format!("Failed: {E}"));
    }
    Result
}
